use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::mock_device::{MockScenarioUpdate, MockTransport};
use crate::protocol::{
    describe_rx_telemetry, describe_tx_frame, extract_telemetry_frame, format_hex,
    opp_watts_to_raw, otp_c_to_raw, AxCommand, RawTelemetry, RegulationMode, ACK_BYTE, FRAME_HEAD,
    FRAME_TAIL, TX_FRAME_LEN,
};
pub use crate::storage::{
    ChartDisplaySettings, ConnectSyncSettings, SafetyGuardConfig, ThemeMode,
};
use crate::storage::{
    load_config, save_config, save_csv_export, HwPresetGroup, LocalPreset, McpSettings,
    PersistedConfig, ShadowSettings,
};
use crate::transport::{PowerTransport, SerialTransport};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionStatus {
    pub connected: bool,
    pub is_mock: bool,
    pub port_name: Option<String>,
    pub baud_rate: u32,
    pub poll_hz: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryPacket {
    pub timestamp_ms: u64,
    pub voltage_mv: u16,
    pub current_ma: u16,
    pub power_10mw: u16,
    pub input_voltage_10mv: u16,
    pub temp_01c: u16,
    pub mode: RegulationMode,
    pub output_on: bool,
    /// 等效阻抗 (Ω)，当电流 < 5mA 或输出关闭时为 None
    pub resistance_ohm: Option<f64>,
    pub mah_acc: f64,
    pub mwh_acc: f64,
    pub continuous_on_sec: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InjectionMode {
    Idle,
    Pulse,
    Ramp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InjectionStatus {
    pub mode: InjectionMode,
    pub running: bool,
    pub phase_on: bool,
    pub current_cycle: u32,
    pub max_cycles: u32,
    pub current_step_ma: u16,
    pub target_ma: u16,
    pub detail: String,
}

impl Default for InjectionStatus {
    fn default() -> Self {
        Self {
            mode: InjectionMode::Idle,
            running: false,
            phase_on: false,
            current_cycle: 0,
            max_cycles: 0,
            current_step_ma: 0,
            target_ma: 0,
            detail: "待机".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlertKind {
    EnteredCc,
    ShortCleared,
    SafetyTimeout,
    OverTemp,
    VinDrop,
    AckTimeout,
    Disconnected,
    Info,
}

impl AlertKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AlertKind::EnteredCc => "entered_cc",
            AlertKind::ShortCleared => "short_cleared",
            AlertKind::SafetyTimeout => "safety_timeout",
            AlertKind::OverTemp => "over_temp",
            AlertKind::VinDrop => "vin_drop",
            AlertKind::AckTimeout => "ack_timeout",
            AlertKind::Disconnected => "disconnected",
            AlertKind::Info => "info",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertEvent {
    pub timestamp_ms: u64,
    pub kind: AlertKind,
    pub title: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HexLogEntry {
    pub timestamp_ms: u64,
    pub direction: String, // "TX" | "RX" | "SYS"
    pub hex: String,
    pub summary: String,
    pub ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PulseConfig {
    pub on_ms: u64,
    pub off_ms: u64,
    pub max_cycles: u32, // 0 = 无限循环直至手动停止
    pub voltage_mv: u16,
    pub current_ma: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RampConfig {
    pub voltage_mv: u16,
    pub start_ma: u16,
    pub end_ma: u16,
    pub step_ma: u16,
    pub interval_ms: u64,
    pub stop_at_power_mw: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSnapshot {
    pub connection: ConnectionStatus,
    pub latest_telemetry: Option<TelemetryPacket>,
    pub shadow: ShadowSettings,
    pub presets: Vec<LocalPreset>,
    pub safety: SafetyGuardConfig,
    pub injection: InjectionStatus,
    pub theme_mode: ThemeMode,
    pub connect_sync: ConnectSyncSettings,
    pub chart_display: Option<ChartDisplaySettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowOverrideResult {
    pub saved: Vec<String>,
    pub applied: Vec<String>,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HwGuardPatch {
    pub ovp_mv: Option<u16>,
    pub ocp_ma: Option<u16>,
    pub opp_watts: Option<u16>,
    pub otp_c: Option<u16>,
    pub delay_s: Option<u16>,
    pub rev_s: Option<u16>,
    pub push_to_device: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowOverrideOptions {
    pub include_hw_guard: bool,
    pub include_setpoints: bool,
}

impl Default for ShadowOverrideOptions {
    fn default() -> Self {
        Self {
            include_hw_guard: true,
            include_setpoints: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CommDiagnostics {
    pub connected_since_ms: Option<u64>,
    pub polls_sent: u64,
    pub telemetry_received: u64,
    pub poll_timeouts: u64,
    pub commands_sent: u64,
    pub ack_success: u64,
    pub ack_retries: u64,
    pub ack_failures: u64,
    pub io_errors: u64,
    pub last_telemetry_ms: Option<u64>,
    pub last_error: Option<String>,
    pub peak_current_ma: u16,
    pub peak_power_10mw: u16,
    pub min_resistance_ohm: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricStats {
    pub min: f64,
    pub max: f64,
    pub avg: f64,
    pub latest: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryAnalysis {
    pub window_sec: f64,
    pub sample_count: usize,
    pub total_buffered: usize,
    pub start_timestamp_ms: Option<u64>,
    pub end_timestamp_ms: Option<u64>,
    pub duration_sec: f64,
    pub voltage_v: Option<MetricStats>,
    pub current_a: Option<MetricStats>,
    pub power_w: Option<MetricStats>,
    pub resistance_ohm: Option<MetricStats>,
    pub temp_c: Option<MetricStats>,
    pub vin_v: Option<MetricStats>,
    pub cc_ratio_pct: f64,
    pub output_on_ratio_pct: f64,
    pub mah_delta: f64,
    pub mwh_delta: f64,
    pub anomalies: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortDiagnosis {
    pub level: String,
    pub label: String,
    pub hint: String,
    pub output_on: bool,
    pub mode: Option<RegulationMode>,
    pub voltage_v: Option<f64>,
    pub current_a: Option<f64>,
    pub power_w: Option<f64>,
    pub resistance_ohm: Option<f64>,
    pub min_resistance_ohm: Option<f64>,
    pub ceiling_lock_enabled: bool,
    pub max_voltage_v: f64,
    pub max_current_a: f64,
    pub recommended_actions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiActionEvent {
    pub tab: Option<String>,
    pub drawer_open: Option<bool>,
    pub drawer_tab: Option<String>,
    pub toast_message: Option<String>,
    pub toast_type: Option<String>,
}

const MAX_TELEMETRY_HISTORY: usize = 6000;
const MAX_ALERT_HISTORY: usize = 200;
const MAX_HEX_CONTROL_LOGS: usize = 300;
const MAX_HEX_ALL_LOGS: usize = 300;

enum WorkerRequest {
    SendCommand {
        cmd: AxCommand,
        reply: mpsc::Sender<Result<(), String>>,
    },
    SendRaw {
        bytes: Vec<u8>,
        expect_ack: bool,
        reply: mpsc::Sender<Result<String, String>>,
    },
    EmergencyStop {
        reply: mpsc::Sender<Result<(), String>>,
    },
    UpdateSafety(SafetyGuardConfig),
    SetPollHz(u8),
    ResetEnergy,
    StartPulse {
        cfg: PulseConfig,
        reply: mpsc::Sender<Result<(), String>>,
    },
    StartRamp {
        cfg: RampConfig,
        reply: mpsc::Sender<Result<(), String>>,
    },
    StopInjection {
        turn_off: bool,
    },
    UpdateMock(MockScenarioUpdate),
    Shutdown,
}

enum ActiveInjection {
    None,
    Pulse {
        cfg: PulseConfig,
        current_cycle: u32,
        phase_on: bool,
        phase_started: Instant,
    },
    Ramp {
        cfg: RampConfig,
        current_ma: u16,
        last_step: Instant,
    },
}

struct SharedState {
    connection: ConnectionStatus,
    latest_telemetry: Option<TelemetryPacket>,
    config: PersistedConfig,
    safety: SafetyGuardConfig,
    injection: InjectionStatus,
    telemetry_history: VecDeque<TelemetryPacket>,
    alert_history: VecDeque<AlertEvent>,
    hex_control_logs: VecDeque<HexLogEntry>,
    hex_all_logs: VecDeque<HexLogEntry>,
    diagnostics: CommDiagnostics,
}

pub struct DeviceManager {
    app: AppHandle,
    shared: Arc<Mutex<SharedState>>,
    tx: Mutex<Option<mpsc::Sender<WorkerRequest>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    stop_flag: Mutex<Option<Arc<AtomicBool>>>,
}

impl DeviceManager {
    pub fn new(app: AppHandle) -> Self {
        let cfg = load_config(&app);
        let initial_safety = cfg.safety.clone();
        let shared = Arc::new(Mutex::new(SharedState {
            connection: ConnectionStatus {
                connected: false,
                is_mock: false,
                port_name: cfg.last_port.clone(),
                baud_rate: cfg.last_baud,
                poll_hz: cfg.poll_hz.clamp(2, 20),
            },
            latest_telemetry: None,
            config: cfg,
            safety: initial_safety,
            injection: InjectionStatus::default(),
            telemetry_history: VecDeque::with_capacity(512),
            alert_history: VecDeque::with_capacity(64),
            hex_control_logs: VecDeque::with_capacity(128),
            hex_all_logs: VecDeque::with_capacity(128),
            diagnostics: CommDiagnostics::default(),
        }));
        Self {
            app,
            shared,
            tx: Mutex::new(None),
            worker: Mutex::new(None),
            stop_flag: Mutex::new(None),
        }
    }

    pub fn emit_ui_action(&self, action: UiActionEvent) {
        let _ = self.app.emit("ui-action", &action);
    }

    pub fn get_mcp_settings(&self) -> McpSettings {
        self.shared.lock().unwrap().config.mcp.clone()
    }

    pub fn save_mcp_settings(&self, settings: McpSettings) -> Result<McpSettings, String> {
        let mut s = self.shared.lock().unwrap();
        s.config.mcp = settings.clone();
        save_config(&self.app, &s.config)?;
        Ok(settings)
    }

    pub fn get_theme_mode(&self) -> ThemeMode {
        self.shared.lock().unwrap().config.theme_mode
    }

    pub fn set_theme_mode(&self, mode: ThemeMode) -> Result<ThemeMode, String> {
        {
            let mut s = self.shared.lock().unwrap();
            s.config.theme_mode = mode;
            save_config(&self.app, &s.config)?;
        }
        let _ = self.app.emit("theme-state", mode);
        Ok(mode)
    }

    pub fn update_connect_sync(
        &self,
        cfg: ConnectSyncSettings,
    ) -> Result<ConnectSyncSettings, String> {
        {
            let mut s = self.shared.lock().unwrap();
            s.config.connect_sync = cfg.clone();
            save_config(&self.app, &s.config)?;
        }
        let _ = self.app.emit("connect-sync-state", &cfg);
        Ok(cfg)
    }

    pub fn update_chart_display(
        &self,
        cfg: ChartDisplaySettings,
    ) -> Result<ChartDisplaySettings, String> {
        let sanitized = cfg.sanitized();
        {
            let mut s = self.shared.lock().unwrap();
            s.config.chart_display = Some(sanitized.clone());
            save_config(&self.app, &s.config)?;
        }
        let _ = self.app.emit("chart-display-state", &sanitized);
        Ok(sanitized)
    }

    pub fn snapshot(&self) -> AppSnapshot {
        let s = self.shared.lock().unwrap();
        AppSnapshot {
            connection: s.connection.clone(),
            latest_telemetry: s.latest_telemetry.clone(),
            shadow: s.config.shadow.clone(),
            presets: s.config.presets.clone(),
            safety: s.safety.clone(),
            injection: s.injection.clone(),
            theme_mode: s.config.theme_mode,
            connect_sync: s.config.connect_sync.clone(),
            chart_display: s.config.chart_display.clone().map(|c| c.sanitized()),
        }
    }

    pub fn connect_serial(&self, port_name: String, baud_rate: u32) -> Result<ConnectionStatus, String> {
        self.disconnect();
        let transport = SerialTransport::open(&port_name, baud_rate)?;
        self.start_worker(Box::new(transport), Some(port_name), baud_rate, false)
    }

    pub fn connect_mock(&self) -> Result<ConnectionStatus, String> {
        self.disconnect();
        let transport = MockTransport::new();
        self.start_worker(Box::new(transport), Some("MOCK-PP300S".to_string()), 115200, true)
    }

    fn start_worker(
        &self,
        transport: Box<dyn PowerTransport>,
        port_name: Option<String>,
        baud_rate: u32,
        is_mock: bool,
    ) -> Result<ConnectionStatus, String> {
        let (req_tx, req_rx) = mpsc::channel::<WorkerRequest>();
        let stop_flag = Arc::new(AtomicBool::new(false));

        let (poll_hz, safety_init, status) = {
            let mut s = self.shared.lock().unwrap();
            s.connection = ConnectionStatus {
                connected: true,
                is_mock,
                port_name: port_name.clone(),
                baud_rate,
                poll_hz: s.connection.poll_hz.clamp(2, 20),
            };
            s.diagnostics = CommDiagnostics {
                connected_since_ms: Some(now_ms()),
                ..CommDiagnostics::default()
            };
            if !is_mock {
                s.config.last_port = port_name;
                s.config.last_baud = baud_rate;
                let _ = save_config(&self.app, &s.config);
            }
            (s.connection.poll_hz, s.safety.clone(), s.connection.clone())
        };

        let app_clone = self.app.clone();
        let shared_clone = Arc::clone(&self.shared);
        let stop_clone = Arc::clone(&stop_flag);

        let handle = thread::spawn(move || {
            worker_loop(
                app_clone,
                shared_clone,
                transport,
                req_rx,
                stop_clone,
                poll_hz,
                safety_init,
            );
        });

        *self.tx.lock().unwrap() = Some(req_tx);
        *self.worker.lock().unwrap() = Some(handle);
        *self.stop_flag.lock().unwrap() = Some(stop_flag);

        let _ = self.app.emit("connection-state", &status);
        Ok(status)
    }

    pub fn disconnect(&self) -> ConnectionStatus {
        if let Some(flag) = self.stop_flag.lock().unwrap().take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(tx) = self.tx.lock().unwrap().take() {
            let _ = tx.send(WorkerRequest::Shutdown);
        }
        if let Some(handle) = self.worker.lock().unwrap().take() {
            let _ = handle.join();
        }
        let status = {
            let mut s = self.shared.lock().unwrap();
            s.connection.connected = false;
            s.connection.is_mock = false;
            s.injection = InjectionStatus::default();
            s.connection.clone()
        };
        let _ = self.app.emit("connection-state", &status);
        let _ = self.app.emit("injection-state", InjectionStatus::default());
        status
    }

    pub fn send_command(&self, cmd: AxCommand) -> Result<(), String> {
        // 先做一层前置安全检查（Rust 后端兜底拦截，防止前端绕过）
        {
            let s = self.shared.lock().unwrap();
            validate_safety_for_command(&s.safety, &cmd)?;
        }

        let tx = self
            .tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "尚未连接电源设备".to_string())?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(WorkerRequest::SendCommand {
            cmd,
            reply: reply_tx,
        })
        .map_err(|_| "设备通信线程已停止".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "等待设备响应超时".to_string())?
    }

    pub fn emergency_stop(&self) -> Result<(), String> {
        let tx = self
            .tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "尚未连接电源设备".to_string())?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(WorkerRequest::EmergencyStop { reply: reply_tx })
            .map_err(|_| "设备通信线程已停止".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(2))
            .map_err(|_| "急停指令超时".to_string())?
    }

    pub fn send_raw_hex(&self, bytes: Vec<u8>, expect_ack: bool) -> Result<String, String> {
        {
            let s = self.shared.lock().unwrap();
            validate_safety_for_raw_hex(&s.safety, &bytes)?;
        }
        let tx = self
            .tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "尚未连接电源设备".to_string())?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(WorkerRequest::SendRaw {
            bytes,
            expect_ack,
            reply: reply_tx,
        })
        .map_err(|_| "设备通信线程已停止".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "发送原始帧超时".to_string())?
    }

    pub fn update_safety(&self, cfg: SafetyGuardConfig) -> SafetyGuardConfig {
        {
            let mut s = self.shared.lock().unwrap();
            s.safety = cfg.clone();
            s.config.safety = cfg.clone();
            let _ = save_config(&self.app, &s.config);
        }
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(WorkerRequest::UpdateSafety(cfg.clone()));
        }
        let _ = self.app.emit("safety-state", &cfg);
        cfg
    }

    pub fn set_poll_hz(&self, hz: u8) -> u8 {
        let clamped = hz.clamp(2, 20);
        let status = {
            let mut s = self.shared.lock().unwrap();
            s.connection.poll_hz = clamped;
            s.config.poll_hz = clamped;
            let _ = save_config(&self.app, &s.config);
            s.connection.clone()
        };
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(WorkerRequest::SetPollHz(clamped));
        }
        let _ = self.app.emit("connection-state", &status);
        clamped
    }

    pub fn reset_energy(&self) {
        {
            let mut s = self.shared.lock().unwrap();
            s.diagnostics.peak_current_ma = 0;
            s.diagnostics.peak_power_10mw = 0;
            s.diagnostics.min_resistance_ohm = None;
        }
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(WorkerRequest::ResetEnergy);
        }
    }

    pub fn start_pulse(&self, cfg: PulseConfig) -> Result<(), String> {
        {
            let s = self.shared.lock().unwrap();
            if s.safety.ceiling_lock_enabled && cfg.voltage_mv > s.safety.max_voltage_mv {
                return Err(format!(
                    "脉冲电压 {:.2}V 超过安全天花板 {:.2}V，已拦截！",
                    cfg.voltage_mv as f64 / 1000.0,
                    s.safety.max_voltage_mv as f64 / 1000.0
                ));
            }
            if s.safety.ceiling_lock_enabled && cfg.current_ma > s.safety.max_current_ma {
                return Err(format!(
                    "脉冲电流 {:.2}A 超过安全电流上限 {:.2}A，已拦截！",
                    cfg.current_ma as f64 / 1000.0,
                    s.safety.max_current_ma as f64 / 1000.0
                ));
            }
        }
        let tx = self
            .tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "尚未连接电源设备".to_string())?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(WorkerRequest::StartPulse {
            cfg,
            reply: reply_tx,
        })
        .map_err(|_| "设备通信线程已停止".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "启动脉冲烧机超时".to_string())?
    }

    pub fn start_ramp(&self, cfg: RampConfig) -> Result<(), String> {
        {
            let s = self.shared.lock().unwrap();
            if s.safety.ceiling_lock_enabled && cfg.voltage_mv > s.safety.max_voltage_mv {
                return Err(format!(
                    "缓升电压 {:.2}V 超过安全天花板 {:.2}V，已拦截！",
                    cfg.voltage_mv as f64 / 1000.0,
                    s.safety.max_voltage_mv as f64 / 1000.0
                ));
            }
            if s.safety.ceiling_lock_enabled && cfg.end_ma > s.safety.max_current_ma {
                return Err(format!(
                    "缓升目标电流 {:.2}A 超过安全上限 {:.2}A，已拦截！",
                    cfg.end_ma as f64 / 1000.0,
                    s.safety.max_current_ma as f64 / 1000.0
                ));
            }
        }
        let tx = self
            .tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "尚未连接电源设备".to_string())?;
        let (reply_tx, reply_rx) = mpsc::channel();
        tx.send(WorkerRequest::StartRamp {
            cfg,
            reply: reply_tx,
        })
        .map_err(|_| "设备通信线程已停止".to_string())?;
        reply_rx
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "启动缓升探测超时".to_string())?
    }

    pub fn stop_injection(&self, turn_off: bool) {
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(WorkerRequest::StopInjection { turn_off });
        }
    }

    pub fn update_mock(&self, update: MockScenarioUpdate) -> Result<(), String> {
        let tx = self
            .tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "当前未连接模拟电源".to_string())?;
        tx.send(WorkerRequest::UpdateMock(update))
            .map_err(|_| "模拟电源线程未运行".to_string())
    }

    pub fn save_presets(&self, presets: Vec<LocalPreset>) -> Result<Vec<LocalPreset>, String> {
        {
            let mut s = self.shared.lock().unwrap();
            s.config.presets = presets.clone();
            save_config(&self.app, &s.config)?;
        }
        let _ = self.app.emit("presets-state", &presets);
        Ok(presets)
    }

    pub fn diagnostics(&self) -> CommDiagnostics {
        self.shared.lock().unwrap().diagnostics.clone()
    }

    pub fn alerts(&self, limit: usize, kind_filter: Option<&str>) -> Vec<AlertEvent> {
        let s = self.shared.lock().unwrap();
        let cap = limit.clamp(1, MAX_ALERT_HISTORY);
        s.alert_history
            .iter()
            .rev()
            .filter(|a| match kind_filter {
                Some(k) if !k.is_empty() => a.kind.as_str() == k,
                _ => true,
            })
            .take(cap)
            .cloned()
            .collect()
    }

    pub fn alerts_since(&self, since_ms: u64) -> Vec<AlertEvent> {
        let s = self.shared.lock().unwrap();
        s.alert_history
            .iter()
            .filter(|a| a.timestamp_ms >= since_ms)
            .cloned()
            .collect()
    }

    pub fn hex_logs(&self, limit: usize, include_telemetry_polls: bool) -> Vec<HexLogEntry> {
        let s = self.shared.lock().unwrap();
        let buf = if include_telemetry_polls {
            &s.hex_all_logs
        } else {
            &s.hex_control_logs
        };
        let cap = limit.clamp(1, MAX_HEX_ALL_LOGS);
        buf.iter().rev().take(cap).cloned().collect()
    }

    pub fn telemetry_history(
        &self,
        window_sec: Option<f64>,
        limit: usize,
    ) -> (Vec<TelemetryPacket>, usize) {
        let s = self.shared.lock().unwrap();
        let total = s.telemetry_history.len();
        if total == 0 {
            return (Vec::new(), 0);
        }
        let filtered = filter_telemetry_window(&s.telemetry_history, window_sec);
        let cap = limit.clamp(1, 500);
        if filtered.len() <= cap {
            return (filtered, total);
        }
        // 均匀降采样，始终保留首尾点以准确反映起始与最新状态
        let mut out = Vec::with_capacity(cap);
        let last_idx = filtered.len() - 1;
        for i in 0..cap {
            let idx = (i * last_idx) / (cap - 1);
            out.push(filtered[idx].clone());
        }
        (out, total)
    }

    pub fn analyze_telemetry(&self, window_sec: Option<f64>) -> TelemetryAnalysis {
        let (samples, total_buffered, safety) = {
            let s = self.shared.lock().unwrap();
            let filtered = filter_telemetry_window(&s.telemetry_history, window_sec);
            (filtered, s.telemetry_history.len(), s.safety.clone())
        };
        analyze_telemetry_slice(&samples, total_buffered, window_sec.unwrap_or(0.0), &safety)
    }

    pub fn analyze_telemetry_since(&self, since_ms: u64) -> TelemetryAnalysis {
        let (samples, total_buffered, safety) = {
            let s = self.shared.lock().unwrap();
            let filtered: Vec<TelemetryPacket> = s
                .telemetry_history
                .iter()
                .filter(|p| p.timestamp_ms >= since_ms)
                .cloned()
                .collect();
            (filtered, s.telemetry_history.len(), s.safety.clone())
        };
        let duration = if samples.len() >= 2 {
            (samples.last().unwrap().timestamp_ms.saturating_sub(samples[0].timestamp_ms)) as f64
                / 1000.0
        } else {
            0.0
        };
        analyze_telemetry_slice(&samples, total_buffered, duration, &safety)
    }

    pub fn diagnose_short_circuit(&self) -> ShortDiagnosis {
        let s = self.shared.lock().unwrap();
        build_short_diagnosis(
            &s.connection,
            s.latest_telemetry.as_ref(),
            &s.safety,
            &s.diagnostics,
        )
    }

    pub fn export_telemetry_csv(
        &self,
        window_sec: Option<f64>,
        prefix: &str,
    ) -> Result<(String, usize), String> {
        let samples = {
            let s = self.shared.lock().unwrap();
            filter_telemetry_window(&s.telemetry_history, window_sec)
        };
        if samples.is_empty() {
            return Err("暂无可导出的遥测历史数据（请先连接设备并采样）".to_string());
        }
        let start_ms = samples[0].timestamp_ms;
        let mut lines = Vec::with_capacity(samples.len() + 1);
        lines.push(
            "Time(ISO),Elapsed(s),Vout(V),Iout(A),Pout(W),R_eq(Ohm),Vin(V),Temp(C),Mode,Output"
                .to_string(),
        );
        for p in &samples {
            let iso = DateTime::<Utc>::from_timestamp_millis(p.timestamp_ms as i64)
                .map(|dt| dt.to_rfc3339())
                .unwrap_or_else(|| p.timestamp_ms.to_string());
            let elapsed = p.timestamp_ms.saturating_sub(start_ms) as f64 / 1000.0;
            let r = p
                .resistance_ohm
                .map(|v| format!("{v:.3}"))
                .unwrap_or_default();
            let mode = match p.mode {
                RegulationMode::Cv => "CV",
                RegulationMode::Cc => "CC",
            };
            lines.push(format!(
                "{},{:.3},{:.3},{:.3},{:.2},{},{:.2},{:.1},{},{}",
                iso,
                elapsed,
                p.voltage_mv as f64 / 1000.0,
                p.current_ma as f64 / 1000.0,
                p.power_10mw as f64 / 100.0,
                r,
                p.input_voltage_10mv as f64 / 100.0,
                p.temp_01c as f64 / 10.0,
                mode,
                if p.output_on { "ON" } else { "OFF" }
            ));
        }
        let csv = lines.join("\r\n");
        let path = save_csv_export(&self.app, &csv, prefix)?;
        Ok((path, samples.len()))
    }

    pub fn write_hw_preset_group(&self, group: HwPresetGroup) -> Result<ShadowSettings, String> {
        let g = group.group;
        self.send_command(AxCommand::SetListVoltage {
            group: g,
            value_10mv: group.voltage_mv / 10,
        })?;
        self.send_command(AxCommand::SetListCurrent {
            group: g,
            value_10ma: group.current_ma / 10,
        })?;
        self.send_command(AxCommand::SetListOvp {
            group: g,
            value_10mv: group.ovp_mv / 10,
        })?;
        self.send_command(AxCommand::SetListOcp {
            group: g,
            value_10ma: group.ocp_ma / 10,
        })?;
        self.send_command(AxCommand::SetListCutoffCurrent {
            group: g,
            value_10ma: group.cutoff_current_ma / 10,
        })?;
        self.send_command(AxCommand::SetListCutoffTime {
            group: g,
            value: group.cutoff_time_value,
            unit: group.cutoff_time_unit,
        })?;

        let shadow = {
            let mut s = self.shared.lock().unwrap();
            if let Some(slot) = s.config.shadow.hw_groups.iter_mut().find(|x| x.group == g) {
                *slot = group;
            }
            let _ = save_config(&self.app, &s.config);
            s.config.shadow.clone()
        };
        let _ = self.app.emit("shadow-state", &shadow);
        Ok(shadow)
    }

    pub fn apply_quick_preset(&self, preset: LocalPreset) -> Result<(), String> {
        // 安全顺序：先拉高/同步 OVP、OCP，再下发 ISET，最后设置 VSET，防止切换瞬间误触发或过冲
        self.send_command(AxCommand::SetOvp(preset.ovp_mv / 10))?;
        self.send_command(AxCommand::SetOcp(preset.ocp_ma / 10))?;
        self.send_command(AxCommand::SetCurrent(preset.current_ma / 10))?;
        self.send_command(AxCommand::SetVoltage(preset.voltage_mv / 10))?;
        Ok(())
    }

    /// 保存硬件护栏与定时参数（OVP/OCP/OPP/OTP/DELAY/REV）到本地影子配置；
    /// 若 push_to_device 为 true 且设备已连接，则立即按安全顺序下发至电源本机。
    pub fn save_and_sync_hw_guard(
        &self,
        patch: HwGuardPatch,
    ) -> Result<ShadowOverrideResult, String> {
        // 先校验所有传入值的协议合法范围
        if let Some(ovp) = patch.ovp_mv {
            if ovp > 30500 {
                return Err(format!("OVP 超出协议范围 (0~30.50V): {:.2}V", ovp as f64 / 1000.0));
            }
        }
        if let Some(ocp) = patch.ocp_ma {
            if ocp > 10500 {
                return Err(format!("OCP 超出协议范围 (0~10.50A): {:.2}A", ocp as f64 / 1000.0));
            }
        }
        if let Some(opp) = patch.opp_watts {
            opp_watts_to_raw(opp).map_err(|e| e.to_string())?;
        }
        if let Some(otp) = patch.otp_c {
            otp_c_to_raw(otp).map_err(|e| e.to_string())?;
        }
        if let Some(delay) = patch.delay_s {
            if delay > 9999 {
                return Err(format!("DELAY 超出协议范围 (0~9999s): {delay}s"));
            }
        }
        if let Some(rev) = patch.rev_s {
            if rev > 9999 {
                return Err(format!("REV 超出协议范围 (0~9999s): {rev}s"));
            }
        }

        let mut saved = Vec::new();
        let (connected, shadow_after) = {
            let mut s = self.shared.lock().unwrap();
            let sh = &mut s.config.shadow;
            if let Some(ovp) = patch.ovp_mv {
                let norm = (ovp / 10) * 10;
                sh.ovp_mv = Some(norm);
                saved.push(format!("OVP={:.2}V", norm as f64 / 1000.0));
            }
            if let Some(ocp) = patch.ocp_ma {
                let norm = (ocp / 10) * 10;
                sh.ocp_ma = Some(norm);
                saved.push(format!("OCP={:.2}A", norm as f64 / 1000.0));
            }
            if let Some(opp) = patch.opp_watts {
                let raw = opp_watts_to_raw(opp).unwrap();
                let norm = raw * 10 + 10;
                sh.opp_watts = Some(norm);
                saved.push(format!("OPP={norm}W"));
            }
            if let Some(otp) = patch.otp_c {
                let raw = otp_c_to_raw(otp).unwrap();
                let norm = raw * 10;
                sh.otp_c = Some(norm);
                saved.push(format!("OTP={norm}℃"));
            }
            if let Some(delay) = patch.delay_s {
                sh.delay_s = Some(delay);
                saved.push(format!("DELAY={delay}s"));
            }
            if let Some(rev) = patch.rev_s {
                sh.rev_s = Some(rev);
                saved.push(format!("REV={rev}s"));
            }
            if saved.is_empty() {
                return Err("未提供任何需要保存的硬件护栏参数".to_string());
            }
            save_config(&self.app, &s.config)?;
            (s.connection.connected, s.config.shadow.clone())
        };
        let _ = self.app.emit("shadow-state", &shadow_after);

        let mut applied = Vec::new();
        let mut failed = Vec::new();
        if patch.push_to_device && connected {
            if let Some(ovp) = patch.ovp_mv {
                let norm = (ovp / 10) * 10;
                let label = format!("OVP={:.2}V", norm as f64 / 1000.0);
                match self.send_command(AxCommand::SetOvp(norm / 10)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(ocp) = patch.ocp_ma {
                let norm = (ocp / 10) * 10;
                let label = format!("OCP={:.2}A", norm as f64 / 1000.0);
                match self.send_command(AxCommand::SetOcp(norm / 10)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(opp) = patch.opp_watts {
                let norm = opp_watts_to_raw(opp).unwrap() * 10 + 10;
                let label = format!("OPP={norm}W");
                match self.set_opp_watts(norm) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(otp) = patch.otp_c {
                let norm = otp_c_to_raw(otp).unwrap() * 10;
                let label = format!("OTP={norm}℃");
                match self.set_otp_c(norm) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(delay) = patch.delay_s {
                let label = format!("DELAY={delay}s");
                match self.send_command(AxCommand::SetDelay(delay)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(rev) = patch.rev_s {
                let label = format!("REV={rev}s");
                match self.send_command(AxCommand::SetRev(rev)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
        }

        Ok(ShadowOverrideResult {
            saved,
            applied,
            failed,
        })
    }

    /// 将当前上位机保存的影子配置（硬件护栏 + 电压/电流设定）按安全顺序覆盖下发至电源（绝不自动开启输出）
    pub fn override_device_with_shadow(
        &self,
        options: ShadowOverrideOptions,
    ) -> Result<ShadowOverrideResult, String> {
        let (connected, sh) = {
            let s = self.shared.lock().unwrap();
            (s.connection.connected, s.config.shadow.clone())
        };
        if !connected {
            return Err("尚未连接电源设备".to_string());
        }

        let mut applied = Vec::new();
        let mut failed = Vec::new();

        // 1. 硬件护栏与定时：OVP → OCP → OPP → OTP → DELAY → REV
        if options.include_hw_guard {
            if let Some(ovp) = sh.ovp_mv {
                let label = format!("OVP={:.2}V", ovp as f64 / 1000.0);
                match self.send_command(AxCommand::SetOvp(ovp / 10)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(ocp) = sh.ocp_ma {
                let label = format!("OCP={:.2}A", ocp as f64 / 1000.0);
                match self.send_command(AxCommand::SetOcp(ocp / 10)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(opp) = sh.opp_watts {
                let label = format!("OPP={opp}W");
                match self.set_opp_watts(opp) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(otp) = sh.otp_c {
                let label = format!("OTP={otp}℃");
                match self.set_otp_c(otp) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(delay) = sh.delay_s {
                let label = format!("DELAY={delay}s");
                match self.send_command(AxCommand::SetDelay(delay)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(rev) = sh.rev_s {
                let label = format!("REV={rev}s");
                match self.send_command(AxCommand::SetRev(rev)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
        }

        // 2. 输出设定：ISET → VSET
        if options.include_setpoints {
            if let Some(iset) = sh.iset_ma {
                let label = format!("ISET={:.2}A", iset as f64 / 1000.0);
                match self.send_command(AxCommand::SetCurrent(iset / 10)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(vset) = sh.vset_mv {
                let label = format!("VSET={:.2}V", vset as f64 / 1000.0);
                match self.send_command(AxCommand::SetVoltage(vset / 10)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
        }

        if applied.is_empty() && failed.is_empty() {
            return Err("当前所选范围内尚无已保存的参数配置可覆盖下发".to_string());
        }

        Ok(ShadowOverrideResult {
            saved: Vec::new(),
            applied,
            failed,
        })
    }

    pub fn set_opp_watts(&self, watts: u16) -> Result<(), String> {
        let raw = opp_watts_to_raw(watts).map_err(|e| e.to_string())?;
        self.send_command(AxCommand::SetOppRaw(raw))
    }

    pub fn set_otp_c(&self, temp_c: u16) -> Result<(), String> {
        let raw = otp_c_to_raw(temp_c).map_err(|e| e.to_string())?;
        self.send_command(AxCommand::SetOtpRaw(raw))
    }
}

fn validate_safety_for_command(safety: &SafetyGuardConfig, cmd: &AxCommand) -> Result<(), String> {
    if !safety.ceiling_lock_enabled {
        return Ok(());
    }
    match *cmd {
        AxCommand::SetVoltage(v_10mv) => {
            let mv = v_10mv.saturating_mul(10);
            if mv > safety.max_voltage_mv {
                return Err(format!(
                    "安全电压锁已生效：目标 {:.2}V 超过上限 {:.2}V，Rust 后端已拒绝下发！",
                    mv as f64 / 1000.0,
                    safety.max_voltage_mv as f64 / 1000.0
                ));
            }
        }
        AxCommand::SetCurrent(i_10ma) => {
            let ma = i_10ma.saturating_mul(10);
            if ma > safety.max_current_ma {
                return Err(format!(
                    "安全电流锁已生效：目标 {:.2}A 超过上限 {:.2}A，Rust 后端已拒绝下发！",
                    ma as f64 / 1000.0,
                    safety.max_current_ma as f64 / 1000.0
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

fn validate_safety_for_raw_hex(safety: &SafetyGuardConfig, bytes: &[u8]) -> Result<(), String> {
    if !safety.ceiling_lock_enabled {
        return Ok(());
    }
    if bytes.len() == TX_FRAME_LEN && bytes[0] == FRAME_HEAD && bytes[5] == FRAME_TAIL {
        let val = u16::from_le_bytes([bytes[2], bytes[3]]);
        match bytes[1] {
            0x00 => validate_safety_for_command(safety, &AxCommand::SetVoltage(val))?,
            0x01 => validate_safety_for_command(safety, &AxCommand::SetCurrent(val))?,
            _ => {}
        }
    }
    Ok(())
}

fn filter_telemetry_window(
    history: &VecDeque<TelemetryPacket>,
    window_sec: Option<f64>,
) -> Vec<TelemetryPacket> {
    if history.is_empty() {
        return Vec::new();
    }
    let Some(win) = window_sec else {
        return history.iter().cloned().collect();
    };
    if win <= 0.0 {
        return history.iter().cloned().collect();
    }
    let latest_ms = history.back().map(|p| p.timestamp_ms).unwrap_or(0);
    let cutoff_ms = latest_ms.saturating_sub((win * 1000.0).round() as u64);
    history
        .iter()
        .filter(|p| p.timestamp_ms >= cutoff_ms)
        .cloned()
        .collect()
}

fn compute_metric_stats(values: &[f64]) -> Option<MetricStats> {
    if values.is_empty() {
        return None;
    }
    let mut min = f64::INFINITY;
    let mut max = f64::NEG_INFINITY;
    let mut sum = 0.0;
    for &v in values {
        if v < min {
            min = v;
        }
        if v > max {
            max = v;
        }
        sum += v;
    }
    Some(MetricStats {
        min: (min * 1000.0).round() / 1000.0,
        max: (max * 1000.0).round() / 1000.0,
        avg: ((sum / values.len() as f64) * 1000.0).round() / 1000.0,
        latest: (*values.last().unwrap() * 1000.0).round() / 1000.0,
    })
}

fn analyze_telemetry_slice(
    samples: &[TelemetryPacket],
    total_buffered: usize,
    window_sec: f64,
    safety: &SafetyGuardConfig,
) -> TelemetryAnalysis {
    if samples.is_empty() {
        return TelemetryAnalysis {
            window_sec,
            sample_count: 0,
            total_buffered,
            start_timestamp_ms: None,
            end_timestamp_ms: None,
            duration_sec: 0.0,
            voltage_v: None,
            current_a: None,
            power_w: None,
            resistance_ohm: None,
            temp_c: None,
            vin_v: None,
            cc_ratio_pct: 0.0,
            output_on_ratio_pct: 0.0,
            mah_delta: 0.0,
            mwh_delta: 0.0,
            anomalies: Vec::new(),
        };
    }

    let mut vs = Vec::with_capacity(samples.len());
    let mut is = Vec::with_capacity(samples.len());
    let mut ps = Vec::with_capacity(samples.len());
    let mut rs = Vec::new();
    let mut ts = Vec::with_capacity(samples.len());
    let mut vins = Vec::with_capacity(samples.len());

    let mut cc_cnt = 0usize;
    let mut on_cnt = 0usize;
    let mut cc_transitions = 0usize;
    let mut prev_cc: Option<bool> = None;

    for p in samples {
        vs.push(p.voltage_mv as f64 / 1000.0);
        is.push(p.current_ma as f64 / 1000.0);
        ps.push(p.power_10mw as f64 / 100.0);
        if let Some(r) = p.resistance_ohm {
            rs.push(r);
        }
        ts.push(p.temp_01c as f64 / 10.0);
        vins.push(p.input_voltage_10mv as f64 / 100.0);

        if p.output_on {
            on_cnt += 1;
            let is_cc = p.mode == RegulationMode::Cc && p.current_ma >= 10;
            if is_cc {
                cc_cnt += 1;
            }
            if let Some(prev) = prev_cc {
                if prev != is_cc {
                    cc_transitions += 1;
                }
            }
            prev_cc = Some(is_cc);
        } else {
            prev_cc = None;
        }
    }

    let first = &samples[0];
    let last = samples.last().unwrap();
    let duration_sec = last.timestamp_ms.saturating_sub(first.timestamp_ms) as f64 / 1000.0;
    let mah_delta = (last.mah_acc - first.mah_acc).max(0.0);
    let mwh_delta = (last.mwh_acc - first.mwh_acc).max(0.0);
    let cc_ratio_pct = if on_cnt > 0 {
        (cc_cnt as f64 / on_cnt as f64) * 100.0
    } else {
        0.0
    };
    let output_on_ratio_pct = (on_cnt as f64 / samples.len() as f64) * 100.0;

    let v_stats = compute_metric_stats(&vs);
    let i_stats = compute_metric_stats(&is);
    let p_stats = compute_metric_stats(&ps);
    let r_stats = compute_metric_stats(&rs);
    let t_stats = compute_metric_stats(&ts);
    let vin_stats = compute_metric_stats(&vins);

    let mut anomalies = Vec::new();
    if let Some(ref r) = r_stats {
        if r.min < 1.0 {
            anomalies.push(format!("检测到死短路级别低阻 (最低 R_eq = {:.3} Ω)", r.min));
        } else if r.min < 15.0 {
            anomalies.push(format!("检测到低阻漏电区间 (最低 R_eq = {:.2} Ω)", r.min));
        }
        if r.max > r.min * 3.0 && r.max - r.min > 5.0 {
            anomalies.push(format!(
                "阻抗显著波动 ({:.2} Ω ~ {:.2} Ω)，可能存在间歇性短路或故障电容被烧开",
                r.min, r.max
            ));
        }
    }
    if cc_transitions >= 3 {
        anomalies.push(format!(
            "CV/CC 模式频繁切换 ({cc_transitions} 次)，疑似脉冲注入或间歇性短路"
        ));
    }
    if let Some(ref t) = t_stats {
        if t.max >= safety.temp_warn_c {
            anomalies.push(format!(
                "机身温度达到 {:.1}℃，超过预警阈值 {:.1}℃",
                t.max, safety.temp_warn_c
            ));
        }
    }
    if let Some(ref vin) = vin_stats {
        if vin.min > 0.5 && vin.min < safety.vin_low_warn_v {
            anomalies.push(format!(
                "输入电源压降至 {:.2}V，低于预警阈值 {:.1}V",
                vin.min, safety.vin_low_warn_v
            ));
        }
    }

    TelemetryAnalysis {
        window_sec,
        sample_count: samples.len(),
        total_buffered,
        start_timestamp_ms: Some(first.timestamp_ms),
        end_timestamp_ms: Some(last.timestamp_ms),
        duration_sec: (duration_sec * 1000.0).round() / 1000.0,
        voltage_v: v_stats,
        current_a: i_stats,
        power_w: p_stats,
        resistance_ohm: r_stats,
        temp_c: t_stats,
        vin_v: vin_stats,
        cc_ratio_pct: (cc_ratio_pct * 10.0).round() / 10.0,
        output_on_ratio_pct: (output_on_ratio_pct * 10.0).round() / 10.0,
        mah_delta: (mah_delta * 1000.0).round() / 1000.0,
        mwh_delta: (mwh_delta * 1000.0).round() / 1000.0,
        anomalies,
    }
}

fn build_short_diagnosis(
    conn: &ConnectionStatus,
    latest: Option<&TelemetryPacket>,
    safety: &SafetyGuardConfig,
    diag: &CommDiagnostics,
) -> ShortDiagnosis {
    let max_v = safety.max_voltage_mv as f64 / 1000.0;
    let max_i = safety.max_current_ma as f64 / 1000.0;

    if !conn.connected {
        return ShortDiagnosis {
            level: "disconnected".to_string(),
            label: "未连接设备".to_string(),
            hint: "请先通过串口连接 AX PP300S 电源或启用模拟电源。".to_string(),
            output_on: false,
            mode: None,
            voltage_v: None,
            current_a: None,
            power_w: None,
            resistance_ohm: None,
            min_resistance_ohm: diag.min_resistance_ohm,
            ceiling_lock_enabled: safety.ceiling_lock_enabled,
            max_voltage_v: max_v,
            max_current_a: max_i,
            recommended_actions: vec![
                "调用 list_serial_ports 查找 CH340 串口，再用 probe_port_baud 或 connect_serial 连接。".to_string(),
                "如需离线演练或复现问题，可调用 connect_mock 启动物理仿真电源。".to_string(),
            ],
        };
    }

    let Some(pkt) = latest else {
        return ShortDiagnosis {
            level: "idle".to_string(),
            label: "等待首帧遥测".to_string(),
            hint: "已连接但尚未收到 0xFF 遥测回传，请检查波特率或数据线。".to_string(),
            output_on: false,
            mode: None,
            voltage_v: None,
            current_a: None,
            power_w: None,
            resistance_ohm: None,
            min_resistance_ohm: diag.min_resistance_ohm,
            ceiling_lock_enabled: safety.ceiling_lock_enabled,
            max_voltage_v: max_v,
            max_current_a: max_i,
            recommended_actions: vec![
                "调用 get_comm_diagnostics 与 get_hex_logs 排查串口响应。".to_string(),
            ],
        };
    };

    let v = pkt.voltage_mv as f64 / 1000.0;
    let i = pkt.current_ma as f64 / 1000.0;
    let p = pkt.power_10mw as f64 / 100.0;
    let mut actions = Vec::new();
    if !safety.ceiling_lock_enabled {
        actions.push("建议先调用 lock_power_rail 锁定待测电源轨电压天花板，防止误设高压击穿芯片。".to_string());
    }

    let (level, label, hint) = if !pkt.output_on {
        actions.push("确认电压/限流设定与安全天花板后，再调用 set_output(on=true) 试探上电。".to_string());
        (
            "idle".to_string(),
            "输出关闭".to_string(),
            "就绪，开启输出后自动实时测算等效阻抗。".to_string(),
        )
    } else if let Some(r) = pkt.resistance_ohm {
        if r < 1.0 {
            actions.push("推荐使用 start_pulse_injection (如 1.0V, 1~2A, ON 1000ms / OFF 2000ms) 配合热成像仪或松香定位短路元件，避免铺铜热扩散。".to_string());
            (
                "dead_short".to_string(),
                format!("死短路 ({r:.2} Ω)"),
                "典型 MLCC 击穿 / MOSFET 穿透 / 焊锡连锡，适合脉冲烧机定位热源。".to_string(),
            )
        } else if r < 15.0 {
            actions.push("推荐使用 start_current_ramp 从小电流缓升并在目标热功率（如 1.0~1.5W）处停靠观察温升。".to_string());
            (
                "partial_short".to_string(),
                format!("低阻短路 / 严重漏电 ({r:.2} Ω)"),
                "疑似芯片引脚击穿、LDO/DC-DC 内部损坏或局部低阻。".to_string(),
            )
        } else {
            if pkt.mode == RegulationMode::Cc {
                actions.push("当前阻抗正常但处于 CC 限流，可按需逐步提高 ISET。".to_string());
            } else {
                actions.push("供电处于稳压 (CV) 正常状态。".to_string());
            }
            (
                "normal".to_string(),
                format!("阻值正常 ({r:.1} Ω)"),
                if pkt.mode == RegulationMode::Cc {
                    "处于限流状态，但阻值偏高，可适当提高限流值。".to_string()
                } else {
                    "稳压供电正常。".to_string()
                },
            )
        }
    } else {
        actions.push("检查表笔/鳄鱼夹接触是否良好，或确认被测板开关是否已闭合。".to_string());
        (
            "open".to_string(),
            "开路 / 空载 (<5mA)".to_string(),
            "当前无明显电流回路，板卡未上电或无短路。".to_string(),
        )
    };

    ShortDiagnosis {
        level,
        label,
        hint,
        output_on: pkt.output_on,
        mode: Some(pkt.mode),
        voltage_v: Some(v),
        current_a: Some(i),
        power_w: Some(p),
        resistance_ohm: pkt.resistance_ohm,
        min_resistance_ohm: diag.min_resistance_ohm,
        ceiling_lock_enabled: safety.ceiling_lock_enabled,
        max_voltage_v: max_v,
        max_current_a: max_i,
        recommended_actions: actions,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn emit_hex(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    direction: &str,
    bytes: &[u8],
    summary: String,
    ok: bool,
) {
    let entry = HexLogEntry {
        timestamp_ms: now_ms(),
        direction: direction.to_string(),
        hex: format_hex(bytes),
        summary,
        ok,
    };
    {
        let mut s = shared.lock().unwrap();
        let is_telemetry_rx = entry.direction == "RX" && entry.summary.starts_with("V=");
        if !is_telemetry_rx {
            if s.hex_control_logs.len() >= MAX_HEX_CONTROL_LOGS {
                s.hex_control_logs.pop_front();
            }
            s.hex_control_logs.push_back(entry.clone());
        }
        if s.hex_all_logs.len() >= MAX_HEX_ALL_LOGS {
            s.hex_all_logs.pop_front();
        }
        s.hex_all_logs.push_back(entry.clone());
    }
    let _ = app.emit("hex-log", &entry);
}

fn emit_alert(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    kind: AlertKind,
    title: &str,
    message: String,
) {
    let ev = AlertEvent {
        timestamp_ms: now_ms(),
        kind,
        title: title.to_string(),
        message,
    };
    {
        let mut s = shared.lock().unwrap();
        if s.alert_history.len() >= MAX_ALERT_HISTORY {
            s.alert_history.pop_front();
        }
        s.alert_history.push_back(ev.clone());
    }
    let _ = app.emit("alert-event", &ev);
}

fn send_write_with_ack(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    transport: &mut dyn PowerTransport,
    cmd: &AxCommand,
) -> Result<(), String> {
    let frame = cmd.encode().map_err(|e| e.to_string())?;
    let desc = describe_tx_frame(&frame);
    let mut tmp = [0u8; 32];
    {
        let mut s = shared.lock().unwrap();
        s.diagnostics.commands_sent = s.diagnostics.commands_sent.saturating_add(1);
    }

    for attempt in 0..2 {
        let _ = transport.clear_buffers();
        if let Err(e) = transport.write_all(&frame) {
            let mut s = shared.lock().unwrap();
            s.diagnostics.io_errors = s.diagnostics.io_errors.saturating_add(1);
            s.diagnostics.last_error = Some(e.clone());
            return Err(e);
        }
        emit_hex(app, shared, "TX", &frame, desc.clone(), true);

        let deadline = Instant::now() + Duration::from_millis(220);
        let mut acked = false;
        let mut rx_seen = Vec::new();
        while Instant::now() < deadline {
            match transport.read_available(&mut tmp) {
                Ok(n) if n > 0 => {
                    rx_seen.extend_from_slice(&tmp[..n]);
                    if tmp[..n].contains(&ACK_BYTE) {
                        acked = true;
                        break;
                    }
                }
                Ok(_) => thread::sleep(Duration::from_millis(8)),
                Err(e) => {
                    let mut s = shared.lock().unwrap();
                    s.diagnostics.io_errors = s.diagnostics.io_errors.saturating_add(1);
                    s.diagnostics.last_error = Some(e.clone());
                    return Err(e);
                }
            }
        }
        if acked {
            {
                let mut s = shared.lock().unwrap();
                s.diagnostics.ack_success = s.diagnostics.ack_success.saturating_add(1);
            }
            emit_hex(
                app,
                shared,
                "RX",
                &[ACK_BYTE],
                format!("ACK 成功 ({desc})"),
                true,
            );
            return Ok(());
        } else if attempt == 0 {
            {
                let mut s = shared.lock().unwrap();
                s.diagnostics.ack_retries = s.diagnostics.ack_retries.saturating_add(1);
            }
            emit_hex(
                app,
                shared,
                "RX",
                &rx_seen,
                format!("未收到 0x01 ACK，准备重试 ({desc})"),
                false,
            );
        }
    }

    let hint = match cmd.scope() {
        crate::protocol::ScreenScope::DigitalOrCurve => {
            "请确认电源屏幕当前处于「数字或曲线界面」"
        }
        crate::protocol::ScreenScope::ChineseUi => "请确认电源屏幕当前处于「中文界面」",
        crate::protocol::ScreenScope::All => "请检查串口连接或波特率",
    };
    let err_msg = format!("下发 {desc} 未收到 0x01 确认。{hint}");
    {
        let mut s = shared.lock().unwrap();
        s.diagnostics.ack_failures = s.diagnostics.ack_failures.saturating_add(1);
        s.diagnostics.last_error = Some(err_msg.clone());
    }
    emit_alert(
        app,
        shared,
        AlertKind::AckTimeout,
        "指令未收到确认 (0x01)",
        format!("{desc} 下发超时。{hint}"),
    );
    Err(err_msg)
}

fn poll_once(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    transport: &mut dyn PowerTransport,
    rx_ring: &mut Vec<u8>,
) -> Result<Option<RawTelemetry>, String> {
    let query = AxCommand::Query.encode().map_err(|e| e.to_string())?;
    {
        let mut s = shared.lock().unwrap();
        s.diagnostics.polls_sent = s.diagnostics.polls_sent.saturating_add(1);
    }
    transport.write_all(&query)?;

    let mut tmp = [0u8; 64];
    let deadline = Instant::now() + Duration::from_millis(120);
    while Instant::now() < deadline {
        let n = transport.read_available(&mut tmp)?;
        if n > 0 {
            rx_ring.extend_from_slice(&tmp[..n]);
            if let Some((telemetry, raw)) = extract_telemetry_frame(rx_ring) {
                emit_hex(
                    app,
                    shared,
                    "RX",
                    &raw,
                    describe_rx_telemetry(&telemetry),
                    true,
                );
                return Ok(Some(telemetry));
            }
        } else {
            thread::sleep(Duration::from_millis(5));
        }
    }
    {
        let mut s = shared.lock().unwrap();
        s.diagnostics.poll_timeouts = s.diagnostics.poll_timeouts.saturating_add(1);
    }
    Ok(None)
}

fn update_shadow_after_cmd(app: &AppHandle, shared: &Arc<Mutex<SharedState>>, cmd: &AxCommand) {
    let updated = {
        let mut s = shared.lock().unwrap();
        let sh = &mut s.config.shadow;
        let mut changed = true;
        match *cmd {
            AxCommand::SetVoltage(v) => sh.vset_mv = Some(v.saturating_mul(10)),
            AxCommand::SetCurrent(v) => sh.iset_ma = Some(v.saturating_mul(10)),
            AxCommand::SetOvp(v) => sh.ovp_mv = Some(v.saturating_mul(10)),
            AxCommand::SetOcp(v) => sh.ocp_ma = Some(v.saturating_mul(10)),
            AxCommand::SetDelay(v) => sh.delay_s = Some(v),
            AxCommand::SetRev(v) => sh.rev_s = Some(v),
            AxCommand::SetOppRaw(v) => sh.opp_watts = Some(v * 10 + 10),
            AxCommand::SetOtpRaw(v) => sh.otp_c = Some(v * 10),
            AxCommand::SelectPresetList(g) => sh.active_hw_group = g,
            _ => changed = false,
        }
        if changed {
            let cloned = sh.clone();
            let _ = save_config(app, &s.config);
            Some(cloned)
        } else {
            None
        }
    };
    if let Some(sh) = updated {
        let _ = app.emit("shadow-state", &sh);
    }
}

fn publish_injection(app: &AppHandle, shared: &Arc<Mutex<SharedState>>, st: InjectionStatus) {
    {
        let mut s = shared.lock().unwrap();
        s.injection = st.clone();
    }
    let _ = app.emit("injection-state", &st);
}

fn worker_loop(
    app: AppHandle,
    shared: Arc<Mutex<SharedState>>,
    mut transport: Box<dyn PowerTransport>,
    req_rx: mpsc::Receiver<WorkerRequest>,
    stop_flag: Arc<AtomicBool>,
    mut poll_hz: u8,
    mut safety: SafetyGuardConfig,
) {
    let mut pending_queue: VecDeque<WorkerRequest> = VecDeque::new();
    let mut rx_ring: Vec<u8> = Vec::with_capacity(128);
    let mut last_poll = Instant::now() - Duration::from_secs(1);

    let mut mah_acc: f64 = 0.0;
    let mut mwh_acc: f64 = 0.0;
    let mut last_telemetry_instant: Option<Instant> = None;
    let mut continuous_on_since: Option<Instant> = None;

    // 短路状态追踪
    let mut consecutive_cc_frames: u32 = 0;
    let mut was_in_cc = false;
    let mut temp_warned = false;
    let mut vin_warned = false;
    let mut consecutive_io_errors: u32 = 0;

    let mut injection = ActiveInjection::None;

    while !stop_flag.load(Ordering::SeqCst) {
        // 1. 排空请求通道，急停指令优先插队到队列头部
        while let Ok(req) = req_rx.try_recv() {
            match req {
                WorkerRequest::Shutdown => {
                    return;
                }
                WorkerRequest::EmergencyStop { .. } => {
                    pending_queue.push_front(req);
                }
                other => pending_queue.push_back(other),
            }
        }

        // 2. 处理队列中的所有待执行命令
        while let Some(req) = pending_queue.pop_front() {
            match req {
                WorkerRequest::EmergencyStop { reply } => {
                    injection = ActiveInjection::None;
                    publish_injection(&app, &shared, InjectionStatus::default());
                    let res = send_write_with_ack(
                        &app,
                        &shared,
                        transport.as_mut(),
                        &AxCommand::SetOutput(false),
                    );
                    continuous_on_since = None;
                    consecutive_cc_frames = 0;
                    was_in_cc = false;
                    let _ = reply.send(res);
                }
                WorkerRequest::SendCommand { cmd, reply } => {
                    let res = validate_safety_for_command(&safety, &cmd)
                        .and_then(|_| send_write_with_ack(&app, &shared, transport.as_mut(), &cmd));
                    if res.is_ok() {
                        update_shadow_after_cmd(&app, &shared, &cmd);
                    }
                    let _ = reply.send(res);
                }
                WorkerRequest::SendRaw {
                    bytes,
                    expect_ack,
                    reply,
                } => {
                    let res = validate_safety_for_raw_hex(&safety, &bytes).and_then(|_| {
                        let _ = transport.clear_buffers();
                        transport.write_all(&bytes).and_then(|_| {
                            emit_hex(&app, &shared, "TX", &bytes, describe_tx_frame(&bytes), true);
                            let mut rx = Vec::new();
                            let mut tmp = [0u8; 64];
                            let deadline = Instant::now() + Duration::from_millis(220);
                            while Instant::now() < deadline {
                                match transport.read_available(&mut tmp) {
                                    Ok(n) if n > 0 => {
                                        rx.extend_from_slice(&tmp[..n]);
                                        if expect_ack && rx.contains(&ACK_BYTE) {
                                            break;
                                        }
                                        if !expect_ack && rx.len() >= 15 {
                                            break;
                                        }
                                    }
                                    Ok(_) => thread::sleep(Duration::from_millis(10)),
                                    Err(e) => return Err(e),
                                }
                            }
                            let hex = format_hex(&rx);
                            emit_hex(
                                &app,
                                &shared,
                                "RX",
                                &rx,
                                if rx.is_empty() {
                                    "无回传数据".to_string()
                                } else {
                                    format!("收到 {} 字节", rx.len())
                                },
                                !rx.is_empty(),
                            );
                            Ok(hex)
                        })
                    });
                    let _ = reply.send(res);
                }
                WorkerRequest::UpdateSafety(cfg) => {
                    safety = cfg;
                }
                WorkerRequest::SetPollHz(hz) => {
                    poll_hz = hz.clamp(2, 20);
                }
                WorkerRequest::ResetEnergy => {
                    mah_acc = 0.0;
                    mwh_acc = 0.0;
                }
                WorkerRequest::StartPulse { cfg, reply } => {
                    let res = (|| -> Result<(), String> {
                        let ovp_mv = cfg.voltage_mv.saturating_add(300).min(30500);
                        send_write_with_ack(&app, &shared, transport.as_mut(), &AxCommand::SetOvp(ovp_mv / 10))?;
                        send_write_with_ack(&app, &shared, transport.as_mut(), &AxCommand::SetVoltage(cfg.voltage_mv / 10))?;
                        send_write_with_ack(&app, &shared, transport.as_mut(), &AxCommand::SetCurrent(cfg.current_ma / 10))?;
                        send_write_with_ack(&app, &shared, transport.as_mut(), &AxCommand::SetOutput(true))?;
                        update_shadow_after_cmd(&app, &shared, &AxCommand::SetVoltage(cfg.voltage_mv / 10));
                        update_shadow_after_cmd(&app, &shared, &AxCommand::SetCurrent(cfg.current_ma / 10));
                        Ok(())
                    })();
                    if res.is_ok() {
                        let status = InjectionStatus {
                            mode: InjectionMode::Pulse,
                            running: true,
                            phase_on: true,
                            current_cycle: 1,
                            max_cycles: cfg.max_cycles,
                            current_step_ma: cfg.current_ma,
                            target_ma: cfg.current_ma,
                            detail: format!(
                                "脉冲注入中：ON {}ms / OFF {}ms",
                                cfg.on_ms, cfg.off_ms
                            ),
                        };
                        publish_injection(&app, &shared, status);
                        injection = ActiveInjection::Pulse {
                            cfg,
                            current_cycle: 1,
                            phase_on: true,
                            phase_started: Instant::now(),
                        };
                    }
                    let _ = reply.send(res);
                }
                WorkerRequest::StartRamp { cfg, reply } => {
                    let res = (|| -> Result<(), String> {
                        let ovp_mv = cfg.voltage_mv.saturating_add(300).min(30500);
                        send_write_with_ack(&app, &shared, transport.as_mut(), &AxCommand::SetOvp(ovp_mv / 10))?;
                        send_write_with_ack(&app, &shared, transport.as_mut(), &AxCommand::SetVoltage(cfg.voltage_mv / 10))?;
                        send_write_with_ack(&app, &shared, transport.as_mut(), &AxCommand::SetCurrent(cfg.start_ma / 10))?;
                        send_write_with_ack(&app, &shared, transport.as_mut(), &AxCommand::SetOutput(true))?;
                        update_shadow_after_cmd(&app, &shared, &AxCommand::SetVoltage(cfg.voltage_mv / 10));
                        update_shadow_after_cmd(&app, &shared, &AxCommand::SetCurrent(cfg.start_ma / 10));
                        Ok(())
                    })();
                    if res.is_ok() {
                        let status = InjectionStatus {
                            mode: InjectionMode::Ramp,
                            running: true,
                            phase_on: true,
                            current_cycle: 0,
                            max_cycles: 0,
                            current_step_ma: cfg.start_ma,
                            target_ma: cfg.end_ma,
                            detail: format!(
                                "自动缓升中：{:.2}A → {:.2}A",
                                cfg.start_ma as f64 / 1000.0,
                                cfg.end_ma as f64 / 1000.0
                            ),
                        };
                        publish_injection(&app, &shared, status);
                        injection = ActiveInjection::Ramp {
                            current_ma: cfg.start_ma,
                            cfg,
                            last_step: Instant::now(),
                        };
                    }
                    let _ = reply.send(res);
                }
                WorkerRequest::StopInjection { turn_off } => {
                    injection = ActiveInjection::None;
                    publish_injection(&app, &shared, InjectionStatus::default());
                    if turn_off {
                        let _ = send_write_with_ack(
                            &app,
                            &shared,
                            transport.as_mut(),
                            &AxCommand::SetOutput(false),
                        );
                    }
                }
                WorkerRequest::UpdateMock(update) => {
                    transport.update_mock(update);
                }
                WorkerRequest::Shutdown => return,
            }
        }

        // 3. 推进 Rust 侧精准脉冲烧机 / 自动缓升任务
        match &mut injection {
            ActiveInjection::Pulse {
                cfg,
                current_cycle,
                phase_on,
                phase_started,
            } => {
                let elapsed_ms = phase_started.elapsed().as_millis() as u64;
                if *phase_on && elapsed_ms >= cfg.on_ms {
                    let _ = send_write_with_ack(
                        &app,
                        &shared,
                        transport.as_mut(),
                        &AxCommand::SetOutput(false),
                    );
                    *phase_on = false;
                    *phase_started = Instant::now();
                    if cfg.max_cycles > 0 && *current_cycle >= cfg.max_cycles {
                        let done_cycles = *current_cycle;
                        injection = ActiveInjection::None;
                        publish_injection(&app, &shared, InjectionStatus::default());
                        emit_alert(
                            &app,
                            &shared,
                            AlertKind::Info,
                            "脉冲烧机完成",
                            format!("已完成设定的 {done_cycles} 个脉冲周期，输出已自动关闭。"),
                        );
                    } else {
                        publish_injection(
                            &app,
                            &shared,
                            InjectionStatus {
                                mode: InjectionMode::Pulse,
                                running: true,
                                phase_on: false,
                                current_cycle: *current_cycle,
                                max_cycles: cfg.max_cycles,
                                current_step_ma: cfg.current_ma,
                                target_ma: cfg.current_ma,
                                detail: format!("脉冲休止冷却中 (第 {} 轮)", *current_cycle),
                            },
                        );
                    }
                } else if !*phase_on && elapsed_ms >= cfg.off_ms {
                    *current_cycle += 1;
                    let _ = send_write_with_ack(
                        &app,
                        &shared,
                        transport.as_mut(),
                        &AxCommand::SetOutput(true),
                    );
                    *phase_on = true;
                    *phase_started = Instant::now();
                    publish_injection(
                        &app,
                        &shared,
                        InjectionStatus {
                            mode: InjectionMode::Pulse,
                            running: true,
                            phase_on: true,
                            current_cycle: *current_cycle,
                            max_cycles: cfg.max_cycles,
                            current_step_ma: cfg.current_ma,
                            target_ma: cfg.current_ma,
                            detail: format!("脉冲导通注入中 (第 {} 轮)", *current_cycle),
                        },
                    );
                }
            }
            ActiveInjection::Ramp {
                cfg,
                current_ma,
                last_step,
            } => {
                if last_step.elapsed().as_millis() as u64 >= cfg.interval_ms {
                    let latest_power_mw = shared
                        .lock()
                        .unwrap()
                        .latest_telemetry
                        .as_ref()
                        .map(|t| (t.power_10mw as u32) * 10)
                        .unwrap_or(0);

                    if let Some(target_p) = cfg.stop_at_power_mw {
                        if latest_power_mw >= target_p {
                            let reached = *current_ma;
                            injection = ActiveInjection::None;
                            publish_injection(&app, &shared, InjectionStatus::default());
                            emit_alert(
                                &app,
                                &shared,
                                AlertKind::Info,
                                "缓升达到目标热功率",
                                format!(
                                    "当前已达 {:.2}W（限流 {:.2}A），已保持输出便于热成像观察。",
                                    latest_power_mw as f64 / 1000.0,
                                    reached as f64 / 1000.0
                                ),
                            );
                            continue;
                        }
                    }

                    if *current_ma >= cfg.end_ma {
                        let reached = *current_ma;
                        injection = ActiveInjection::None;
                        publish_injection(&app, &shared, InjectionStatus::default());
                        emit_alert(
                            &app,
                            &shared,
                            AlertKind::Info,
                            "缓升达到目标电流",
                            format!("已到达设定目标电流 {:.2}A 并保持输出。", reached as f64 / 1000.0),
                        );
                    } else {
                        let next_ma = current_ma.saturating_add(cfg.step_ma).min(cfg.end_ma);
                        let cmd = AxCommand::SetCurrent(next_ma / 10);
                        if validate_safety_for_command(&safety, &cmd).is_ok() {
                            if send_write_with_ack(&app, &shared, transport.as_mut(), &cmd).is_ok() {
                                update_shadow_after_cmd(&app, &shared, &cmd);
                                *current_ma = next_ma;
                                *last_step = Instant::now();
                                publish_injection(
                                    &app,
                                    &shared,
                                    InjectionStatus {
                                        mode: InjectionMode::Ramp,
                                        running: true,
                                        phase_on: true,
                                        current_cycle: 0,
                                        max_cycles: 0,
                                        current_step_ma: next_ma,
                                        target_ma: cfg.end_ma,
                                        detail: format!(
                                            "缓升步进：{:.2}A / {:.2}A",
                                            next_ma as f64 / 1000.0,
                                            cfg.end_ma as f64 / 1000.0
                                        ),
                                    },
                                );
                            }
                        } else {
                            injection = ActiveInjection::None;
                            publish_injection(&app, &shared, InjectionStatus::default());
                        }
                    }
                }
            }
            ActiveInjection::None => {}
        }

        // 4. 定时轮询 0xFF 遥测
        let poll_interval = Duration::from_millis((1000u64 / poll_hz.max(1) as u64).max(50));
        if last_poll.elapsed() >= poll_interval {
            last_poll = Instant::now();
            match poll_once(&app, &shared, transport.as_mut(), &mut rx_ring) {
                Ok(Some(raw)) => {
                    consecutive_io_errors = 0;
                    let now = Instant::now();
                    let dt_sec = last_telemetry_instant
                        .map(|prev| now.duration_since(prev).as_secs_f64().clamp(0.0, 2.0))
                        .unwrap_or(0.0);
                    last_telemetry_instant = Some(now);

                    if raw.output_on {
                        mah_acc += (raw.current_ma as f64) * (dt_sec / 3600.0);
                        mwh_acc += (raw.power_10mw as f64 * 10.0) * (dt_sec / 3600.0);
                        if continuous_on_since.is_none() {
                            continuous_on_since = Some(now);
                        }
                    } else {
                        continuous_on_since = None;
                        consecutive_cc_frames = 0;
                        was_in_cc = false;
                    }

                    let continuous_on_sec = continuous_on_since
                        .map(|t| t.elapsed().as_secs_f64())
                        .unwrap_or(0.0);

                    let resistance_ohm = if raw.output_on && raw.current_ma >= 5 {
                        Some((raw.voltage_mv as f64) / (raw.current_ma as f64))
                    } else {
                        None
                    };

                    // CC 进入与短路解除状态机：
                    // 必须存在实际输出电流（>= 10mA）且连续 3 帧（约 300ms）处于 CC 才报限流，
                    // 彻底过滤 0V/0A 空态、ISET=0 以及上电大电容瞬态冲击造成的误报。
                    if raw.output_on {
                        let is_real_cc = raw.mode == RegulationMode::Cc && raw.current_ma >= 10;
                        if is_real_cc {
                            consecutive_cc_frames = consecutive_cc_frames.saturating_add(1);
                            if !was_in_cc && consecutive_cc_frames == 3 {
                                was_in_cc = true;
                                let r_str = resistance_ohm
                                    .map(|r| format!("{r:.2} Ω"))
                                    .unwrap_or_else(|| "--".to_string());
                                emit_alert(
                                    &app,
                                    &shared,
                                    AlertKind::EnteredCc,
                                    "进入恒流限流 (CC)",
                                    format!(
                                        "检测到限流状态：{:.3}V / {:.3}A，等效阻抗 {r_str}",
                                        raw.voltage_mv as f64 / 1000.0,
                                        raw.current_ma as f64 / 1000.0
                                    ),
                                );
                            }
                        } else {
                            consecutive_cc_frames = 0;
                            if was_in_cc && raw.mode == RegulationMode::Cv {
                                // 之前稳定处于 CC，现在退出到 CV 且阻抗显著抬升 -> 判定短路解除！
                                let r_cleared = resistance_ohm
                                    .map(|r| r >= safety.cleared_resistance_ohm)
                                    .unwrap_or(true);
                                if r_cleared {
                                    was_in_cc = false;
                                    let r_str = resistance_ohm
                                        .map(|r| format!("{r:.1} Ω"))
                                        .unwrap_or_else(|| "OPEN".to_string());
                                    emit_alert(
                                        &app,
                                        &shared,
                                        AlertKind::ShortCleared,
                                        "短路已解除 (CC → CV)",
                                        format!(
                                            "输出已恢复恒压 {:.3}V，等效阻抗跃升至 {r_str}{}",
                                            raw.voltage_mv as f64 / 1000.0,
                                            if safety.auto_off_on_short_cleared {
                                                "，已自动关闭输出！"
                                            } else {
                                                ""
                                            }
                                        ),
                                    );
                                    if safety.auto_off_on_short_cleared {
                                        injection = ActiveInjection::None;
                                        publish_injection(
                                            &app,
                                            &shared,
                                            InjectionStatus::default(),
                                        );
                                        let _ = send_write_with_ack(
                                            &app,
                                            &shared,
                                            transport.as_mut(),
                                            &AxCommand::SetOutput(false),
                                        );
                                    }
                                }
                            }
                        }

                        // 单次连续烧机安全超时保护（仅在启用天花板锁且非脉冲休止时生效）
                        if safety.ceiling_lock_enabled
                            && safety.max_continuous_on_sec > 0
                            && matches!(injection, ActiveInjection::None | ActiveInjection::Ramp { .. })
                            && continuous_on_sec >= safety.max_continuous_on_sec as f64
                        {
                            injection = ActiveInjection::None;
                            publish_injection(&app, &shared, InjectionStatus::default());
                            let _ = send_write_with_ack(
                                &app,
                                &shared,
                                transport.as_mut(),
                                &AxCommand::SetOutput(false),
                            );
                            continuous_on_since = None;
                            emit_alert(
                                &app,
                                &shared,
                                AlertKind::SafetyTimeout,
                                "安全护栏：超时自动断电",
                                format!(
                                    "连续输出已达 {} 秒安全上限，已自动关闭输出防止烧毁走线。",
                                    safety.max_continuous_on_sec
                                ),
                            );
                        }
                    }

                    // 温升 & 输入欠压告警
                    let temp_c = raw.temp_01c as f64 / 10.0;
                    if temp_c >= safety.temp_warn_c && !temp_warned {
                        temp_warned = true;
                        emit_alert(
                            &app,
                            &shared,
                            AlertKind::OverTemp,
                            "电源温度偏高",
                            format!("当前机身温度 {temp_c:.1}℃，超过预警值 {:.1}℃", safety.temp_warn_c),
                        );
                    } else if temp_c < safety.temp_warn_c - 3.0 {
                        temp_warned = false;
                    }

                    let vin_v = raw.input_voltage_10mv as f64 / 100.0;
                    if vin_v > 0.5 && vin_v < safety.vin_low_warn_v && !vin_warned {
                        vin_warned = true;
                        emit_alert(
                            &app,
                            &shared,
                            AlertKind::VinDrop,
                            "输入电源压降告警",
                            format!("当前输入电压 {vin_v:.2}V 低于 {:.1}V，请检查适配器/PD供电能力", safety.vin_low_warn_v),
                        );
                    } else if vin_v >= safety.vin_low_warn_v + 0.5 {
                        vin_warned = false;
                    }

                    let packet = TelemetryPacket {
                        timestamp_ms: now_ms(),
                        voltage_mv: raw.voltage_mv,
                        current_ma: raw.current_ma,
                        power_10mw: raw.power_10mw,
                        input_voltage_10mv: raw.input_voltage_10mv,
                        temp_01c: raw.temp_01c,
                        mode: raw.mode,
                        output_on: raw.output_on,
                        resistance_ohm,
                        mah_acc,
                        mwh_acc,
                        continuous_on_sec,
                    };

                    {
                        let mut s = shared.lock().unwrap();
                        s.latest_telemetry = Some(packet.clone());
                        s.diagnostics.telemetry_received =
                            s.diagnostics.telemetry_received.saturating_add(1);
                        s.diagnostics.last_telemetry_ms = Some(packet.timestamp_ms);
                        if packet.output_on {
                            if packet.current_ma > s.diagnostics.peak_current_ma {
                                s.diagnostics.peak_current_ma = packet.current_ma;
                            }
                            if packet.power_10mw > s.diagnostics.peak_power_10mw {
                                s.diagnostics.peak_power_10mw = packet.power_10mw;
                            }
                            if let Some(r) = packet.resistance_ohm {
                                match s.diagnostics.min_resistance_ohm {
                                    Some(prev) if r < prev => {
                                        s.diagnostics.min_resistance_ohm = Some(r);
                                    }
                                    None => {
                                        s.diagnostics.min_resistance_ohm = Some(r);
                                    }
                                    _ => {}
                                }
                            }
                        }
                        if s.telemetry_history.len() >= MAX_TELEMETRY_HISTORY {
                            s.telemetry_history.pop_front();
                        }
                        s.telemetry_history.push_back(packet.clone());
                    }
                    let _ = app.emit("telemetry-update", &packet);
                }
                Ok(None) => {}
                Err(e) => {
                    consecutive_io_errors += 1;
                    {
                        let mut s = shared.lock().unwrap();
                        s.diagnostics.io_errors = s.diagnostics.io_errors.saturating_add(1);
                        s.diagnostics.last_error = Some(e.clone());
                    }
                    if consecutive_io_errors >= 3 {
                        emit_alert(
                            &app,
                            &shared,
                            AlertKind::Disconnected,
                            "串口连接异常断开",
                            format!("连续通信失败（{e}），已断开连接。"),
                        );
                        let status = {
                            let mut s = shared.lock().unwrap();
                            s.connection.connected = false;
                            s.connection.is_mock = false;
                            s.injection = InjectionStatus::default();
                            s.connection.clone()
                        };
                        let _ = app.emit("connection-state", &status);
                        let _ = app.emit("injection-state", InjectionStatus::default());
                        return;
                    }
                }
            }
        }

        thread::sleep(Duration::from_millis(12));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock_device::MockLoadProfile;

    #[test]
    fn test_safety_ceiling_blocks_overvoltage_and_overcurrent() {
        let guard = SafetyGuardConfig {
            ceiling_lock_enabled: true,
            max_voltage_mv: 3300,
            max_current_ma: 2000,
            ..SafetyGuardConfig::default()
        };
        assert!(validate_safety_for_command(&guard, &AxCommand::SetVoltage(330)).is_ok());
        assert!(validate_safety_for_command(&guard, &AxCommand::SetVoltage(331)).is_err());
        assert!(validate_safety_for_command(&guard, &AxCommand::SetCurrent(200)).is_ok());
        assert!(validate_safety_for_command(&guard, &AxCommand::SetCurrent(201)).is_err());
        // 关闭输出始终放行
        assert!(validate_safety_for_command(&guard, &AxCommand::SetOutput(false)).is_ok());

        // 原始 Hex 帧同样受安全天花板拦截
        let safe_raw = AxCommand::SetVoltage(330).encode().unwrap();
        let over_raw = AxCommand::SetVoltage(500).encode().unwrap();
        assert!(validate_safety_for_raw_hex(&guard, &safe_raw).is_ok());
        assert!(validate_safety_for_raw_hex(&guard, &over_raw).is_err());
    }

    #[test]
    fn test_telemetry_analysis_detects_short_and_stats() {
        let safety = SafetyGuardConfig::default();
        let samples = vec![
            TelemetryPacket {
                timestamp_ms: 1000,
                voltage_mv: 450,
                current_ma: 1000,
                power_10mw: 45,
                input_voltage_10mv: 2000,
                temp_01c: 320,
                mode: RegulationMode::Cc,
                output_on: true,
                resistance_ohm: Some(0.45),
                mah_acc: 0.0,
                mwh_acc: 0.0,
                continuous_on_sec: 1.0,
            },
            TelemetryPacket {
                timestamp_ms: 2000,
                voltage_mv: 3300,
                current_ma: 68,
                power_10mw: 22,
                input_voltage_10mv: 2000,
                temp_01c: 330,
                mode: RegulationMode::Cv,
                output_on: true,
                resistance_ohm: Some(48.5),
                mah_acc: 0.25,
                mwh_acc: 0.12,
                continuous_on_sec: 2.0,
            },
        ];
        let analysis = analyze_telemetry_slice(&samples, 2, 10.0, &safety);
        assert_eq!(analysis.sample_count, 2);
        assert_eq!(analysis.cc_ratio_pct, 50.0);
        assert!(analysis.anomalies.iter().any(|a| a.contains("死短路")));
        assert!(analysis.anomalies.iter().any(|a| a.contains("阻抗显著波动")));
    }

    #[test]
    fn test_mock_dead_short_then_cleared_transition() {
        let mut mock = MockTransport::new();
        mock.update_mock(MockScenarioUpdate {
            profile: Some(MockLoadProfile::DeadShort {
                resistance_ohm: 0.5,
            }),
            trigger_short_cleared: None,
            input_voltage_v: None,
        });

        let mut buf = [0u8; 64];
        // 设置 3.3V / 1.0A 并开启输出
        mock.write_all(&AxCommand::SetVoltage(330).encode().unwrap()).unwrap();
        assert_eq!(mock.read_available(&mut buf).unwrap(), 1);
        assert_eq!(buf[0], ACK_BYTE);

        mock.write_all(&AxCommand::SetCurrent(100).encode().unwrap()).unwrap();
        assert_eq!(mock.read_available(&mut buf).unwrap(), 1);

        mock.write_all(&AxCommand::SetOutput(true).encode().unwrap()).unwrap();
        assert_eq!(mock.read_available(&mut buf).unwrap(), 1);

        // 查询：0.5Ω 负载在 1.0A 限流下应进入 CC，输出约 0.5V / 1.0A
        mock.write_all(&AxCommand::Query.encode().unwrap()).unwrap();
        let n = mock.read_available(&mut buf).unwrap();
        assert_eq!(n, 15);
        let t_short = RawTelemetry::decode(&buf[..n]).unwrap();
        assert!(t_short.output_on);
        assert_eq!(t_short.mode, RegulationMode::Cc);
        assert!((t_short.voltage_mv as i32 - 500).abs() <= 10);
        assert!((t_short.current_ma as i32 - 1000).abs() <= 10);

        // 触发“吹掉短路电容” -> 阻值跳变至 48Ω，应立即恢复 CV 且电压回到 3.3V
        mock.update_mock(MockScenarioUpdate {
            profile: None,
            trigger_short_cleared: Some(true),
            input_voltage_v: None,
        });
        mock.write_all(&AxCommand::Query.encode().unwrap()).unwrap();
        let n2 = mock.read_available(&mut buf).unwrap();
        let t_clear = RawTelemetry::decode(&buf[..n2]).unwrap();
        assert_eq!(t_clear.mode, RegulationMode::Cv);
        assert!((t_clear.voltage_mv as i32 - 3300).abs() <= 10);
        assert!(t_clear.current_ma < 100);
    }
}
