mod audit_log;
mod http;
mod prompts;
mod resources;
mod rpc;
mod stdio_bridge;
mod tools;

use std::collections::{HashMap, VecDeque};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc as tokio_mpsc, oneshot};

use crate::manager::DeviceManager;
use crate::storage::{McpSettings, DEFAULT_MCP_PORT};

use self::audit_log::{
    append_audit_log, audit_log_path, clear_audit_logs, load_audit_logs, rewrite_audit_logs,
    COMPACT_EVERY_APPENDS, MAX_MCP_LOGS, MCP_LOG_RETENTION_MS,
};
pub use self::stdio_bridge::run_stdio_bridge;

pub(crate) const SERVER_NAME: &str = "axpp300s-studio";
pub(crate) const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpServerStatus {
    pub enabled: bool,
    pub running: bool,
    pub port: u16,
    pub allow_control: bool,
    pub allow_raw_hex: bool,
    pub endpoint_url: String,
    pub sse_url: String,
    pub health_url: String,
    pub executable_path: String,
    pub active_sse_clients: usize,
    pub total_requests: u64,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpLogEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub method: String,
    pub tool_name: Option<String>,
    pub summary: String,
    pub ok: bool,
    pub duration_ms: u64,
    pub error: Option<String>,
}

pub(crate) struct McpRuntimeState {
    pub(crate) settings: McpSettings,
    pub(crate) running: bool,
    pub(crate) bound_port: u16,
    pub(crate) last_error: Option<String>,
    pub(crate) total_requests: u64,
    pub(crate) sse_sessions: HashMap<String, tokio_mpsc::UnboundedSender<String>>,
    pub(crate) mcp_stream_senders: Vec<tokio_mpsc::UnboundedSender<String>>,
    pub(crate) logs: VecDeque<McpLogEntry>,
    pub(crate) log_path: Option<PathBuf>,
    pub(crate) appends_since_compact: usize,
    pub(crate) dirty_for_compact: bool,
}

struct ServerHandle {
    stop_flag: Arc<AtomicBool>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: JoinHandle<()>,
}

pub struct McpServerManager {
    app: AppHandle,
    device_mgr: Arc<DeviceManager>,
    state: Arc<Mutex<McpRuntimeState>>,
    server: Mutex<Option<ServerHandle>>,
    seq: Arc<AtomicU64>,
}

impl McpServerManager {
    pub fn new(app: AppHandle, device_mgr: Arc<DeviceManager>) -> Self {
        let initial = device_mgr.get_mcp_settings();
        let port = if initial.port == 0 {
            DEFAULT_MCP_PORT
        } else {
            initial.port
        };
        let log_path = audit_log_path(&app);
        let loaded_logs = log_path
            .as_deref()
            .map(|p| load_audit_logs(p, now_ms(), MCP_LOG_RETENTION_MS, MAX_MCP_LOGS))
            .unwrap_or_else(|| VecDeque::with_capacity(64));
        let next_seq = loaded_logs
            .iter()
            .map(|e| e.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1);
        let loaded_count = loaded_logs.len() as u64;

        let state = Arc::new(Mutex::new(McpRuntimeState {
            settings: McpSettings { port, ..initial },
            running: false,
            bound_port: port,
            last_error: None,
            total_requests: loaded_count,
            sse_sessions: HashMap::new(),
            mcp_stream_senders: Vec::new(),
            logs: loaded_logs,
            log_path,
            appends_since_compact: 0,
            dirty_for_compact: false,
        }));
        let mgr = Self {
            app,
            device_mgr,
            state,
            server: Mutex::new(None),
            seq: Arc::new(AtomicU64::new(next_seq)),
        };
        if mgr.state.lock().unwrap().settings.enabled {
            let _ = mgr.start_listener();
        }
        mgr
    }

    pub fn status(&self) -> McpServerStatus {
        build_status(&self.state)
    }

    pub fn logs(&self) -> Vec<McpLogEntry> {
        let s = self.state.lock().unwrap();
        s.logs.iter().rev().cloned().collect()
    }

    pub fn clear_logs(&self) {
        let status = {
            let mut s = self.state.lock().unwrap();
            s.logs.clear();
            s.appends_since_compact = 0;
            s.dirty_for_compact = false;
            if let Some(ref path) = s.log_path {
                let _ = clear_audit_logs(path);
            }
            drop(s);
            build_status(&self.state)
        };
        let _ = self.app.emit("mcp-state", &status);
    }

    pub fn update_settings(&self, mut next: McpSettings) -> Result<McpServerStatus, String> {
        if next.port < 1024 {
            return Err("MCP 端口须在 1024 ~ 65535 之间".to_string());
        }
        let (need_restart, should_be_running) = {
            let s = self.state.lock().unwrap();
            let restart = s.running && (!next.enabled || s.bound_port != next.port);
            let start = next.enabled && (!s.running || s.bound_port != next.port);
            (restart, start)
        };

        // 如果关闭了完整控制权限，则一并关闭原始 Hex 权限防止状态歧义
        if !next.allow_control {
            next.allow_raw_hex = false;
        }

        self.device_mgr.save_mcp_settings(next.clone())?;
        {
            let mut s = self.state.lock().unwrap();
            s.settings = next;
            s.last_error = None;
        }

        if need_restart {
            self.stop_listener();
        }
        if should_be_running {
            if let Err(e) = self.start_listener() {
                let status = self.status();
                let _ = self.app.emit("mcp-state", &status);
                return Err(e);
            }
        }

        let status = self.status();
        let _ = self.app.emit("mcp-state", &status);
        Ok(status)
    }

    pub fn shutdown(&self) {
        self.stop_listener();
    }

    fn stop_listener(&self) {
        if let Some(mut handle) = self.server.lock().unwrap().take() {
            handle.stop_flag.store(true, Ordering::SeqCst);
            {
                let mut s = self.state.lock().unwrap();
                s.sse_sessions.clear();
                s.mcp_stream_senders.clear();
            }
            if let Some(tx) = handle.shutdown_tx.take() {
                let _ = tx.send(());
            }
            let _ = handle.join.join();
        }
        {
            let mut s = self.state.lock().unwrap();
            s.running = false;
            s.sse_sessions.clear();
            s.mcp_stream_senders.clear();
        }
    }

    fn start_listener(&self) -> Result<(), String> {
        self.stop_listener();
        let port = self.state.lock().unwrap().settings.port;
        let addr = format!("127.0.0.1:{port}");
        let listener = match TcpListener::bind(&addr) {
            Ok(l) => l,
            Err(e) => {
                let msg = format!("无法监听 {addr}: {e}");
                let mut s = self.state.lock().unwrap();
                s.running = false;
                s.last_error = Some(msg.clone());
                return Err(msg);
            }
        };
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("配置 MCP 监听模式失败: {e}"))?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop_flag);
        let (shutdown_tx, shutdown_rx) = oneshot::channel::<()>();
        let app_clone = self.app.clone();
        let mgr_clone = Arc::clone(&self.device_mgr);
        let state_clone = Arc::clone(&self.state);
        let seq_clone = Arc::clone(&self.seq);

        {
            let mut s = self.state.lock().unwrap();
            s.running = true;
            s.bound_port = port;
            s.last_error = None;
        }

        let join = thread::spawn(move || {
            http::serve_listener(
                listener,
                stop_clone,
                shutdown_rx,
                app_clone,
                mgr_clone,
                state_clone,
                seq_clone,
            );
        });

        *self.server.lock().unwrap() = Some(ServerHandle {
            stop_flag,
            shutdown_tx: Some(shutdown_tx),
            join,
        });
        let status = self.status();
        let _ = self.app.emit("mcp-state", &status);
        Ok(())
    }
}

fn current_executable_path() -> String {
    std::env::current_exe()
        .ok()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| "axpp300s-studio.exe".to_string())
}

pub(crate) fn build_status(state: &Arc<Mutex<McpRuntimeState>>) -> McpServerStatus {
    let s = state.lock().unwrap();
    let port = if s.running {
        s.bound_port
    } else {
        s.settings.port
    };
    McpServerStatus {
        enabled: s.settings.enabled,
        running: s.running,
        port,
        allow_control: s.settings.allow_control,
        allow_raw_hex: s.settings.allow_raw_hex,
        endpoint_url: format!("http://127.0.0.1:{port}/mcp"),
        sse_url: format!("http://127.0.0.1:{port}/sse"),
        health_url: format!("http://127.0.0.1:{port}/health"),
        executable_path: current_executable_path(),
        active_sse_clients: s.sse_sessions.len(),
        total_requests: s.total_requests,
        last_error: s.last_error.clone(),
    }
}

pub(crate) fn now_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn record_mcp_log(
    app: &AppHandle,
    state: &Arc<Mutex<McpRuntimeState>>,
    seq: &Arc<AtomicU64>,
    method: &str,
    tool_name: Option<String>,
    summary: String,
    ok: bool,
    duration_ms: u64,
    error: Option<String>,
) {
    let entry = McpLogEntry {
        id: seq.fetch_add(1, Ordering::Relaxed),
        timestamp_ms: now_ms(),
        method: method.to_string(),
        tool_name,
        summary,
        ok,
        duration_ms,
        error,
    };
    let status = {
        let mut s = state.lock().unwrap();
        s.total_requests = s.total_requests.saturating_add(1);
        let cutoff_ms = entry.timestamp_ms.saturating_sub(MCP_LOG_RETENTION_MS);
        let mut pruned = false;
        while s
            .logs
            .front()
            .is_some_and(|oldest| oldest.timestamp_ms < cutoff_ms)
        {
            s.logs.pop_front();
            pruned = true;
        }
        while s.logs.len() >= MAX_MCP_LOGS {
            s.logs.pop_front();
            pruned = true;
        }
        if pruned {
            s.dirty_for_compact = true;
        }
        s.logs.push_back(entry.clone());
        s.appends_since_compact = s.appends_since_compact.saturating_add(1);

        if let Some(path) = s.log_path.clone() {
            if s.dirty_for_compact && s.appends_since_compact >= COMPACT_EVERY_APPENDS {
                let _ = rewrite_audit_logs(&path, &s.logs);
                s.appends_since_compact = 0;
                s.dirty_for_compact = false;
            } else {
                let _ = append_audit_log(&path, &entry);
            }
        }
        drop(s);
        build_status(state)
    };
    let _ = app.emit("mcp-log", &entry);
    let _ = app.emit("mcp-state", &status);
}
