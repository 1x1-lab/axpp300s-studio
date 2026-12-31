use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter};

use crate::manager::{
    DeviceManager, PulseConfig, RampConfig, SafetyGuardConfig, UiActionEvent,
};
use crate::mock_device::{MockLoadProfile, MockScenarioUpdate};
use crate::protocol::{AxCommand, CutoffTimeUnit};
use crate::storage::{HwPresetGroup, LocalPreset, McpSettings, DEFAULT_MCP_PORT};
use crate::transport::{list_ports, probe_baud_rate};

const MAX_HTTP_HEADER_BYTES: usize = 64 * 1024;
const MAX_HTTP_BODY_BYTES: usize = 2 * 1024 * 1024;
const MAX_MCP_LOGS: usize = 200;
const SERVER_NAME: &str = "axpp300s-studio";
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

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

struct McpRuntimeState {
    settings: McpSettings,
    running: bool,
    bound_port: u16,
    last_error: Option<String>,
    total_requests: u64,
    sse_sessions: HashMap<String, mpsc::Sender<String>>,
    logs: VecDeque<McpLogEntry>,
}

struct ServerHandle {
    stop_flag: Arc<AtomicBool>,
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
        let state = Arc::new(Mutex::new(McpRuntimeState {
            settings: McpSettings { port, ..initial },
            running: false,
            bound_port: port,
            last_error: None,
            total_requests: 0,
            sse_sessions: HashMap::new(),
            logs: VecDeque::with_capacity(64),
        }));
        let mgr = Self {
            app,
            device_mgr,
            state,
            server: Mutex::new(None),
            seq: Arc::new(AtomicU64::new(1)),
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
        let mut s = self.state.lock().unwrap();
        s.logs.clear();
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
        if let Some(handle) = self.server.lock().unwrap().take() {
            handle.stop_flag.store(true, Ordering::SeqCst);
            let _ = handle.join.join();
        }
        {
            let mut s = self.state.lock().unwrap();
            s.running = false;
            s.sse_sessions.clear();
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
            accept_loop(
                listener,
                stop_clone,
                app_clone,
                mgr_clone,
                state_clone,
                seq_clone,
            );
        });

        *self.server.lock().unwrap() = Some(ServerHandle { stop_flag, join });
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

fn build_status(state: &Arc<Mutex<McpRuntimeState>>) -> McpServerStatus {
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

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn record_mcp_log(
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
        if s.logs.len() >= MAX_MCP_LOGS {
            s.logs.pop_front();
        }
        s.logs.push_back(entry.clone());
        drop(s);
        build_status(state)
    };
    let _ = app.emit("mcp-log", &entry);
    let _ = app.emit("mcp-state", &status);
}

fn accept_loop(
    listener: TcpListener,
    stop_flag: Arc<AtomicBool>,
    app: AppHandle,
    device_mgr: Arc<DeviceManager>,
    state: Arc<Mutex<McpRuntimeState>>,
    seq: Arc<AtomicU64>,
) {
    while !stop_flag.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _addr)) => {
                let stop_c = Arc::clone(&stop_flag);
                let app_c = app.clone();
                let mgr_c = Arc::clone(&device_mgr);
                let state_c = Arc::clone(&state);
                let seq_c = Arc::clone(&seq);
                thread::spawn(move || {
                    handle_connection(stream, stop_c, app_c, mgr_c, state_c, seq_c);
                });
            }
            Err(ref e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(35));
            }
            Err(_) => {
                thread::sleep(Duration::from_millis(80));
            }
        }
    }
}

#[derive(Debug)]
struct HttpRequest {
    method: String,
    path: String,
    query: HashMap<String, String>,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

fn parse_query(raw: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in raw.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some((k, v)) = pair.split_once('=') {
            map.insert(k.to_string(), v.to_string());
        } else {
            map.insert(pair.to_string(), String::new());
        }
    }
    map
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n").map(|p| p + 4)
}

fn read_chunked_body<R: Read>(reader: &mut R, initial: &[u8]) -> Result<Vec<u8>, String> {
    let mut buf = initial.to_vec();
    let mut out = Vec::new();
    let mut tmp = [0u8; 4096];

    loop {
        // 读取块大小行 "<hex>[;ext]\r\n"
        let line_end = loop {
            if let Some(pos) = buf.windows(2).position(|w| w == b"\r\n") {
                break pos;
            }
            if buf.len() > MAX_HTTP_BODY_BYTES {
                return Err("Chunked 请求体过大".to_string());
            }
            let n = reader.read(&mut tmp).map_err(|e| format!("读取请求体失败: {e}"))?;
            if n == 0 {
                return Err("Chunked 请求体意外结束".to_string());
            }
            buf.extend_from_slice(&tmp[..n]);
        };

        let size_line = std::str::from_utf8(&buf[..line_end])
            .map_err(|_| "无效的 chunk 长度编码".to_string())?;
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let chunk_size = usize::from_str_radix(hex_part, 16)
            .map_err(|_| format!("无效的 chunk 长度: {hex_part}"))?;
        buf.drain(..line_end + 2);

        if chunk_size == 0 {
            break;
        }
        if out.len().saturating_add(chunk_size) > MAX_HTTP_BODY_BYTES {
            return Err("请求体超过大小限制".to_string());
        }

        while buf.len() < chunk_size + 2 {
            let n = reader.read(&mut tmp).map_err(|e| format!("读取 chunk 数据失败: {e}"))?;
            if n == 0 {
                return Err("Chunk 数据提前结束".to_string());
            }
            buf.extend_from_slice(&tmp[..n]);
        }
        out.extend_from_slice(&buf[..chunk_size]);
        buf.drain(..chunk_size + 2);
    }

    Ok(out)
}

fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, String> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 4096];

    let header_end = loop {
        if let Some(pos) = find_header_end(&buf) {
            break pos;
        }
        if buf.len() >= MAX_HTTP_HEADER_BYTES {
            return Err("HTTP 请求头过大".to_string());
        }
        let n = stream.read(&mut tmp).map_err(|e| format!("读取请求失败: {e}"))?;
        if n == 0 {
            return Err("连接已关闭".to_string());
        }
        buf.extend_from_slice(&tmp[..n]);
    };

    let header_text =
        std::str::from_utf8(&buf[..header_end - 4]).map_err(|_| "HTTP 请求头非 UTF-8".to_string())?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines.next().ok_or_else(|| "缺少请求行".to_string())?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| "缺少 HTTP 方法".to_string())?
        .to_uppercase();
    let target = parts
        .next()
        .ok_or_else(|| "缺少请求路径".to_string())?;
    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p.to_string(), parse_query(q)),
        None => (target.to_string(), HashMap::new()),
    };

    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }

    // 处理 Expect: 100-continue
    if headers
        .get("expect")
        .map(|v| v.to_ascii_lowercase().contains("100-continue"))
        .unwrap_or(false)
    {
        let _ = stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
        let _ = stream.flush();
    }

    let leftover = &buf[header_end..];
    let is_chunked = headers
        .get("transfer-encoding")
        .map(|v| v.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false);

    let body = if is_chunked {
        read_chunked_body(stream, leftover)?
    } else if let Some(cl_str) = headers.get("content-length") {
        let cl = cl_str
            .parse::<usize>()
            .map_err(|_| format!("无效 Content-Length: {cl_str}"))?;
        if cl > MAX_HTTP_BODY_BYTES {
            return Err("请求体超过 2MB 限制".to_string());
        }
        let mut body = Vec::with_capacity(cl);
        let take = leftover.len().min(cl);
        body.extend_from_slice(&leftover[..take]);
        while body.len() < cl {
            let need = (cl - body.len()).min(tmp.len());
            let n = stream
                .read(&mut tmp[..need])
                .map_err(|e| format!("读取请求体失败: {e}"))?;
            if n == 0 {
                break;
            }
            body.extend_from_slice(&tmp[..n]);
        }
        body
    } else {
        Vec::new()
    };

    Ok(HttpRequest {
        method,
        path,
        query,
        headers,
        body,
    })
}

fn is_allowed_origin(origin: &str) -> bool {
    let o = origin.trim().to_ascii_lowercase();
    if o.is_empty() || o == "null" {
        return true;
    }
    let prefixes = [
        "http://localhost",
        "https://localhost",
        "http://127.0.0.1",
        "https://127.0.0.1",
        "http://[::1]",
        "https://[::1]",
        "tauri://localhost",
        "http://tauri.localhost",
        "https://tauri.localhost",
    ];
    prefixes.iter().any(|p| {
        o == *p
            || o.starts_with(&format!("{p}:"))
            || o.starts_with(&format!("{p}/"))
    })
}

fn write_http_response(
    stream: &mut TcpStream,
    status_line: &str,
    content_type: Option<&str>,
    extra_headers: &[(&str, &str)],
    origin_hdr: Option<&str>,
    body: &[u8],
) {
    let allow_origin = origin_hdr.filter(|o| is_allowed_origin(o)).unwrap_or("*");
    let mut head = format!(
        "HTTP/1.1 {status_line}\r\n\
         Access-Control-Allow-Origin: {allow_origin}\r\n\
         Access-Control-Allow-Methods: GET, POST, DELETE, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Accept, Mcp-Session-Id, Mcp-Protocol-Version, Last-Event-ID\r\n\
         Access-Control-Expose-Headers: Mcp-Session-Id, Mcp-Protocol-Version\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n",
        body.len()
    );
    if let Some(ct) = content_type {
        head.push_str(&format!("Content-Type: {ct}\r\n"));
    }
    for (k, v) in extra_headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    let _ = stream.write_all(head.as_bytes());
    if !body.is_empty() {
        let _ = stream.write_all(body);
    }
    let _ = stream.flush();
}

fn handle_connection(
    mut stream: TcpStream,
    stop_flag: Arc<AtomicBool>,
    app: AppHandle,
    device_mgr: Arc<DeviceManager>,
    state: Arc<Mutex<McpRuntimeState>>,
    seq: Arc<AtomicU64>,
) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(15)));

    let req = match read_http_request(&mut stream) {
        Ok(r) => r,
        Err(_) => return,
    };

    let origin_hdr = req.headers.get("origin").map(|s| s.as_str());
    if let Some(origin) = origin_hdr {
        if !is_allowed_origin(origin) {
            let err = json!({ "error": "Forbidden Origin (localhost only)" }).to_string();
            write_http_response(
                &mut stream,
                "403 Forbidden",
                Some("application/json; charset=utf-8"),
                &[],
                None,
                err.as_bytes(),
            );
            return;
        }
    }

    if req.method == "OPTIONS" {
        write_http_response(&mut stream, "204 No Content", None, &[], origin_hdr, &[]);
        return;
    }

    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/health") | ("GET", "/") => {
            let status = build_status(&state);
            let snap = device_mgr.snapshot();
            let payload = json!({
                "status": "ok",
                "server": SERVER_NAME,
                "version": SERVER_VERSION,
                "transports": {
                    "streamable_http": status.endpoint_url,
                    "legacy_sse": status.sse_url,
                    "stdio_command": [status.executable_path, "--mcp-stdio", "--port", status.port.to_string()],
                },
                "permissions": {
                    "allow_control": status.allow_control,
                    "allow_raw_hex": status.allow_raw_hex,
                },
                "device": {
                    "connected": snap.connection.connected,
                    "is_mock": snap.connection.is_mock,
                    "port_name": snap.connection.port_name,
                    "output_on": snap.latest_telemetry.as_ref().map(|t| t.output_on).unwrap_or(false),
                }
            })
            .to_string();
            write_http_response(
                &mut stream,
                "200 OK",
                Some("application/json; charset=utf-8"),
                &[],
                origin_hdr,
                payload.as_bytes(),
            );
        }

        // MCP Streamable HTTP (2025-03-26 / 2025-06-18)
        ("POST", "/mcp") => {
            let incoming: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    let err = jsonrpc_error(Value::Null, -32700, format!("Parse error: {e}"));
                    write_http_response(
                        &mut stream,
                        "400 Bad Request",
                        Some("application/json; charset=utf-8"),
                        &[],
                        origin_hdr,
                        err.to_string().as_bytes(),
                    );
                    return;
                }
            };

            let is_init = contains_initialize(&incoming);
            let session_id = req
                .headers
                .get("mcp-session-id")
                .cloned()
                .or_else(|| {
                    if is_init {
                        Some(format!(
                            "axpp-{:x}-{}",
                            now_ms(),
                            seq.fetch_add(1, Ordering::Relaxed)
                        ))
                    } else {
                        None
                    }
                });

            let resp = dispatch_jsonrpc_value(
                &incoming,
                &app,
                &device_mgr,
                &state,
                &seq,
                &stop_flag,
            );

            let mut extra: Vec<(&str, String)> = Vec::new();
            if let Some(sid) = session_id {
                extra.push(("Mcp-Session-Id", sid));
            }
            let extra_refs: Vec<(&str, &str)> = extra.iter().map(|(k, v)| (*k, v.as_str())).collect();

            match resp {
                Some(val) => {
                    let body = val.to_string();
                    write_http_response(
                        &mut stream,
                        "200 OK",
                        Some("application/json; charset=utf-8"),
                        &extra_refs,
                        origin_hdr,
                        body.as_bytes(),
                    );
                }
                None => {
                    // 纯通知请求，按 Streamable HTTP 规范返回 202 Accepted
                    write_http_response(
                        &mut stream,
                        "202 Accepted",
                        None,
                        &extra_refs,
                        origin_hdr,
                        &[],
                    );
                }
            }
        }

        ("GET", "/mcp") => {
            let wants_sse = req
                .headers
                .get("accept")
                .map(|a| a.to_ascii_lowercase().contains("text/event-stream"))
                .unwrap_or(false);
            if !wants_sse {
                let err = json!({ "error": "Use POST /mcp for JSON-RPC requests or Accept: text/event-stream" })
                    .to_string();
                write_http_response(
                    &mut stream,
                    "405 Method Not Allowed",
                    Some("application/json; charset=utf-8"),
                    &[("Allow", "POST, GET, DELETE, OPTIONS")],
                    origin_hdr,
                    err.as_bytes(),
                );
                return;
            }
            serve_mcp_get_sse(&mut stream, origin_hdr, &stop_flag);
        }

        ("DELETE", "/mcp") => {
            if let Some(sid) = req.headers.get("mcp-session-id") {
                let mut s = state.lock().unwrap();
                s.sse_sessions.remove(sid);
            }
            write_http_response(&mut stream, "204 No Content", None, &[], origin_hdr, &[]);
        }

        // Legacy MCP HTTP + SSE (2024-11-05)
        ("GET", "/sse") => {
            serve_legacy_sse(stream, origin_hdr, &app, &state, &seq, &stop_flag);
        }

        ("POST", "/messages") => {
            let Some(sid) = req.query.get("sessionId").cloned() else {
                let err = json!({ "error": "Missing sessionId query parameter" }).to_string();
                write_http_response(
                    &mut stream,
                    "400 Bad Request",
                    Some("application/json; charset=utf-8"),
                    &[],
                    origin_hdr,
                    err.as_bytes(),
                );
                return;
            };
            let tx_opt = {
                let s = state.lock().unwrap();
                s.sse_sessions.get(&sid).cloned()
            };
            let Some(tx) = tx_opt else {
                let err = json!({ "error": "Unknown or closed SSE sessionId" }).to_string();
                write_http_response(
                    &mut stream,
                    "404 Not Found",
                    Some("application/json; charset=utf-8"),
                    &[],
                    origin_hdr,
                    err.as_bytes(),
                );
                return;
            };
            let incoming: Value = match serde_json::from_slice(&req.body) {
                Ok(v) => v,
                Err(e) => {
                    let err = jsonrpc_error(Value::Null, -32700, format!("Parse error: {e}"));
                    write_http_response(
                        &mut stream,
                        "400 Bad Request",
                        Some("application/json; charset=utf-8"),
                        &[],
                        origin_hdr,
                        err.to_string().as_bytes(),
                    );
                    return;
                }
            };
            if let Some(resp) =
                dispatch_jsonrpc_value(&incoming, &app, &device_mgr, &state, &seq, &stop_flag)
            {
                let _ = tx.send(resp.to_string());
            }
            write_http_response(
                &mut stream,
                "202 Accepted",
                Some("text/plain; charset=utf-8"),
                &[],
                origin_hdr,
                b"Accepted",
            );
        }

        _ => {
            let err = json!({
                "error": "Not Found",
                "endpoints": ["/mcp", "/sse", "/messages", "/health"]
            })
            .to_string();
            write_http_response(
                &mut stream,
                "404 Not Found",
                Some("application/json; charset=utf-8"),
                &[],
                origin_hdr,
                err.as_bytes(),
            );
        }
    }
}

fn serve_mcp_get_sse(stream: &mut TcpStream, origin_hdr: Option<&str>, stop_flag: &AtomicBool) {
    let allow_origin = origin_hdr.filter(|o| is_allowed_origin(o)).unwrap_or("*");
    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-cache\r\n\
         Connection: keep-alive\r\n\
         Access-Control-Allow-Origin: {allow_origin}\r\n\
         X-Accel-Buffering: no\r\n\r\n\
         : connected\n\n"
    );
    if stream.write_all(head.as_bytes()).is_err() || stream.flush().is_err() {
        return;
    }
    let mut last_ping = Instant::now();
    while !stop_flag.load(Ordering::SeqCst) {
        thread::sleep(Duration::from_millis(250));
        if last_ping.elapsed() >= Duration::from_secs(15) {
            last_ping = Instant::now();
            if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                break;
            }
        }
    }
    let _ = stream.shutdown(Shutdown::Both);
}

fn serve_legacy_sse(
    mut stream: TcpStream,
    origin_hdr: Option<&str>,
    app: &AppHandle,
    state: &Arc<Mutex<McpRuntimeState>>,
    seq: &Arc<AtomicU64>,
    stop_flag: &AtomicBool,
) {
    let session_id = format!(
        "sse-{:x}-{}",
        now_ms(),
        seq.fetch_add(1, Ordering::Relaxed)
    );
    let (tx, rx) = mpsc::channel::<String>();
    {
        let mut s = state.lock().unwrap();
        s.sse_sessions.insert(session_id.clone(), tx);
    }
    let _ = app.emit("mcp-state", &build_status(state));

    let allow_origin = origin_hdr.filter(|o| is_allowed_origin(o)).unwrap_or("*");
    let head = format!(
        "HTTP/1.1 200 OK\r\n\
         Content-Type: text/event-stream; charset=utf-8\r\n\
         Cache-Control: no-cache\r\n\
         Connection: keep-alive\r\n\
         Access-Control-Allow-Origin: {allow_origin}\r\n\
         X-Accel-Buffering: no\r\n\r\n\
         event: endpoint\n\
         data: /messages?sessionId={session_id}\n\n"
    );

    if stream.write_all(head.as_bytes()).is_ok() && stream.flush().is_ok() {
        let mut last_ping = Instant::now();
        while !stop_flag.load(Ordering::SeqCst) {
            match rx.recv_timeout(Duration::from_millis(400)) {
                Ok(msg) => {
                    let frame = format!("event: message\ndata: {msg}\n\n");
                    if stream.write_all(frame.as_bytes()).is_err() || stream.flush().is_err() {
                        break;
                    }
                    last_ping = Instant::now();
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    if last_ping.elapsed() >= Duration::from_secs(15) {
                        last_ping = Instant::now();
                        if stream.write_all(b": keepalive\n\n").is_err() || stream.flush().is_err() {
                            break;
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    {
        let mut s = state.lock().unwrap();
        s.sse_sessions.remove(&session_id);
    }
    let _ = app.emit("mcp-state", &build_status(state));
    let _ = stream.shutdown(Shutdown::Both);
}

fn contains_initialize(val: &Value) -> bool {
    match val {
        Value::Object(map) => map.get("method").and_then(|m| m.as_str()) == Some("initialize"),
        Value::Array(arr) => arr.iter().any(contains_initialize),
        _ => false,
    }
}

fn dispatch_jsonrpc_value(
    val: &Value,
    app: &AppHandle,
    device_mgr: &Arc<DeviceManager>,
    state: &Arc<Mutex<McpRuntimeState>>,
    seq: &Arc<AtomicU64>,
    stop_flag: &AtomicBool,
) -> Option<Value> {
    match val {
        Value::Array(items) => {
            if items.is_empty() {
                return Some(jsonrpc_error(
                    Value::Null,
                    -32600,
                    "Invalid Request: empty batch".to_string(),
                ));
            }
            let mut responses = Vec::new();
            for item in items {
                if let Some(r) =
                    dispatch_single_rpc(item, app, device_mgr, state, seq, stop_flag)
                {
                    responses.push(r);
                }
            }
            if responses.is_empty() {
                None
            } else {
                Some(Value::Array(responses))
            }
        }
        Value::Object(_) => dispatch_single_rpc(val, app, device_mgr, state, seq, stop_flag),
        _ => Some(jsonrpc_error(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON object or batch array".to_string(),
        )),
    }
}

fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

fn jsonrpc_error(id: Value, code: i64, message: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

fn dispatch_single_rpc(
    req: &Value,
    app: &AppHandle,
    device_mgr: &Arc<DeviceManager>,
    state: &Arc<Mutex<McpRuntimeState>>,
    seq: &Arc<AtomicU64>,
    stop_flag: &AtomicBool,
) -> Option<Value> {
    let Some(obj) = req.as_object() else {
        return Some(jsonrpc_error(
            Value::Null,
            -32600,
            "Invalid Request".to_string(),
        ));
    };

    let id = obj.get("id").cloned();
    let Some(method) = obj.get("method").and_then(|m| m.as_str()) else {
        // 可能是响应消息或无效对象
        return id.map(|i| jsonrpc_error(i, -32600, "Missing method".to_string()));
    };
    let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));

    // 通知类消息无需响应
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id_val = id.unwrap();
    let started = Instant::now();

    match method {
        "initialize" => {
            let requested_ver = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-03-26");
            let negotiated = match requested_ver {
                "2025-06-18" | "2025-03-26" | "2024-11-05" => requested_ver,
                _ => "2025-03-26",
            };
            let client_name = params
                .pointer("/clientInfo/name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown-client");

            record_mcp_log(
                app,
                state,
                seq,
                "initialize",
                None,
                format!("客户端连接: {client_name} (协议 {negotiated})"),
                true,
                started.elapsed().as_millis() as u64,
                None,
            );

            Some(jsonrpc_ok(
                id_val,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false },
                        "prompts": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": SERVER_NAME,
                        "version": SERVER_VERSION
                    },
                    "instructions": server_instructions()
                }),
            ))
        }

        "ping" => Some(jsonrpc_ok(id_val, json!({}))),

        "tools/list" => Some(jsonrpc_ok(id_val, json!({ "tools": mcp_tools_schema() }))),

        "tools/call" => {
            let Some(tool_name) = params.get("name").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(
                    id_val,
                    -32602,
                    "Missing tool name in tools/call".to_string(),
                ));
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            let settings = state.lock().unwrap().settings.clone();
            let outcome = execute_tool(
                tool_name,
                &args,
                &settings,
                app,
                device_mgr,
                stop_flag,
            );
            let elapsed_ms = started.elapsed().as_millis() as u64;

            match outcome {
                ToolOutcome::Ok { data, summary } => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "tools/call",
                        Some(tool_name.to_string()),
                        summary,
                        true,
                        elapsed_ms,
                        None,
                    );
                    let text = serde_json::to_string_pretty(&data)
                        .unwrap_or_else(|_| data.to_string());
                    Some(jsonrpc_ok(
                        id_val,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }),
                    ))
                }
                ToolOutcome::ToolError { message, summary } => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "tools/call",
                        Some(tool_name.to_string()),
                        summary,
                        false,
                        elapsed_ms,
                        Some(message.clone()),
                    );
                    Some(jsonrpc_ok(
                        id_val,
                        json!({
                            "content": [{ "type": "text", "text": message }],
                            "isError": true
                        }),
                    ))
                }
                ToolOutcome::InvalidParams(msg) => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "tools/call",
                        Some(tool_name.to_string()),
                        format!("参数错误: {msg}"),
                        false,
                        elapsed_ms,
                        Some(msg.clone()),
                    );
                    Some(jsonrpc_error(id_val, -32602, msg))
                }
            }
        }

        "resources/list" => Some(jsonrpc_ok(
            id_val,
            json!({ "resources": mcp_resources_list() }),
        )),

        "resources/read" => {
            let Some(uri) = params.get("uri").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(
                    id_val,
                    -32602,
                    "Missing resource uri".to_string(),
                ));
            };
            match read_resource(uri, device_mgr) {
                Ok((mime, text)) => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "resources/read",
                        None,
                        format!("读取资源 {uri}"),
                        true,
                        started.elapsed().as_millis() as u64,
                        None,
                    );
                    Some(jsonrpc_ok(
                        id_val,
                        json!({
                            "contents": [{
                                "uri": uri,
                                "mimeType": mime,
                                "text": text
                            }]
                        }),
                    ))
                }
                Err(msg) => Some(jsonrpc_error(id_val, -32002, msg)),
            }
        }

        "prompts/list" => Some(jsonrpc_ok(id_val, json!({ "prompts": mcp_prompts_list() }))),

        "prompts/get" => {
            let Some(name) = params.get("name").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(
                    id_val,
                    -32602,
                    "Missing prompt name".to_string(),
                ));
            };
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match get_prompt(name, &args) {
                Ok(val) => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "prompts/get",
                        Some(name.to_string()),
                        format!("获取提示词模板 {name}"),
                        true,
                        started.elapsed().as_millis() as u64,
                        None,
                    );
                    Some(jsonrpc_ok(id_val, val))
                }
                Err(msg) => Some(jsonrpc_error(id_val, -32602, msg)),
            }
        }

        other => Some(jsonrpc_error(
            id_val,
            -32601,
            format!("Method not found: {other}"),
        )),
    }
}

fn server_instructions() -> &'static str {
    "AX PP300S Studio 嵌入式短路调试编程电源上位机 MCP 服务。\n\
     1. 调查问题优先使用只读工具：get_status、analyze_telemetry、diagnose_short_circuit、get_alerts、get_hex_logs、get_comm_diagnostics、wait_and_sample。\n\
     2. 操作真实电源前务必确认安全天花板（lock_power_rail / update_safety_guard），严禁对低耐压芯片电源轨直接下发高压。\n\
     3. 紧急情况随时调用 emergency_stop（最高优先级插队发送 0x08 OFF 并中止烧机任务，即使处于只读模式也始终允许）。\n\
     4. AX PP300 协议注意：VSET/ISET/OVP/OCP/DELAY/REV (0x00~0x05) 仅在电源「数字或曲线界面」生效；5 组参数列表 (0x09~0x4F) 仅在「中文界面」生效；OPP/OTP/ON-OFF/0xFF 查询全界面有效。"
}

enum ToolOutcome {
    Ok { data: Value, summary: String },
    ToolError { message: String, summary: String },
    InvalidParams(String),
}

fn require_control(settings: &McpSettings, tool: &str) -> Result<(), ToolOutcome> {
    if settings.allow_control {
        Ok(())
    } else {
        Err(ToolOutcome::ToolError {
            message: format!(
                "当前 MCP 处于「只读诊断模式」，已拒绝执行控制指令 `{tool}`。如需允许 AI 操作上位机，请在软件「设置 → MCP AI 服务」中开启「允许 AI 操作上位机」。"
            ),
            summary: format!("只读模式拦截 {tool}"),
        })
    }
}

fn arg_f64(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(|v| v.as_f64())
}

fn arg_u64(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f.round() as u64))
    })
}

fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(|v| v.as_bool())
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str())
}

fn volts_to_mv(v: f64, max_v: f64, label: &str) -> Result<u16, ToolOutcome> {
    if !v.is_finite() || v < 0.0 || v > max_v {
        return Err(ToolOutcome::InvalidParams(format!(
            "{label} 超出范围，允许 0.00 ~ {max_v:.2} V，当前为 {v}"
        )));
    }
    Ok((v * 1000.0).round() as u16)
}

fn amps_to_ma(a: f64, max_a: f64, label: &str) -> Result<u16, ToolOutcome> {
    if !a.is_finite() || a < 0.0 || a > max_a {
        return Err(ToolOutcome::InvalidParams(format!(
            "{label} 超出范围，允许 0.00 ~ {max_a:.2} A，当前为 {a}"
        )));
    }
    Ok((a * 1000.0).round() as u16)
}

fn notify_ui(mgr: &DeviceManager, msg: impl Into<String>, toast_type: &str) {
    mgr.emit_ui_action(UiActionEvent {
        tab: None,
        drawer_open: None,
        drawer_tab: None,
        toast_message: Some(msg.into()),
        toast_type: Some(toast_type.to_string()),
    });
}

fn format_telemetry_rich(pkt: &crate::manager::TelemetryPacket) -> Value {
    json!({
        "timestamp_ms": pkt.timestamp_ms,
        "voltage_v": (pkt.voltage_mv as f64) / 1000.0,
        "voltage_mv": pkt.voltage_mv,
        "current_a": (pkt.current_ma as f64) / 1000.0,
        "current_ma": pkt.current_ma,
        "power_w": (pkt.power_10mw as f64) / 100.0,
        "input_voltage_v": (pkt.input_voltage_10mv as f64) / 100.0,
        "temp_c": (pkt.temp_01c as f64) / 10.0,
        "mode": pkt.mode,
        "output_on": pkt.output_on,
        "resistance_ohm": pkt.resistance_ohm.map(|r| (r * 1000.0).round() / 1000.0),
        "mah_acc": (pkt.mah_acc * 1000.0).round() / 1000.0,
        "mwh_acc": (pkt.mwh_acc * 1000.0).round() / 1000.0,
        "continuous_on_sec": (pkt.continuous_on_sec * 100.0).round() / 100.0,
    })
}

fn parse_hex_string(s: &str) -> Result<Vec<u8>, String> {
    let tokens: Vec<&str> = s.split(|c: char| c.is_whitespace() || c == ',').filter(|t| !t.is_empty()).collect();
    if tokens.is_empty() {
        return Err("Hex 字符串为空".to_string());
    }
    let mut out = Vec::with_capacity(tokens.len());
    for tok in tokens {
        let clean = tok.strip_prefix("0x").or_else(|| tok.strip_prefix("0X")).unwrap_or(tok);
        let b = u8::from_str_radix(clean, 16)
            .map_err(|_| format!("无效的十六进制字节: `{tok}`"))?;
        out.push(b);
    }
    Ok(out)
}

fn execute_tool(
    name: &str,
    args: &Value,
    settings: &McpSettings,
    app: &AppHandle,
    mgr: &Arc<DeviceManager>,
    stop_flag: &AtomicBool,
) -> ToolOutcome {
    match name {
        // ==================== A. 调查与诊断（只读） ====================
        "get_status" => {
            let snap = mgr.snapshot();
            let diag = mgr.diagnostics();
            let short_diag = mgr.diagnose_short_circuit();
            let last_age_ms = diag
                .last_telemetry_ms
                .map(|t| now_ms().saturating_sub(t));
            ToolOutcome::Ok {
                data: json!({
                    "connection": snap.connection,
                    "latest_telemetry": snap.latest_telemetry.as_ref().map(format_telemetry_rich),
                    "short_diagnosis": short_diag,
                    "shadow_settings": snap.shadow,
                    "safety_guard": snap.safety,
                    "injection": snap.injection,
                    "comm_summary": {
                        "polls_sent": diag.polls_sent,
                        "telemetry_received": diag.telemetry_received,
                        "poll_timeouts": diag.poll_timeouts,
                        "ack_success": diag.ack_success,
                        "ack_failures": diag.ack_failures,
                        "io_errors": diag.io_errors,
                        "last_telemetry_age_ms": last_age_ms,
                        "last_error": diag.last_error,
                    }
                }),
                summary: "读取完整状态快照".to_string(),
            }
        }

        "list_serial_ports" => {
            let ports = list_ports();
            let count = ports.len();
            ToolOutcome::Ok {
                data: json!({ "count": count, "ports": ports }),
                summary: format!("枚举串口 ({count} 个)"),
            }
        }

        "get_telemetry_history" => {
            let window_sec = arg_f64(args, "window_sec").unwrap_or(30.0).clamp(0.0, 3600.0);
            let limit = arg_u64(args, "limit").unwrap_or(100).clamp(1, 500) as usize;
            let win_opt = if window_sec > 0.0 {
                Some(window_sec)
            } else {
                None
            };
            let (samples, total_buffered) = mgr.telemetry_history(win_opt, limit);
            let rich: Vec<Value> = samples.iter().map(format_telemetry_rich).collect();
            let returned = rich.len();
            ToolOutcome::Ok {
                data: json!({
                    "window_sec": window_sec,
                    "returned_count": returned,
                    "total_buffered": total_buffered,
                    "poll_hz": mgr.snapshot().connection.poll_hz,
                    "samples": rich,
                }),
                summary: format!("读取遥测历史 ({returned}/{total_buffered} 点, 窗口 {window_sec}s)"),
            }
        }

        "analyze_telemetry" => {
            let window_sec = arg_f64(args, "window_sec").unwrap_or(60.0).clamp(0.0, 3600.0);
            let win_opt = if window_sec > 0.0 {
                Some(window_sec)
            } else {
                None
            };
            let analysis = mgr.analyze_telemetry(win_opt);
            ToolOutcome::Ok {
                data: json!(analysis),
                summary: format!(
                    "区间统计分析 ({} 样本, {} 项异常)",
                    analysis.sample_count,
                    analysis.anomalies.len()
                ),
            }
        }

        "diagnose_short_circuit" => {
            let diag = mgr.diagnose_short_circuit();
            let recent_alerts = mgr.alerts(10, None);
            ToolOutcome::Ok {
                data: json!({
                    "diagnosis": diag,
                    "recent_alerts": recent_alerts,
                }),
                summary: format!("短路诊断: {}", diag.label),
            }
        }

        "get_alerts" => {
            let limit = arg_u64(args, "limit").unwrap_or(50).clamp(1, 200) as usize;
            let kind = arg_str(args, "kind");
            let alerts = mgr.alerts(limit, kind);
            let count = alerts.len();
            ToolOutcome::Ok {
                data: json!({ "count": count, "alerts": alerts }),
                summary: format!("查询事件告警 ({count} 条)"),
            }
        }

        "get_hex_logs" => {
            let limit = arg_u64(args, "limit").unwrap_or(50).clamp(1, 300) as usize;
            let include_polls = arg_bool(args, "include_telemetry_polls").unwrap_or(false);
            let entries = mgr.hex_logs(limit, include_polls);
            let count = entries.len();
            ToolOutcome::Ok {
                data: json!({
                    "count": count,
                    "include_telemetry_polls": include_polls,
                    "entries": entries,
                }),
                summary: format!("查询串口 Hex 帧 ({count} 条)"),
            }
        }

        "get_comm_diagnostics" => {
            let snap = mgr.snapshot();
            let diag = mgr.diagnostics();
            let last_age_ms = diag
                .last_telemetry_ms
                .map(|t| now_ms().saturating_sub(t));
            let poll_success_rate = if diag.polls_sent > 0 {
                ((diag.telemetry_received as f64 / diag.polls_sent as f64) * 1000.0).round() / 10.0
            } else {
                0.0
            };
            ToolOutcome::Ok {
                data: json!({
                    "connection": snap.connection,
                    "diagnostics": diag,
                    "last_telemetry_age_ms": last_age_ms,
                    "poll_success_rate_pct": poll_success_rate,
                    "protocol_hints": {
                        "digital_or_curve_only": "0x00~0x05 (VSET/ISET/OVP/OCP/DELAY/REV)",
                        "chinese_ui_only": "0x09~0x4F (5组本机参数列表)",
                        "all_screens": "0x06(OPP), 0x07(OTP), 0x08(ON/OFF), 0xFF(数据查询)"
                    }
                }),
                summary: format!(
                    "通信诊断: 收帧 {}/{} ({:.1}%), ACK 失败 {}",
                    diag.telemetry_received, diag.polls_sent, poll_success_rate, diag.ack_failures
                ),
            }
        }

        "list_presets" => {
            let snap = mgr.snapshot();
            ToolOutcome::Ok {
                data: json!({
                    "local_presets": snap.presets,
                    "active_hw_group": snap.shadow.active_hw_group,
                    "hw_preset_groups": snap.shadow.hw_groups,
                }),
                summary: format!(
                    "读取预设 ({} 个本地预设, 5 组本机预设)",
                    snap.presets.len()
                ),
            }
        }

        "wait_and_sample" => {
            let duration_ms = arg_u64(args, "duration_ms").unwrap_or(1500).clamp(200, 10000);
            let before_ms = now_ms();
            let before_tel = mgr.snapshot().latest_telemetry;
            let deadline = Instant::now() + Duration::from_millis(duration_ms);
            while Instant::now() < deadline && !stop_flag.load(Ordering::SeqCst) {
                let remaining = deadline.saturating_duration_since(Instant::now());
                thread::sleep(remaining.min(Duration::from_millis(50)));
            }
            let snap_after = mgr.snapshot();
            let analysis = mgr.analyze_telemetry_since(before_ms);
            let new_alerts = mgr.alerts_since(before_ms);
            let diag = mgr.diagnose_short_circuit();
            ToolOutcome::Ok {
                data: json!({
                    "waited_ms": duration_ms,
                    "before_telemetry": before_tel.as_ref().map(format_telemetry_rich),
                    "after_telemetry": snap_after.latest_telemetry.as_ref().map(format_telemetry_rich),
                    "window_analysis": analysis,
                    "new_alerts": new_alerts,
                    "injection": snap_after.injection,
                    "short_diagnosis": diag,
                }),
                summary: format!(
                    "等待采样 {duration_ms}ms ({} 帧, {} 新告警)",
                    analysis.sample_count,
                    new_alerts.len()
                ),
            }
        }

        "export_telemetry_csv" => {
            let window_sec = arg_f64(args, "window_sec").filter(|v| *v > 0.0);
            let prefix = arg_str(args, "prefix").unwrap_or("mcp_trace");
            match mgr.export_telemetry_csv(window_sec, prefix) {
                Ok((path, rows)) => ToolOutcome::Ok {
                    data: json!({ "path": path, "rows": rows }),
                    summary: format!("导出 CSV ({rows} 行)"),
                },
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: "导出 CSV 失败".to_string(),
                },
            }
        }

        // ==================== B. 紧急安全（始终放行） ====================
        "emergency_stop" => match mgr.emergency_stop() {
            Ok(()) => {
                notify_ui(mgr, "MCP 触发急停：输出已立即关闭，烧机任务已中止", "warn");
                ToolOutcome::Ok {
                    data: json!({
                        "ok": true,
                        "message": "急停已执行：0x08 OFF 已确认，所有注入任务已中止。",
                        "injection": mgr.snapshot().injection,
                    }),
                    summary: "执行急停 (OFF + 中止注入)".to_string(),
                }
            }
            Err(e) => ToolOutcome::ToolError {
                message: e,
                summary: "急停失败".to_string(),
            },
        },

        // ==================== C. 连接与采样控制 ====================
        "probe_port_baud" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let Some(port_name) = arg_str(args, "port_name").map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                return ToolOutcome::InvalidParams("缺少 port_name 参数（如 COM3）".to_string());
            };
            match probe_baud_rate(port_name) {
                Ok(baud) => ToolOutcome::Ok {
                    data: json!({ "port_name": port_name, "baud_rate": baud }),
                    summary: format!("探测 {port_name} 成功: {baud} bps"),
                },
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: format!("探测 {port_name} 失败"),
                },
            }
        }

        "connect_serial" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let Some(port_name) = arg_str(args, "port_name").map(|s| s.trim()).filter(|s| !s.is_empty()) else {
                return ToolOutcome::InvalidParams("缺少 port_name 参数（如 COM3）".to_string());
            };
            let baud_rate = arg_u64(args, "baud_rate").unwrap_or(115200) as u32;
            match mgr.connect_serial(port_name.to_string(), baud_rate) {
                Ok(status) => {
                    notify_ui(mgr, format!("MCP 已连接串口 {port_name} ({baud_rate} bps)"), "ok");
                    ToolOutcome::Ok {
                        data: json!(status),
                        summary: format!("连接串口 {port_name} @ {baud_rate}"),
                    }
                }
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: format!("连接串口 {port_name} 失败"),
                },
            }
        }

        "connect_mock" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            match mgr.connect_mock() {
                Ok(status) => {
                    notify_ui(mgr, "MCP 已启动物理仿真电源（默认 0.45Ω 死短路）", "ok");
                    ToolOutcome::Ok {
                        data: json!(status),
                        summary: "连接模拟电源 (MOCK-PP300S)".to_string(),
                    }
                }
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: "连接模拟电源失败".to_string(),
                },
            }
        }

        "disconnect_device" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let status = mgr.disconnect();
            notify_ui(mgr, "MCP 已断开电源连接", "warn");
            ToolOutcome::Ok {
                data: json!(status),
                summary: "断开设备连接".to_string(),
            }
        }

        "set_poll_rate_hz" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let Some(hz) = arg_u64(args, "hz") else {
                return ToolOutcome::InvalidParams("缺少 hz 参数 (2..=20)".to_string());
            };
            let applied = mgr.set_poll_hz(hz.clamp(2, 20) as u8);
            ToolOutcome::Ok {
                data: json!({ "poll_hz": applied }),
                summary: format!("设置采样率 {applied} Hz"),
            }
        }

        // ==================== D. 电源输出与参数控制 ====================
        "set_output" => {
            let Some(on) = arg_bool(args, "on") else {
                return ToolOutcome::InvalidParams("缺少布尔参数 on".to_string());
            };
            // 关闭输出始终安全允许；开启输出需要控制权限
            if on {
                if let Err(e) = require_control(settings, name) {
                    return e;
                }
            }
            match mgr.send_command(AxCommand::SetOutput(on)) {
                Ok(()) => {
                    notify_ui(
                        mgr,
                        if on {
                            "MCP 已打开电源输出 (ON)"
                        } else {
                            "MCP 已关闭电源输出 (OFF)"
                        },
                        if on { "ok" } else { "warn" },
                    );
                    ToolOutcome::Ok {
                        data: json!({ "output_on": on }),
                        summary: format!("设置输出 {}", if on { "ON" } else { "OFF" }),
                    }
                }
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: format!("设置输出 {} 失败", if on { "ON" } else { "OFF" }),
                },
            }
        }

        "set_voltage_current" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let v_opt = arg_f64(args, "voltage_v");
            let i_opt = arg_f64(args, "current_a");
            if v_opt.is_none() && i_opt.is_none() {
                return ToolOutcome::InvalidParams(
                    "至少提供 voltage_v 或 current_a 中的一个参数".to_string(),
                );
            }
            let mut applied = serde_json::Map::new();
            let mut parts = Vec::new();
            if let Some(i_a) = i_opt {
                let ma = match amps_to_ma(i_a, 10.1, "current_a") {
                    Ok(v) => v,
                    Err(err) => return err,
                };
                if let Err(e) = mgr.send_command(AxCommand::SetCurrent(ma / 10)) {
                    return ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置电流 {i_a:.2}A 失败"),
                    };
                }
                let eff_ma = (ma / 10) * 10;
                applied.insert("current_ma".into(), json!(eff_ma));
                applied.insert("current_a".into(), json!(eff_ma as f64 / 1000.0));
                parts.push(format!("ISET={:.2}A", eff_ma as f64 / 1000.0));
            }
            if let Some(v_v) = v_opt {
                let mv = match volts_to_mv(v_v, 30.0, "voltage_v") {
                    Ok(v) => v,
                    Err(err) => return err,
                };
                if let Err(e) = mgr.send_command(AxCommand::SetVoltage(mv / 10)) {
                    return ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置电压 {v_v:.2}V 失败"),
                    };
                }
                let eff_mv = (mv / 10) * 10;
                applied.insert("voltage_mv".into(), json!(eff_mv));
                applied.insert("voltage_v".into(), json!(eff_mv as f64 / 1000.0));
                parts.push(format!("VSET={:.2}V", eff_mv as f64 / 1000.0));
            }
            let joined = parts.join(" / ");
            notify_ui(mgr, format!("MCP 下发参数: {joined}"), "ok");
            ToolOutcome::Ok {
                data: Value::Object(applied),
                summary: format!("下发 {joined}"),
            }
        }

        "set_protections" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let ovp = arg_f64(args, "ovp_v");
            let ocp = arg_f64(args, "ocp_a");
            let opp = arg_u64(args, "opp_watts");
            let otp = arg_u64(args, "otp_c");
            let delay = arg_u64(args, "delay_s");
            let rev = arg_u64(args, "rev_s");
            if ovp.is_none()
                && ocp.is_none()
                && opp.is_none()
                && otp.is_none()
                && delay.is_none()
                && rev.is_none()
            {
                return ToolOutcome::InvalidParams(
                    "至少需要提供一项保护/定时参数 (ovp_v / ocp_a / opp_watts / otp_c / delay_s / rev_s)"
                        .to_string(),
                );
            }
            let mut applied = serde_json::Map::new();
            let mut notes = Vec::new();
            if let Some(v) = ovp {
                let mv = match volts_to_mv(v, 30.5, "ovp_v") {
                    Ok(x) => x,
                    Err(err) => return err,
                };
                if let Err(e) = mgr.send_command(AxCommand::SetOvp(mv / 10)) {
                    return ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 OVP {v:.2}V 失败"),
                    };
                }
                applied.insert("ovp_v".into(), json!(((mv / 10) * 10) as f64 / 1000.0));
                notes.push(format!("OVP={v:.2}V"));
            }
            if let Some(a) = ocp {
                let ma = match amps_to_ma(a, 10.5, "ocp_a") {
                    Ok(x) => x,
                    Err(err) => return err,
                };
                if let Err(e) = mgr.send_command(AxCommand::SetOcp(ma / 10)) {
                    return ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 OCP {a:.2}A 失败"),
                    };
                }
                applied.insert("ocp_a".into(), json!(((ma / 10) * 10) as f64 / 1000.0));
                notes.push(format!("OCP={a:.2}A"));
            }
            if let Some(w) = opp {
                let w16 = w.min(u16::MAX as u64) as u16;
                if let Err(e) = mgr.set_opp_watts(w16) {
                    return ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 OPP {w16}W 失败"),
                    };
                }
                applied.insert("opp_watts".into(), json!(w16));
                notes.push(format!("OPP={w16}W"));
            }
            if let Some(t) = otp {
                let t16 = t.min(u16::MAX as u64) as u16;
                if let Err(e) = mgr.set_otp_c(t16) {
                    return ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 OTP {t16}℃ 失败"),
                    };
                }
                applied.insert("otp_c".into(), json!(t16));
                notes.push(format!("OTP={t16}℃"));
            }
            if let Some(d) = delay {
                if d > 9999 {
                    return ToolOutcome::InvalidParams("delay_s 允许 0..=9999".to_string());
                }
                if let Err(e) = mgr.send_command(AxCommand::SetDelay(d as u16)) {
                    return ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 DELAY {d}s 失败"),
                    };
                }
                applied.insert("delay_s".into(), json!(d));
                notes.push(format!("DELAY={d}s"));
            }
            if let Some(r) = rev {
                if r > 9999 {
                    return ToolOutcome::InvalidParams("rev_s 允许 0..=9999".to_string());
                }
                if let Err(e) = mgr.send_command(AxCommand::SetRev(r as u16)) {
                    return ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 REV {r}s 失败"),
                    };
                }
                applied.insert("rev_s".into(), json!(r));
                notes.push(format!("REV={r}s"));
            }
            let summary_txt = notes.join(", ");
            notify_ui(mgr, format!("MCP 设置保护/定时: {summary_txt}"), "ok");
            ToolOutcome::Ok {
                data: Value::Object(applied),
                summary: format!("设置 {summary_txt}"),
            }
        }

        "apply_preset" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let preset: LocalPreset = if let Some(pid) = arg_str(args, "preset_id") {
                let snap = mgr.snapshot();
                match snap
                    .presets
                    .into_iter()
                    .find(|p| p.id == pid || p.name == pid)
                {
                    Some(p) => p,
                    None => {
                        return ToolOutcome::ToolError {
                            message: format!("未找到预设 `{pid}`，请先调用 list_presets 查看可用预设 ID"),
                            summary: format!("预设 {pid} 不存在"),
                        }
                    }
                }
            } else {
                let Some(v) = arg_f64(args, "voltage_v") else {
                    return ToolOutcome::InvalidParams(
                        "请提供 preset_id，或同时提供 voltage_v 和 current_a".to_string(),
                    );
                };
                let Some(i) = arg_f64(args, "current_a") else {
                    return ToolOutcome::InvalidParams("缺少 current_a 参数".to_string());
                };
                let v_mv = match volts_to_mv(v, 30.0, "voltage_v") {
                    Ok(x) => x,
                    Err(err) => return err,
                };
                let i_ma = match amps_to_ma(i, 10.1, "current_a") {
                    Ok(x) => x,
                    Err(err) => return err,
                };
                let ovp_mv = match arg_f64(args, "ovp_v") {
                    Some(ov) => match volts_to_mv(ov, 30.5, "ovp_v") {
                        Ok(x) => x,
                        Err(err) => return err,
                    },
                    None => v_mv.saturating_add(300).min(30500),
                };
                let ocp_ma = match arg_f64(args, "ocp_a") {
                    Some(oc) => match amps_to_ma(oc, 10.5, "ocp_a") {
                        Ok(x) => x,
                        Err(err) => return err,
                    },
                    None => i_ma.saturating_add(250).min(10500),
                };
                LocalPreset {
                    id: "mcp-custom".into(),
                    name: format!(
                        "MCP {:.2}V/{:.2}A",
                        v_mv as f64 / 1000.0,
                        i_ma as f64 / 1000.0
                    ),
                    tag: "MCP".into(),
                    voltage_mv: v_mv,
                    current_ma: i_ma,
                    ovp_mv,
                    ocp_ma,
                }
            };
            let label = preset.name.clone();
            match mgr.apply_quick_preset(preset.clone()) {
                Ok(()) => {
                    notify_ui(mgr, format!("MCP 已安全下发预设「{label}」"), "ok");
                    ToolOutcome::Ok {
                        data: json!({ "applied": preset }),
                        summary: format!("下发预设 {label}"),
                    }
                }
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: format!("下发预设 {label} 失败"),
                },
            }
        }

        "reset_energy_counters" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            mgr.reset_energy();
            ToolOutcome::Ok {
                data: json!({ "reset": true }),
                summary: "清零电量与峰值统计".to_string(),
            }
        }

        // ==================== E. 短路调试与安全护栏 ====================
        "update_safety_guard" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let mut cfg: SafetyGuardConfig = mgr.snapshot().safety;
            if let Some(en) = arg_bool(args, "ceiling_lock_enabled") {
                cfg.ceiling_lock_enabled = en;
            }
            if let Some(mv_v) = arg_f64(args, "max_voltage_v") {
                cfg.max_voltage_mv = match volts_to_mv(mv_v, 30.0, "max_voltage_v") {
                    Ok(v) => v.max(100),
                    Err(err) => return err,
                };
            }
            if let Some(ma_a) = arg_f64(args, "max_current_a") {
                cfg.max_current_ma = match amps_to_ma(ma_a, 10.1, "max_current_a") {
                    Ok(v) => v.max(50),
                    Err(err) => return err,
                };
            }
            if let Some(sec) = arg_u64(args, "max_continuous_on_sec") {
                cfg.max_continuous_on_sec = sec.min(3600) as u32;
            }
            if let Some(auto_off) = arg_bool(args, "auto_off_on_short_cleared") {
                cfg.auto_off_on_short_cleared = auto_off;
            }
            if let Some(r) = arg_f64(args, "cleared_resistance_ohm") {
                if !r.is_finite() || r < 1.0 || r > 1000.0 {
                    return ToolOutcome::InvalidParams(
                        "cleared_resistance_ohm 须在 1.0 ~ 1000.0 Ω".to_string(),
                    );
                }
                cfg.cleared_resistance_ohm = r;
            }
            if let Some(tw) = arg_f64(args, "temp_warn_c") {
                cfg.temp_warn_c = tw.clamp(35.0, 100.0);
            }
            if let Some(vw) = arg_f64(args, "vin_low_warn_v") {
                cfg.vin_low_warn_v = vw.clamp(5.0, 30.0);
            }
            let applied = mgr.update_safety(cfg);
            notify_ui(
                mgr,
                format!(
                    "MCP 更新安全护栏：天花板锁{} (≤{:.2}V / ≤{:.2}A)",
                    if applied.ceiling_lock_enabled {
                        "开启"
                    } else {
                        "关闭"
                    },
                    applied.max_voltage_mv as f64 / 1000.0,
                    applied.max_current_ma as f64 / 1000.0
                ),
                "ok",
            );
            ToolOutcome::Ok {
                data: json!(applied),
                summary: format!(
                    "更新安全护栏: lock={}, ≤{:.2}V/{:.2}A",
                    applied.ceiling_lock_enabled,
                    applied.max_voltage_mv as f64 / 1000.0,
                    applied.max_current_ma as f64 / 1000.0
                ),
            }
        }

        "lock_power_rail" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let Some(max_v) = arg_f64(args, "max_voltage_v") else {
                return ToolOutcome::InvalidParams(
                    "缺少 max_voltage_v 参数（如 0.8 / 1.2 / 1.8 / 3.3 / 5.0 / 12.0）".to_string(),
                );
            };
            let max_mv = match volts_to_mv(max_v, 30.0, "max_voltage_v") {
                Ok(v) => v.max(100),
                Err(err) => return err,
            };
            let mut cfg = mgr.snapshot().safety;
            cfg.ceiling_lock_enabled = true;
            cfg.max_voltage_mv = max_mv;
            if let Some(max_i) = arg_f64(args, "max_current_a") {
                cfg.max_current_ma = match amps_to_ma(max_i, 10.1, "max_current_a") {
                    Ok(v) => v.max(50),
                    Err(err) => return err,
                };
            }
            let applied = mgr.update_safety(cfg);

            let apply_to_device = arg_bool(args, "apply_to_device").unwrap_or(true);
            let mut device_synced = false;
            let mut device_note: Option<String> = None;
            if apply_to_device && mgr.snapshot().connection.connected {
                let ovp_mv = max_mv.saturating_add(250).min(30500);
                let init_v_mv = max_mv.min(1200);
                match mgr
                    .send_command(AxCommand::SetOvp(ovp_mv / 10))
                    .and_then(|_| mgr.send_command(AxCommand::SetVoltage(init_v_mv / 10)))
                {
                    Ok(()) => {
                        device_synced = true;
                        device_note = Some(format!(
                            "已同步下发 OVP={:.2}V, VSET={:.2}V",
                            ovp_mv as f64 / 1000.0,
                            init_v_mv as f64 / 1000.0
                        ));
                    }
                    Err(e) => {
                        device_note = Some(format!("天花板锁已生效，但同步设备失败: {e}"));
                    }
                }
            }
            notify_ui(
                mgr,
                format!(
                    "MCP 锁定电源轨上限 ≤{:.2}V / ≤{:.2}A",
                    applied.max_voltage_mv as f64 / 1000.0,
                    applied.max_current_ma as f64 / 1000.0
                ),
                "ok",
            );
            ToolOutcome::Ok {
                data: json!({
                    "safety_guard": applied,
                    "device_synced": device_synced,
                    "device_note": device_note,
                }),
                summary: format!("锁定电源轨 ≤{:.2}V", max_mv as f64 / 1000.0),
            }
        }

        "start_pulse_injection" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let Some(v) = arg_f64(args, "voltage_v") else {
                return ToolOutcome::InvalidParams("缺少 voltage_v 参数".to_string());
            };
            let Some(i) = arg_f64(args, "current_a") else {
                return ToolOutcome::InvalidParams("缺少 current_a 参数".to_string());
            };
            let voltage_mv = match volts_to_mv(v, 30.0, "voltage_v") {
                Ok(x) => x,
                Err(err) => return err,
            };
            let current_ma = match amps_to_ma(i, 10.1, "current_a") {
                Ok(x) => x,
                Err(err) => return err,
            };
            let on_ms = arg_u64(args, "on_ms").unwrap_or(1000).clamp(200, 15000);
            let off_ms = arg_u64(args, "off_ms").unwrap_or(2000).clamp(200, 30000);
            let max_cycles = arg_u64(args, "max_cycles").unwrap_or(10).min(500) as u32;
            let cfg = PulseConfig {
                on_ms,
                off_ms,
                max_cycles,
                voltage_mv,
                current_ma,
            };
            match mgr.start_pulse(cfg.clone()) {
                Ok(()) => {
                    notify_ui(
                        mgr,
                        format!("MCP 启动脉冲烧机：{v:.2}V / {i:.2}A ({on_ms}ms/{off_ms}ms)"),
                        "warn",
                    );
                    ToolOutcome::Ok {
                        data: json!({ "started": true, "config": cfg }),
                        summary: format!("启动脉冲烧机 {v:.2}V/{i:.2}A ({max_cycles} 轮)"),
                    }
                }
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: "启动脉冲烧机失败".to_string(),
                },
            }
        }

        "start_current_ramp" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let Some(v) = arg_f64(args, "voltage_v") else {
                return ToolOutcome::InvalidParams("缺少 voltage_v 参数".to_string());
            };
            let Some(start_a) = arg_f64(args, "start_a") else {
                return ToolOutcome::InvalidParams("缺少 start_a 参数".to_string());
            };
            let Some(end_a) = arg_f64(args, "end_a") else {
                return ToolOutcome::InvalidParams("缺少 end_a 参数".to_string());
            };
            let voltage_mv = match volts_to_mv(v, 30.0, "voltage_v") {
                Ok(x) => x,
                Err(err) => return err,
            };
            let start_ma = match amps_to_ma(start_a, 10.1, "start_a") {
                Ok(x) => x,
                Err(err) => return err,
            };
            let end_ma = match amps_to_ma(end_a, 10.1, "end_a") {
                Ok(x) => x,
                Err(err) => return err,
            };
            if end_ma < start_ma {
                return ToolOutcome::InvalidParams("end_a 须大于等于 start_a".to_string());
            }
            let step_a = arg_f64(args, "step_a").unwrap_or(0.2);
            let step_ma = match amps_to_ma(step_a, 10.1, "step_a") {
                Ok(x) => x.max(10),
                Err(err) => return err,
            };
            let interval_ms = arg_u64(args, "interval_ms").unwrap_or(1500).clamp(300, 30000);
            let stop_at_power_mw = arg_f64(args, "stop_at_power_w")
                .filter(|w| w.is_finite() && *w > 0.0)
                .map(|w| (w * 1000.0).round() as u32);
            let cfg = RampConfig {
                voltage_mv,
                start_ma,
                end_ma,
                step_ma,
                interval_ms,
                stop_at_power_mw,
            };
            match mgr.start_ramp(cfg.clone()) {
                Ok(()) => {
                    notify_ui(
                        mgr,
                        format!("MCP 启动自动缓升：{v:.2}V, {start_a:.2}A → {end_a:.2}A"),
                        "warn",
                    );
                    ToolOutcome::Ok {
                        data: json!({ "started": true, "config": cfg }),
                        summary: format!("启动自动缓升 {v:.2}V {start_a:.2}A→{end_a:.2}A"),
                    }
                }
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: "启动缓升失败".to_string(),
                },
            }
        }

        "stop_injection" => {
            let turn_off = arg_bool(args, "turn_off").unwrap_or(true);
            if !turn_off {
                if let Err(e) = require_control(settings, name) {
                    return e;
                }
            }
            mgr.stop_injection(turn_off);
            notify_ui(
                mgr,
                if turn_off {
                    "MCP 已中止烧机并关闭输出"
                } else {
                    "MCP 已停止自动步进，保持当前输出"
                },
                "warn",
            );
            ToolOutcome::Ok {
                data: json!({ "stopped": true, "turn_off": turn_off }),
                summary: format!("停止注入 (turn_off={turn_off})"),
            }
        }

        // ==================== F. 中文界面 5 组本机预设 ====================
        "select_hw_preset_group" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let Some(group) = arg_u64(args, "group") else {
                return ToolOutcome::InvalidParams("缺少 group 参数 (0..=4)".to_string());
            };
            if group > 4 {
                return ToolOutcome::InvalidParams("group 允许 0..=4".to_string());
            }
            match mgr.send_command(AxCommand::SelectPresetList(group as u8)) {
                Ok(()) => ToolOutcome::Ok {
                    data: json!({ "active_hw_group": group }),
                    summary: format!("切换本机参数列表 M{group}"),
                },
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: format!("切换参数列表 M{group} 失败"),
                },
            }
        }

        "write_hw_preset_group" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let Some(group) = arg_u64(args, "group").filter(|g| *g <= 4) else {
                return ToolOutcome::InvalidParams("缺少合法的 group 参数 (0..=4)".to_string());
            };
            let Some(v) = arg_f64(args, "voltage_v") else {
                return ToolOutcome::InvalidParams("缺少 voltage_v 参数".to_string());
            };
            let Some(i) = arg_f64(args, "current_a") else {
                return ToolOutcome::InvalidParams("缺少 current_a 参数".to_string());
            };
            let voltage_mv = match volts_to_mv(v, 30.0, "voltage_v") {
                Ok(x) => x,
                Err(err) => return err,
            };
            let current_ma = match amps_to_ma(i, 10.1, "current_a") {
                Ok(x) => x,
                Err(err) => return err,
            };
            let ovp_mv = match arg_f64(args, "ovp_v") {
                Some(ov) => match volts_to_mv(ov, 30.5, "ovp_v") {
                    Ok(x) => x,
                    Err(err) => return err,
                },
                None => voltage_mv.saturating_add(300).min(30500),
            };
            let ocp_ma = match arg_f64(args, "ocp_a") {
                Some(oc) => match amps_to_ma(oc, 10.5, "ocp_a") {
                    Ok(x) => x,
                    Err(err) => return err,
                },
                None => current_ma.saturating_add(250).min(10500),
            };
            let cutoff_current_ma = match arg_f64(args, "cutoff_current_a") {
                Some(ca) => match amps_to_ma(ca, 10.0, "cutoff_current_a") {
                    Ok(x) => x,
                    Err(err) => return err,
                },
                None => 0,
            };
            let unit = match arg_str(args, "cutoff_time_unit").unwrap_or("minutes") {
                "seconds" => CutoffTimeUnit::Seconds,
                "minutes" => CutoffTimeUnit::Minutes,
                "hours" => CutoffTimeUnit::Hours,
                other => {
                    return ToolOutcome::InvalidParams(format!(
                        "无效 cutoff_time_unit `{other}`，允许 seconds / minutes / hours"
                    ))
                }
            };
            let max_tv = if unit == CutoffTimeUnit::Hours { 99 } else { 60 };
            let cutoff_time_value = arg_u64(args, "cutoff_time_value").unwrap_or(0).min(max_tv) as u8;

            let payload = HwPresetGroup {
                group: group as u8,
                voltage_mv,
                current_ma,
                ovp_mv,
                ocp_ma,
                cutoff_current_ma,
                cutoff_time_value,
                cutoff_time_unit: unit,
            };
            match mgr.write_hw_preset_group(payload.clone()) {
                Ok(shadow) => {
                    notify_ui(mgr, format!("MCP 已写入本机预设 M{group}"), "ok");
                    ToolOutcome::Ok {
                        data: json!({ "written": payload, "shadow": shadow }),
                        summary: format!("写入本机预设 M{group}"),
                    }
                }
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: format!("写入本机预设 M{group} 失败"),
                },
            }
        }

        // ==================== G. 底层协议、仿真场景与上位机 UI ====================
        "send_raw_hex_frame" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            if !settings.allow_raw_hex {
                return ToolOutcome::ToolError {
                    message: "当前未开启「允许发送原始 Hex 帧」权限。请在软件「设置 → MCP AI 服务」中勾选允许后再试。".to_string(),
                    summary: "原始 Hex 权限未开启".to_string(),
                };
            }
            let Some(hex_str) = arg_str(args, "hex") else {
                return ToolOutcome::InvalidParams("缺少 hex 参数（如 \"A5 FF 00 00 FF 5A\"）".to_string());
            };
            let bytes = match parse_hex_string(hex_str) {
                Ok(b) => b,
                Err(e) => return ToolOutcome::InvalidParams(e),
            };
            let default_ack = !(bytes.len() >= 2 && bytes[1] == 0xFF);
            let expect_ack = arg_bool(args, "expect_ack").unwrap_or(default_ack);
            match mgr.send_raw_hex(bytes, expect_ack) {
                Ok(rx_hex) => ToolOutcome::Ok {
                    data: json!({ "tx_hex": hex_str, "rx_hex": rx_hex, "expect_ack": expect_ack }),
                    summary: format!("发送原始帧 {hex_str}"),
                },
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: format!("发送原始帧失败: {hex_str}"),
                },
            }
        }

        "update_mock_scenario" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            if !mgr.snapshot().connection.is_mock {
                return ToolOutcome::ToolError {
                    message: "当前未处于模拟电源模式，请先调用 connect_mock。".to_string(),
                    summary: "非模拟电源模式".to_string(),
                };
            }
            let profile = match arg_str(args, "profile_kind") {
                Some("open_circuit") => Some(MockLoadProfile::OpenCircuit),
                Some("normal_board") => Some(MockLoadProfile::NormalBoard {
                    resistance_ohm: arg_f64(args, "resistance_ohm").unwrap_or(33.0).max(0.05),
                }),
                Some("dead_short") => Some(MockLoadProfile::DeadShort {
                    resistance_ohm: arg_f64(args, "resistance_ohm").unwrap_or(0.45).max(0.05),
                }),
                Some("intermittent_short") => Some(MockLoadProfile::IntermittentShort {
                    short_ohm: arg_f64(args, "short_ohm").unwrap_or(0.6).max(0.05),
                    normal_ohm: arg_f64(args, "normal_ohm").unwrap_or(35.0).max(0.05),
                }),
                Some(other) => {
                    return ToolOutcome::InvalidParams(format!(
                        "无效 profile_kind `{other}`，允许 open_circuit / normal_board / dead_short / intermittent_short"
                    ))
                }
                None => None,
            };
            let update = MockScenarioUpdate {
                profile,
                trigger_short_cleared: arg_bool(args, "trigger_short_cleared"),
                input_voltage_v: arg_f64(args, "input_voltage_v"),
            };
            match mgr.update_mock(update.clone()) {
                Ok(()) => ToolOutcome::Ok {
                    data: json!({ "updated": update }),
                    summary: "更新模拟电源负载场景".to_string(),
                },
                Err(e) => ToolOutcome::ToolError {
                    message: e,
                    summary: "更新模拟场景失败".to_string(),
                },
            }
        }

        "control_ui" => {
            if let Err(e) = require_control(settings, name) {
                return e;
            }
            let tab = arg_str(args, "tab").map(|s| s.to_string());
            if let Some(ref t) = tab {
                if !matches!(t.as_str(), "dashboard" | "short" | "hw_presets" | "settings") {
                    return ToolOutcome::InvalidParams(
                        "tab 仅支持 dashboard / short / hw_presets / settings".to_string(),
                    );
                }
            }
            let drawer_open = match arg_str(args, "drawer") {
                Some("open") => Some(true),
                Some("close") => Some(false),
                Some(other) => {
                    return ToolOutcome::InvalidParams(format!(
                        "drawer 仅支持 open / close，当前为 {other}"
                    ))
                }
                None => None,
            };
            let drawer_tab = arg_str(args, "drawer_tab").map(|s| s.to_string());
            if let Some(ref dt) = drawer_tab {
                if !matches!(dt.as_str(), "hex" | "events" | "sim" | "mcp") {
                    return ToolOutcome::InvalidParams(
                        "drawer_tab 仅支持 hex / events / sim / mcp".to_string(),
                    );
                }
            }
            let mut mini_hud_result: Option<bool> = None;
            if let Some(hud_cmd) = arg_str(args, "mini_hud") {
                let target = match hud_cmd {
                    "open" => Some(true),
                    "close" => Some(false),
                    "toggle" => None,
                    other => {
                        return ToolOutcome::InvalidParams(format!(
                            "mini_hud 仅支持 open / close / toggle，当前为 {other}"
                        ))
                    }
                };
                match crate::set_mini_hud_visible(app, target) {
                    Ok(visible) => mini_hud_result = Some(visible),
                    Err(e) => {
                        return ToolOutcome::ToolError {
                            message: e,
                            summary: "控制迷你悬浮窗失败".to_string(),
                        }
                    }
                }
            }
            if tab.is_some() || drawer_open.is_some() || drawer_tab.is_some() {
                mgr.emit_ui_action(UiActionEvent {
                    tab: tab.clone(),
                    drawer_open,
                    drawer_tab: drawer_tab.clone(),
                    toast_message: None,
                    toast_type: None,
                });
            }
            ToolOutcome::Ok {
                data: json!({
                    "tab": tab,
                    "drawer_open": drawer_open,
                    "drawer_tab": drawer_tab,
                    "mini_hud_open": mini_hud_result,
                }),
                summary: "控制上位机界面布局".to_string(),
            }
        }

        _ => ToolOutcome::InvalidParams(format!("Unknown tool: {name}")),
    }
}

fn tool_def(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    read_only: bool,
    destructive: bool,
) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
        },
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": destructive,
        }
    })
}

fn mcp_tools_schema() -> Value {
    json!([
        tool_def(
            "get_status",
            "获取 AX PP300S 上位机完整实时状态快照：连接状态、最新遥测(V/I/P/R_eq/Vin/Temp/CV-CC/输出开关/电量)、短路诊断、影子设定值、安全天花板锁、烧机任务进度及通信健康摘要。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "list_serial_ports",
            "枚举本机可用串口列表，自动高亮标注 CH340/CH341 设备与 USB VID/PID。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "get_telemetry_history",
            "获取后端环形缓冲中的历史遥测采样序列（最多缓存 6000 点），支持按最近秒数窗口筛选并自动均匀降采样。",
            json!({
                "window_sec": { "type": "number", "description": "最近多少秒的数据，0 表示全部缓存（默认 30）" },
                "limit": { "type": "integer", "description": "最多返回点数，1..=500（默认 100）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "analyze_telemetry",
            "对指定时间窗口内的遥测波形做统计分析与异常检测：电压/电流/功率/阻抗/温度/Vin 的最小/最大/均值/最新值、CC 限流占比、mAh/mWh 增量及自动异常识别。",
            json!({
                "window_sec": { "type": "number", "description": "分析最近多少秒的数据，0 表示全部缓存（默认 60）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "diagnose_short_circuit",
            "针对嵌入式板卡短路调试生成结构化诊断报告：判定死短路(<1Ω)/低阻漏电(1~15Ω)/正常/开路、检查安全天花板与最近告警，并给出安全操作建议。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "get_alerts",
            "获取上位机告警与状态跃迁事件日志（进入 CC、短路解除、安全超时断电、过温、Vin 压降、ACK 超时、串口断开等），按最新优先返回。",
            json!({
                "limit": { "type": "integer", "description": "最多返回条数，1..=200（默认 50）" },
                "kind": {
                    "type": "string",
                    "enum": ["entered_cc", "short_cleared", "safety_timeout", "over_temp", "vin_drop", "ack_timeout", "disconnected", "info"],
                    "description": "可选，仅筛选指定告警类型"
                }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "get_hex_logs",
            "获取串口收发 Hex 协议帧记录与解码说明。默认排除高频 0xFF 遥测回传帧，确保所有控制命令 TX/ACK/重试/超时完整保留。",
            json!({
                "limit": { "type": "integer", "description": "最多返回条数，1..=300（默认 50）" },
                "include_telemetry_polls": { "type": "boolean", "description": "是否包含高频 0xFF 遥测 RX 帧（默认 false）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "get_comm_diagnostics",
            "获取串口通信诊断计数（轮询发包/收帧/超时、ACK 成功/重试/失败、IO 错误、最近一帧年龄、最后错误）及 AX PP300 屏幕作用域提示。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "list_presets",
            "查看本地快捷预设库（含 1.2V/1.8V/3.3V/5V/12V 试探与烧机预设）及中文界面 5 组本机预设 M0~M4 的影子记录。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "wait_and_sample",
            "等待指定毫秒并持续采集实时遥测，返回等待前后对比、该窗口统计分析、期间触发的新告警与短路诊断。非常适合开启输出/调节参数/启动烧机后观察硬件反应。",
            json!({
                "duration_ms": { "type": "integer", "description": "等待观察时长，200..=10000 ms（默认 1500）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "export_telemetry_csv",
            "将后端缓存的遥测历史导出为带 UTF-8 BOM 的 CSV 文件到文档目录，返回保存路径与行数。",
            json!({
                "window_sec": { "type": "number", "description": "可选，仅导出最近多少秒；省略或 0 导出全部" },
                "prefix": { "type": "string", "description": "文件名前缀（默认 mcp_trace）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "emergency_stop",
            "最高优先级紧急停止：插队立即发送 0x08 OFF 并中止一切脉冲/缓升烧机任务。即使 MCP 处于只读模式也始终允许调用。",
            json!({}),
            &[],
            false,
            false
        ),
        tool_def(
            "probe_port_baud",
            "向指定串口依次尝试常见波特率 [115200, 9600, 57600, 38400, 19200] 发送 0xFF 探测 AX PP300 响应。",
            json!({
                "port_name": { "type": "string", "description": "串口名，例如 COM3" }
            }),
            &["port_name"],
            false,
            false
        ),
        tool_def(
            "connect_serial",
            "连接指定物理串口与波特率的 AX PP300 / PP300S 电源设备。",
            json!({
                "port_name": { "type": "string", "description": "串口名，例如 COM3" },
                "baud_rate": { "type": "integer", "description": "波特率（默认 115200）" }
            }),
            &["port_name"],
            false,
            false
        ),
        tool_def(
            "connect_mock",
            "启动内置离线物理仿真电源（默认 0.45Ω 死短路场景），用于安全演练、自动化测试或复现短路调试流程。",
            json!({}),
            &[],
            false,
            false
        ),
        tool_def(
            "disconnect_device",
            "断开当前串口或模拟电源连接。",
            json!({}),
            &[],
            false,
            false
        ),
        tool_def(
            "set_poll_rate_hz",
            "设置 0xFF 遥测轮询采样频率（2..=20 Hz，常用 5 / 10 / 20）。",
            json!({
                "hz": { "type": "integer", "description": "采样频率 2..=20 Hz" }
            }),
            &["hz"],
            false,
            false
        ),
        tool_def(
            "set_output",
            "打开或关闭电源输出 (0x08)。注意：打开输出前建议先确认电压/限流及安全天花板锁；关闭输出在只读模式下也允许。",
            json!({
                "on": { "type": "boolean", "description": "true=打开输出，false=关闭输出" }
            }),
            &["on"],
            false,
            true
        ),
        tool_def(
            "set_voltage_current",
            "下发电源设定电压 VSET (0x00) 和/或设定限流 ISET (0x01)。受 Rust 后端安全天花板锁硬拦截；仅在电源「数字或曲线界面」生效。",
            json!({
                "voltage_v": { "type": "number", "description": "目标电压，0.00 ~ 30.00 V（0.01V 步进）" },
                "current_a": { "type": "number", "description": "目标限流，0.00 ~ 10.10 A（0.01A 步进）" }
            }),
            &[],
            false,
            true
        ),
        tool_def(
            "set_protections",
            "设置电源硬件保护与定时参数：OVP(0~30.5V)、OCP(0~10.5A)、OPP(10~310W)、OTP(60~100℃)、DELAY(0~9999s)、REV(0~9999s)。",
            json!({
                "ovp_v": { "type": "number", "description": "过压保护 0.00 ~ 30.50 V（数字/曲线界面）" },
                "ocp_a": { "type": "number", "description": "过流保护 0.00 ~ 10.50 A（数字/曲线界面）" },
                "opp_watts": { "type": "integer", "description": "过功率保护 10 ~ 310 W（10W 步进，全界面有效）" },
                "otp_c": { "type": "integer", "description": "过温保护 60 ~ 100 ℃（10℃ 步进，全界面有效）" },
                "delay_s": { "type": "integer", "description": "延时输出 0 ~ 9999 s（数字/曲线界面）" },
                "rev_s": { "type": "integer", "description": "开关翻转周期 0 ~ 9999 s（数字/曲线界面）" }
            }),
            &[],
            false,
            false
        ),
        tool_def(
            "apply_preset",
            "按安全顺序（OVP → OCP → ISET → VSET）下发本地预设或自定义参数组，避免切换瞬间过冲或误触发保护。",
            json!({
                "preset_id": { "type": "string", "description": "可选，本地预设 ID 或名称（见 list_presets）" },
                "voltage_v": { "type": "number", "description": "未传 preset_id 时的目标电压 (V)" },
                "current_a": { "type": "number", "description": "未传 preset_id 时的目标电流 (A)" },
                "ovp_v": { "type": "number", "description": "可选过压保护 (V)，默认 voltage_v + 0.3V" },
                "ocp_a": { "type": "number", "description": "可选过流保护 (A)，默认 current_a + 0.25A" }
            }),
            &[],
            false,
            true
        ),
        tool_def(
            "reset_energy_counters",
            "清零累计电量 (mAh/mWh) 与峰值电流/峰值功率/最低阻抗记录。",
            json!({}),
            &[],
            false,
            false
        ),
        tool_def(
            "update_safety_guard",
            "更新 Rust 后端安全护栏配置（支持局部字段更新）：电压/电流天花板锁、连续通电超时断电、短路解除自动断电及告警阈值。",
            json!({
                "ceiling_lock_enabled": { "type": "boolean", "description": "是否启用电压/电流天花板硬锁" },
                "max_voltage_v": { "type": "number", "description": "安全电压上限 (0.10 ~ 30.00 V)" },
                "max_current_a": { "type": "number", "description": "安全电流上限 (0.05 ~ 10.10 A)" },
                "max_continuous_on_sec": { "type": "integer", "description": "连续输出超时自动断电秒数（0 表示禁用）" },
                "auto_off_on_short_cleared": { "type": "boolean", "description": "检测到短路解除 (CC→CV) 时是否自动断电" },
                "cleared_resistance_ohm": { "type": "number", "description": "判定短路解除的最小阻抗阈值 (Ω)" },
                "temp_warn_c": { "type": "number", "description": "机身温度预警值 (℃)" },
                "vin_low_warn_v": { "type": "number", "description": "输入欠压预警值 (V)" }
            }),
            &[],
            false,
            false
        ),
        tool_def(
            "lock_power_rail",
            "一键锁定待测嵌入式电源轨上限（如 0.8V/1.2V/1.8V/3.3V/5V/12V），启用 Rust 后端防过压硬锁，并默认同步拉紧设备 OVP 与起始注入电压。",
            json!({
                "max_voltage_v": { "type": "number", "description": "待测电源轨耐压上限 (V)，例如 1.2 / 1.8 / 3.3 / 5.0" },
                "max_current_a": { "type": "number", "description": "可选，同步设置安全电流上限 (A)" },
                "apply_to_device": { "type": "boolean", "description": "已连接设备时是否同步下发 OVP=rail+0.25V 和 VSET=min(rail,1.2V)（默认 true）" }
            }),
            &["max_voltage_v"],
            false,
            false
        ),
        tool_def(
            "start_pulse_injection",
            "启动 Rust 后端精准脉冲烧机（周期 ON/OFF），配合热成像仪或松香定位死短路故障点，防止大面积铺铜热扩散与烧断细走线。",
            json!({
                "voltage_v": { "type": "number", "description": "脉冲注入电压 (V)，受安全天花板拦截" },
                "current_a": { "type": "number", "description": "脉冲限流电流 (A)，受安全天花板拦截" },
                "on_ms": { "type": "integer", "description": "单轮导通时长 200..=15000 ms（默认 1000）" },
                "off_ms": { "type": "integer", "description": "单轮休止冷却时长 200..=30000 ms（默认 2000）" },
                "max_cycles": { "type": "integer", "description": "最大脉冲轮数，0 表示持续直至停止（默认 10）" }
            }),
            &["voltage_v", "current_a"],
            false,
            true
        ),
        tool_def(
            "start_current_ramp",
            "启动自动安全缓升：从低电流按步进温和抬升，达到目标发热功率 stop_at_power_w 或 end_a 后自动停靠保持输出，适合定位漏电发热点。",
            json!({
                "voltage_v": { "type": "number", "description": "缓升注入电压 (V)" },
                "start_a": { "type": "number", "description": "起始电流 (A)" },
                "end_a": { "type": "number", "description": "最高目标电流 (A)" },
                "step_a": { "type": "number", "description": "单步电流增量 (A，默认 0.2)" },
                "interval_ms": { "type": "integer", "description": "步进间隔 300..=30000 ms（默认 1500）" },
                "stop_at_power_w": { "type": "number", "description": "可选，达到该发热功率 (W) 自动停止抬流并保持" }
            }),
            &["voltage_v", "start_a", "end_a"],
            false,
            true
        ),
        tool_def(
            "stop_injection",
            "停止当前运行的脉冲烧机或自动缓升任务。",
            json!({
                "turn_off": { "type": "boolean", "description": "停止后是否同时关闭输出（默认 true）" }
            }),
            &[],
            false,
            false
        ),
        tool_def(
            "select_hw_preset_group",
            "切换电源本机中文界面参数列表 M0~M4 (0x09)。仅在电源处于「中文界面」时生效。",
            json!({
                "group": { "type": "integer", "description": "参数列表编号 0..=4" }
            }),
            &["group"],
            false,
            false
        ),
        tool_def(
            "write_hw_preset_group",
            "向电源本机中文界面参数列表 M0~M4 写入全部 6 项参数（电压/电流/OVP/OCP/关断电流/关断时间）。仅在「中文界面」有效。",
            json!({
                "group": { "type": "integer", "description": "参数列表编号 0..=4" },
                "voltage_v": { "type": "number", "description": "电压 0..=30 V" },
                "current_a": { "type": "number", "description": "电流 0..=10.1 A" },
                "ovp_v": { "type": "number", "description": "过压保护 0..=30.5 V" },
                "ocp_a": { "type": "number", "description": "过流保护 0..=10.5 A" },
                "cutoff_current_a": { "type": "number", "description": "关断电流 0..=10 A（默认 0）" },
                "cutoff_time_value": { "type": "integer", "description": "关断时间数值（秒/分 0..=60，时 0..=99，默认 0）" },
                "cutoff_time_unit": { "type": "string", "enum": ["seconds", "minutes", "hours"], "description": "关断时间单位（默认 minutes）" }
            }),
            &["group", "voltage_v", "current_a"],
            false,
            true
        ),
        tool_def(
            "send_raw_hex_frame",
            "发送自定义原始十六进制串口帧（如 A5 FF 00 00 FF 5A）并返回设备回传字节。需在 MCP 面板显式开启「允许发送原始 Hex 帧」，且同样受安全天花板拦截。",
            json!({
                "hex": { "type": "string", "description": "空格或逗号分隔的十六进制字节，例如 \"A5 FF 00 00 FF 5A\"" },
                "expect_ack": { "type": "boolean", "description": "是否等待 0x01 ACK（默认：0xFF 查询为 false，其余为 true）" }
            }),
            &["hex"],
            false,
            true
        ),
        tool_def(
            "update_mock_scenario",
            "在模拟电源模式下实时切换虚拟板卡负载（死短路/漏电/间歇性短路/正常板卡/开路）、模拟吹掉故障电容解除短路，或调整输入电压。",
            json!({
                "profile_kind": {
                    "type": "string",
                    "enum": ["open_circuit", "normal_board", "dead_short", "intermittent_short"],
                    "description": "可选，目标仿真负载类型"
                },
                "resistance_ohm": { "type": "number", "description": "dead_short 或 normal_board 的阻值 (Ω)" },
                "short_ohm": { "type": "number", "description": "intermittent_short 的短路阻值 (Ω)" },
                "normal_ohm": { "type": "number", "description": "intermittent_short 的正常阻值 (Ω)" },
                "trigger_short_cleared": { "type": "boolean", "description": "设为 true 立即模拟短路电容被吹掉（阻值跳变至 48Ω）" },
                "input_voltage_v": { "type": "number", "description": "模拟电源输入电压 Vin (5..=36 V)" }
            }),
            &[],
            false,
            false
        ),
        tool_def(
            "control_ui",
            "操控上位机桌面界面：切换主工作台页签（主控/短路烧机/本机预设/设置）、展开/收起底部调试抽屉（Hex/事件/仿真/MCP日志），或显示/隐藏置顶迷你悬浮窗 (Mini HUD)。",
            json!({
                "tab": { "type": "string", "enum": ["dashboard", "short", "hw_presets", "settings"], "description": "切换主页面标签" },
                "drawer": { "type": "string", "enum": ["open", "close"], "description": "展开或收起底部抽屉" },
                "drawer_tab": { "type": "string", "enum": ["hex", "events", "sim", "mcp"], "description": "切换底部抽屉页签" },
                "mini_hud": { "type": "string", "enum": ["open", "close", "toggle"], "description": "控制置顶迷你悬浮窗" }
            }),
            &[],
            false,
            false
        ),
    ])
}

fn mcp_resources_list() -> Value {
    json!([
        {
            "uri": "axpp300s://snapshot",
            "name": "Live Power Supply Snapshot",
            "description": "当前上位机完整实时快照（连接、遥测、影子设定、安全护栏、注入任务、通信诊断）",
            "mimeType": "application/json"
        },
        {
            "uri": "axpp300s://telemetry/latest",
            "name": "Latest Telemetry & Short Diagnosis",
            "description": "最新遥测数值与实时短路阻抗诊断结论",
            "mimeType": "application/json"
        },
        {
            "uri": "axpp300s://alerts",
            "name": "Recent Alerts & State Transitions",
            "description": "最近 100 条告警与状态跃迁记录",
            "mimeType": "application/json"
        },
        {
            "uri": "axpp300s://hex/recent",
            "name": "Recent Control Hex Frames",
            "description": "最近 100 条控制指令与 ACK 串口 Hex 帧记录",
            "mimeType": "application/json"
        },
        {
            "uri": "axpp300s://protocol/reference",
            "name": "AX PP300/PP300S Serial Protocol Reference",
            "description": "AX PP300 串口协议帧结构、命令表、校验规则与界面作用域说明",
            "mimeType": "text/markdown"
        }
    ])
}

fn read_resource(uri: &str, mgr: &Arc<DeviceManager>) -> Result<(&'static str, String), String> {
    match uri {
        "axpp300s://snapshot" => {
            let payload = json!({
                "snapshot": mgr.snapshot(),
                "diagnostics": mgr.diagnostics(),
                "short_diagnosis": mgr.diagnose_short_circuit(),
            });
            Ok((
                "application/json",
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            ))
        }
        "axpp300s://telemetry/latest" => {
            let snap = mgr.snapshot();
            let payload = json!({
                "telemetry": snap.latest_telemetry.as_ref().map(format_telemetry_rich),
                "short_diagnosis": mgr.diagnose_short_circuit(),
            });
            Ok((
                "application/json",
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            ))
        }
        "axpp300s://alerts" => {
            let alerts = mgr.alerts(100, None);
            Ok((
                "application/json",
                serde_json::to_string_pretty(&alerts).unwrap_or_default(),
            ))
        }
        "axpp300s://hex/recent" => {
            let logs = mgr.hex_logs(100, false);
            Ok((
                "application/json",
                serde_json::to_string_pretty(&logs).unwrap_or_default(),
            ))
        }
        "axpp300s://protocol/reference" => Ok(("text/markdown", PROTOCOL_REFERENCE_MD.to_string())),
        _ => Err(format!("Unknown resource URI: {uri}")),
    }
}

const PROTOCOL_REFERENCE_MD: &str = r#"# AX PP300 / PP300S 串口通信协议速查

## 1. 发送帧格式（6 字节）
`[0xA5, CMD, DATA_LO, DATA_HI, CHECKSUM, 0x5A]`
- 小端序：`u16 = DATA_LO | (DATA_HI << 8)`
- 校验和：`CHECKSUM = (CMD + DATA_LO + DATA_HI) & 0xFF`
- 写指令确认：设备成功执行后返回单字节 `0x01` (ACK)

## 2. 0xFF 数据查询回传帧（15 字节）
`[0xA5, V_LO, V_HI, I_LO, I_HI, P_LO, P_HI, VIN_LO, VIN_HI, T_LO, T_HI, MODE, ON, CHECKSUM, 0x5A]`
- `V`：1mV 单位；`I`：1mA 单位；`P`：10mW 单位；`Vin`：10mV 单位；`Temp`：0.1℃ 单位
- `MODE`：`0x00=CV`, `0x01=CC`；`ON`：`0x00=OFF`, `0x01=ON`
- `CHECKSUM = sum(frame[1..=12]) & 0xFF`

## 3. 指令表与屏幕界面作用域
| 指令 | 含义 | 单位/范围 | 生效界面 |
|---|---|---|---|
| `0x00` | VSET 设置电压 | 10mV (0..=3000 => 0~30V) | 仅数字/曲线界面 |
| `0x01` | ISET 设置电流 | 10mA (0..=1010 => 0~10.1A) | 仅数字/曲线界面 |
| `0x02` | OVP 过压保护 | 10mV (0..=3050 => 0~30.5V) | 仅数字/曲线界面 |
| `0x03` | OCP 过流保护 | 10mA (0..=1050 => 0~10.5A) | 仅数字/曲线界面 |
| `0x04` | DELAY 延时输出 | 1s (0..=9999) | 仅数字/曲线界面 |
| `0x05` | REV 开关翻转时间 | 1s (0..=9999) | 仅数字/曲线界面 |
| `0x06` | OPP 过功率保护 | raw 0..=30 (W = raw*10 + 10) | 全界面 |
| `0x07` | OTP 过温保护 | raw 6..=10 (℃ = raw*10) | 全界面 |
| `0x08` | 输出开关 | 0=OFF, 1=ON | 全界面 |
| `0x09` | 切换中文参数列表 | 0..=4 | 仅中文界面 |
| `0x0A..0x4F` | 5 组列表 V/I/OVP/OCP/关断电流/关断时间 | 步进 0x10 / 组 | 仅中文界面 |
| `0xFF` | 实时数据查询 | 返回 15 字节帧 | 全界面 |
"#;

fn mcp_prompts_list() -> Value {
    json!([
        {
            "name": "investigate-issue",
            "description": "系统排查当前被测板供电异常、限流、掉压、过温或串口通信问题",
            "arguments": [
                {
                    "name": "symptom",
                    "description": "可选，描述用户观察到的现象（例如：上电立刻掉压 / 频繁断电 / 命令无响应）",
                    "required": false
                }
            ]
        },
        {
            "name": "safe-short-circuit-hunt",
            "description": "按安全规范执行嵌入式主板短路定位流程（锁定电源轨天花板 → 测阻抗 → 缓升或脉冲烧机 → 监测 CC→CV 解除）",
            "arguments": [
                {
                    "name": "rail_voltage",
                    "description": "待测电源轨额定电压，例如 3.3V / 1.8V / 1.2V / 5V",
                    "required": true
                }
            ]
        },
        {
            "name": "diagnose-comm-failure",
            "description": "排查 AX PP300S 串口连接失败、波特率不匹配、ACK 超时或界面模式不匹配问题",
            "arguments": []
        }
    ])
}

fn get_prompt(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "investigate-issue" => {
            let symptom = arg_str(args, "symptom").unwrap_or("请全面体检当前电源与被测板状态");
            Ok(json!({
                "description": "AX PP300S 上位机与被测板综合问题排查",
                "messages": [{
                    "role": "user",
                    "content": {
                        "type": "text",
                        "text": format!(
                            "请使用 AX PP300S Studio 的只读诊断工具排查以下问题：{symptom}\n\
                             建议步骤：\n\
                             1. 调用 `get_status` 和 `diagnose_short_circuit` 获取当前电压/电流/功率/等效阻抗/CV-CC/安全护栏状态。\n\
                             2. 调用 `analyze_telemetry(window_sec=120)` 检查近期波动与自动异常检测结论。\n\
                             3. 调用 `get_alerts` 与 `get_hex_logs` 查看告警历史与最近控制帧/ACK 交互。\n\
                             4. 调用 `get_comm_diagnostics` 排除串口丢包或界面模式不匹配。\n\
                             5. 汇总根因判断，并在执行任何改变输出电压/电流的操作前说明风险与安全护栏设置。"
                        )
                    }
                }]
            }))
        }
        "safe-short-circuit-hunt" => {
            let rail = arg_str(args, "rail_voltage").unwrap_or("3.3V");
            Ok(json!({
                "description": "嵌入式电源轨安全短路排查流程",
                "messages": [{
                    "role": "user",
                    "content": {
                        "type": "text",
                        "text": format!(
                            "我需要排查一条额定耐压 {rail} 的嵌入式电源轨短路。请严格遵循安全规范协助操作 AX PP300S：\n\
                             1. 先调用 `get_status` 检查连接状态和当前输出状态。\n\
                             2. 调用 `lock_power_rail` 锁定该电源轨安全电压天花板，防止误设高压损坏芯片。\n\
                             3. 用低电压（≤1.0V 或不超过轨压）+ 小电流（如 0.3A~0.5A）短时试探上电，调用 `wait_and_sample` 测算等效短路阻抗 R_eq。\n\
                             4. 根据 `diagnose_short_circuit` 结论：若为 <1Ω 死短路，建议脉冲烧机 `start_pulse_injection` 配合热成像/松香定位；若为 1~15Ω 漏电，使用 `start_current_ramp` 缓升至目标热功率（如 1.0~1.5W）。\n\
                             5. 密切关注告警与 CC→CV 短路解除事件，必要时随时调用 `emergency_stop`。"
                        )
                    }
                }]
            }))
        }
        "diagnose-comm-failure" => Ok(json!({
            "description": "AX PP300S 串口协议与通信故障排查",
            "messages": [{
                "role": "user",
                "content": {
                    "type": "text",
                    "text": "请排查 AX PP300S 串口通信问题：\n\
                             1. 调用 `list_serial_ports` 确认是否识别到 CH340 串口。\n\
                             2. 调用 `get_comm_diagnostics` 和 `get_hex_logs(include_telemetry_polls=false)` 检查轮询超时、ACK 失败与原始帧。\n\
                             3. 若出现 0x00~0x05 无 ACK，提示用户检查电源屏幕是否处于「数字或曲线界面」；若 0x09~0x4F 无 ACK，提示切换到「中文界面」。\n\
                             4. 如需确认波特率，可调用 `probe_port_baud` 自动探测。"
                }
            }]
        })),
        other => Err(format!("Unknown prompt: {other}")),
    }
}

// ==================== Stdio ↔ Streamable HTTP 桥接模式 ====================

/// 供仅支持 stdio 传输的 MCP 客户端调用：
/// `axpp300s-studio.exe --mcp-stdio [--port 19300] [--url http://127.0.0.1:19300/mcp]`
pub fn run_stdio_bridge(args: &[String]) -> i32 {
    let (host, port, path) = resolve_bridge_target(args);
    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut session_id: Option<String> = None;

    for line_res in BufReader::new(stdin.lock()).lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match http_post_mcp(&host, port, &path, trimmed.as_bytes(), session_id.as_deref()) {
            Ok((status_code, new_sid, resp_body)) => {
                if let Some(sid) = new_sid {
                    session_id = Some(sid);
                }
                if status_code == 202 || resp_body.trim().is_empty() {
                    continue;
                }
                let single_line = resp_body.replace(['\r', '\n'], " ");
                if writeln!(out, "{single_line}").is_err() || out.flush().is_err() {
                    break;
                }
            }
            Err(err_msg) => {
                // 如果请求带 id，返回标准 JSON-RPC 错误方便客户端与 AI 诊断
                if let Ok(req_val) = serde_json::from_str::<Value>(trimmed) {
                    if let Some(id) = req_val.get("id").cloned() {
                        let rpc_err = jsonrpc_error(
                            id,
                            -32000,
                            format!(
                                "无法连接到运行中的 AX PP300S Studio (http://{host}:{port}{path}): {err_msg}。请先启动上位机桌面软件并确认「MCP AI 服务」已开启。"
                            ),
                        );
                        let _ = writeln!(out, "{rpc_err}");
                        let _ = out.flush();
                    }
                }
            }
        }
    }
    0
}

fn resolve_bridge_target(args: &[String]) -> (String, u16, String) {
    let mut port = DEFAULT_MCP_PORT;
    let mut custom_url = std::env::var("AXPP300S_MCP_URL").ok();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                if let Some(p) = args.get(i + 1).and_then(|s| s.parse::<u16>().ok()) {
                    port = p;
                    i += 1;
                }
            }
            "--url" | "--mcp-url" => {
                if let Some(u) = args.get(i + 1) {
                    custom_url = Some(u.clone());
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    if let Some(url) = custom_url {
        if let Some(parsed) = parse_http_url(&url) {
            return parsed;
        }
    }
    ("127.0.0.1".to_string(), port, "/mcp".to_string())
}

fn parse_http_url(url: &str) -> Option<(String, u16, String)> {
    let rest = url.strip_prefix("http://")?;
    let (host_port, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].to_string()),
        None => (rest, "/mcp".to_string()),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()?),
        None => (host_port.to_string(), 80),
    };
    Some((host, port, path))
}

fn http_post_mcp(
    host: &str,
    port: u16,
    path: &str,
    body: &[u8],
    session_id: Option<&str>,
) -> Result<(u16, Option<String>, String), String> {
    let addr = format!("{host}:{port}");
    let mut stream = TcpStream::connect(&addr).map_err(|e| e.to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(10)));

    let mut req = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {addr}\r\n\
         Content-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n",
        body.len()
    );
    if let Some(sid) = session_id {
        req.push_str(&format!("Mcp-Session-Id: {sid}\r\n"));
    }
    req.push_str("\r\n");

    stream
        .write_all(req.as_bytes())
        .and_then(|_| stream.write_all(body))
        .and_then(|_| stream.flush())
        .map_err(|e| format!("写入 HTTP 请求失败: {e}"))?;

    let mut raw = Vec::new();
    stream
        .read_to_end(&mut raw)
        .map_err(|e| format!("读取 HTTP 响应失败: {e}"))?;

    let header_end = find_header_end(&raw).ok_or_else(|| "无效 HTTP 响应头".to_string())?;
    let head_str =
        std::str::from_utf8(&raw[..header_end - 4]).map_err(|_| "响应头非 UTF-8".to_string())?;
    let mut lines = head_str.split("\r\n");
    let status_line = lines.next().unwrap_or("");
    let status_code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(500);

    let mut resp_sid = None;
    let mut is_chunked = false;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            if kl == "mcp-session-id" {
                resp_sid = Some(v.trim().to_string());
            } else if kl == "transfer-encoding" && v.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            }
        }
    }

    let body_bytes = if is_chunked {
        let mut empty: &[u8] = &[];
        read_chunked_body(&mut empty, &raw[header_end..])?
    } else {
        raw[header_end..].to_vec()
    };

    let body_text = String::from_utf8_lossy(&body_bytes).to_string();
    Ok((status_code, resp_sid, body_text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_origin_validation() {
        assert!(is_allowed_origin("http://localhost:1420"));
        assert!(is_allowed_origin("http://127.0.0.1:19300"));
        assert!(is_allowed_origin("tauri://localhost"));
        assert!(is_allowed_origin("null"));
        assert!(!is_allowed_origin("https://evil.example.com"));
        assert!(!is_allowed_origin("http://localhost.evil.com"));
    }

    #[test]
    fn test_parse_hex_and_url() {
        let bytes = parse_hex_string("A5 FF 00 00 FF 5A").unwrap();
        assert_eq!(bytes, vec![0xA5, 0xFF, 0x00, 0x00, 0xFF, 0x5A]);
        let bytes2 = parse_hex_string("0xA5,0x08,0x01,0x00,0x09,0x5A").unwrap();
        assert_eq!(bytes2, vec![0xA5, 0x08, 0x01, 0x00, 0x09, 0x5A]);
        assert!(parse_hex_string("ZZ").is_err());

        assert_eq!(
            parse_http_url("http://127.0.0.1:19300/mcp"),
            Some(("127.0.0.1".to_string(), 19300, "/mcp".to_string()))
        );
    }

    #[test]
    fn test_chunked_decoder() {
        let payload = b"5\r\nhello\r\n6\r\n world\r\n0\r\n\r\n";
        let mut empty: &[u8] = &[];
        let decoded = read_chunked_body(&mut empty, payload).unwrap();
        assert_eq!(decoded, b"hello world");
    }

    #[test]
    fn test_tools_schema_well_formed() {
        let tools = mcp_tools_schema();
        let arr = tools.as_array().expect("tools list must be an array");
        assert!(arr.len() >= 25);
        for t in arr {
            assert!(t.get("name").and_then(|v| v.as_str()).is_some());
            assert!(t.get("description").and_then(|v| v.as_str()).is_some());
            assert_eq!(
                t.pointer("/inputSchema/type").and_then(|v| v.as_str()),
                Some("object")
            );
        }
    }
}
