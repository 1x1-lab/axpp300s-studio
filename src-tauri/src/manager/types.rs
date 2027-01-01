use std::collections::VecDeque;
use std::sync::mpsc;

use serde::{Deserialize, Serialize};

use crate::mock_device::MockScenarioUpdate;
use crate::protocol::{AxCommand, RegulationMode};
pub use crate::storage::{
    ChartDisplaySettings, ConnectSyncSettings, SafetyGuardConfig, ThemeMode,
};
use crate::storage::{LocalPreset, PersistedConfig, ShadowSettings};

pub(crate) const MAX_TELEMETRY_HISTORY: usize = 6000;
pub(crate) const MAX_ALERT_HISTORY: usize = 200;
pub(crate) const MAX_HEX_CONTROL_LOGS: usize = 300;
pub(crate) const MAX_HEX_ALL_LOGS: usize = 300;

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

pub(crate) enum WorkerRequest {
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

pub(crate) struct SharedState {
    pub(crate) connection: ConnectionStatus,
    pub(crate) latest_telemetry: Option<TelemetryPacket>,
    pub(crate) config: PersistedConfig,
    pub(crate) safety: SafetyGuardConfig,
    pub(crate) injection: InjectionStatus,
    pub(crate) telemetry_history: VecDeque<TelemetryPacket>,
    pub(crate) alert_history: VecDeque<AlertEvent>,
    pub(crate) hex_control_logs: VecDeque<HexLogEntry>,
    pub(crate) hex_all_logs: VecDeque<HexLogEntry>,
    pub(crate) diagnostics: CommDiagnostics,
}
