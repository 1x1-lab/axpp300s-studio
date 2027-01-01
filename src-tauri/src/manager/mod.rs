mod analysis;
mod injection;
mod safety;
mod types;
mod worker;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use tauri::{AppHandle, Emitter};

use crate::mock_device::{MockScenarioUpdate, MockTransport};
use crate::protocol::{opp_watts_to_raw, otp_c_to_raw, AxCommand};
use crate::storage::{
    load_config, save_config, save_csv_export, HwPresetGroup, LocalPreset, McpSettings,
    ShadowSettings,
};
use crate::transport::{PowerTransport, SerialTransport};

pub use self::types::{
    AppSnapshot, ChartDisplaySettings, ConnectSyncSettings, ConnectionStatus, HwGuardPatch,
    PulseConfig, RampConfig, SafetyGuardConfig, ShadowOverrideOptions, ShadowOverrideResult,
    TelemetryPacket, ThemeMode, UiActionEvent,
};
use self::analysis::{
    analyze_telemetry_slice, build_short_diagnosis, filter_telemetry_window, format_telemetry_csv,
};
use self::safety::{
    validate_pulse_safety, validate_ramp_safety, validate_safety_for_command,
    validate_safety_for_raw_hex,
};
use self::types::{
    AlertEvent, CommDiagnostics, HexLogEntry, InjectionStatus, SharedState, ShortDiagnosis,
    TelemetryAnalysis, WorkerRequest, MAX_ALERT_HISTORY, MAX_HEX_ALL_LOGS,
};
use self::worker::{now_ms, worker_loop};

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

    pub fn connect_serial(
        &self,
        port_name: String,
        baud_rate: u32,
    ) -> Result<ConnectionStatus, String> {
        self.disconnect();
        let transport = SerialTransport::open(&port_name, baud_rate)?;
        self.start_worker(Box::new(transport), Some(port_name), baud_rate, false)
    }

    pub fn connect_mock(&self) -> Result<ConnectionStatus, String> {
        self.disconnect();
        let transport = MockTransport::new();
        self.start_worker(
            Box::new(transport),
            Some("MOCK-PP300S".to_string()),
            115200,
            true,
        )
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

    fn worker_tx(&self) -> Result<mpsc::Sender<WorkerRequest>, String> {
        self.tx
            .lock()
            .unwrap()
            .clone()
            .ok_or_else(|| "尚未连接电源设备".to_string())
    }

    pub fn send_command(&self, cmd: AxCommand) -> Result<(), String> {
        {
            let s = self.shared.lock().unwrap();
            validate_safety_for_command(&s.safety, &cmd)?;
        }
        let tx = self.worker_tx()?;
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
        let tx = self.worker_tx()?;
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
        let tx = self.worker_tx()?;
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
            validate_pulse_safety(&s.safety, &cfg)?;
        }
        let tx = self.worker_tx()?;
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
            validate_ramp_safety(&s.safety, &cfg)?;
        }
        let tx = self.worker_tx()?;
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
        let (samples, total_buffered, safety, vset_mv, iset_ma) = {
            let s = self.shared.lock().unwrap();
            let filtered = filter_telemetry_window(&s.telemetry_history, window_sec);
            (
                filtered,
                s.telemetry_history.len(),
                s.safety.clone(),
                s.config.shadow.vset_mv,
                s.config.shadow.iset_ma,
            )
        };
        analyze_telemetry_slice(
            &samples,
            total_buffered,
            window_sec.unwrap_or(0.0),
            &safety,
            vset_mv,
            iset_ma,
        )
    }

    pub fn analyze_telemetry_since(&self, since_ms: u64) -> TelemetryAnalysis {
        let (samples, total_buffered, safety, vset_mv, iset_ma) = {
            let s = self.shared.lock().unwrap();
            let filtered: Vec<TelemetryPacket> = s
                .telemetry_history
                .iter()
                .filter(|p| p.timestamp_ms >= since_ms)
                .cloned()
                .collect();
            (
                filtered,
                s.telemetry_history.len(),
                s.safety.clone(),
                s.config.shadow.vset_mv,
                s.config.shadow.iset_ma,
            )
        };
        let duration = if samples.len() >= 2 {
            (samples
                .last()
                .unwrap()
                .timestamp_ms
                .saturating_sub(samples[0].timestamp_ms)) as f64
                / 1000.0
        } else {
            0.0
        };
        analyze_telemetry_slice(
            &samples,
            total_buffered,
            duration,
            &safety,
            vset_mv,
            iset_ma,
        )
    }

    pub fn diagnose_short_circuit(&self) -> ShortDiagnosis {
        let s = self.shared.lock().unwrap();
        build_short_diagnosis(
            &s.connection,
            s.latest_telemetry.as_ref(),
            &s.safety,
            &s.config.shadow,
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
        let csv = format_telemetry_csv(&samples);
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

    fn push_hw_guard_fields(
        &self,
        ovp_mv: Option<u16>,
        ocp_ma: Option<u16>,
        opp_watts: Option<u16>,
        otp_c: Option<u16>,
        delay_s: Option<u16>,
        rev_s: Option<u16>,
        applied: &mut Vec<String>,
        failed: &mut Vec<String>,
    ) {
        let mut try_push = |label: String, res: Result<(), String>| match res {
            Ok(()) => applied.push(label),
            Err(e) => failed.push(format!("{label} ({e})")),
        };

        if let Some(ovp) = ovp_mv {
            let norm = (ovp / 10) * 10;
            try_push(
                format!("OVP={:.2}V", norm as f64 / 1000.0),
                self.send_command(AxCommand::SetOvp(norm / 10)),
            );
        }
        if let Some(ocp) = ocp_ma {
            let norm = (ocp / 10) * 10;
            try_push(
                format!("OCP={:.2}A", norm as f64 / 1000.0),
                self.send_command(AxCommand::SetOcp(norm / 10)),
            );
        }
        if let Some(opp) = opp_watts {
            try_push(format!("OPP={opp}W"), self.set_opp_watts(opp));
        }
        if let Some(otp) = otp_c {
            try_push(format!("OTP={otp}℃"), self.set_otp_c(otp));
        }
        if let Some(delay) = delay_s {
            try_push(
                format!("DELAY={delay}s"),
                self.send_command(AxCommand::SetDelay(delay)),
            );
        }
        if let Some(rev) = rev_s {
            try_push(
                format!("REV={rev}s"),
                self.send_command(AxCommand::SetRev(rev)),
            );
        }
    }

    /// 保存硬件护栏与定时参数（OVP/OCP/OPP/OTP/DELAY/REV）到本地影子配置；
    /// 若 push_to_device 为 true 且设备已连接，则立即按安全顺序下发至电源本机。
    pub fn save_and_sync_hw_guard(
        &self,
        patch: HwGuardPatch,
    ) -> Result<ShadowOverrideResult, String> {
        if let Some(ovp) = patch.ovp_mv {
            if ovp > 30500 {
                return Err(format!(
                    "OVP 超出协议范围 (0~30.50V): {:.2}V",
                    ovp as f64 / 1000.0
                ));
            }
        }
        if let Some(ocp) = patch.ocp_ma {
            if ocp > 10500 {
                return Err(format!(
                    "OCP 超出协议范围 (0~10.50A): {:.2}A",
                    ocp as f64 / 1000.0
                ));
            }
        }
        let norm_opp = match patch.opp_watts {
            Some(opp) => Some(opp_watts_to_raw(opp).map_err(|e| e.to_string())? * 10 + 10),
            None => None,
        };
        let norm_otp = match patch.otp_c {
            Some(otp) => Some(otp_c_to_raw(otp).map_err(|e| e.to_string())? * 10),
            None => None,
        };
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

        let norm_ovp = patch.ovp_mv.map(|v| (v / 10) * 10);
        let norm_ocp = patch.ocp_ma.map(|v| (v / 10) * 10);

        let mut saved = Vec::new();
        let (connected, shadow_after) = {
            let mut s = self.shared.lock().unwrap();
            let sh = &mut s.config.shadow;
            if let Some(norm) = norm_ovp {
                sh.ovp_mv = Some(norm);
                saved.push(format!("OVP={:.2}V", norm as f64 / 1000.0));
            }
            if let Some(norm) = norm_ocp {
                sh.ocp_ma = Some(norm);
                saved.push(format!("OCP={:.2}A", norm as f64 / 1000.0));
            }
            if let Some(norm) = norm_opp {
                sh.opp_watts = Some(norm);
                saved.push(format!("OPP={norm}W"));
            }
            if let Some(norm) = norm_otp {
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
            self.push_hw_guard_fields(
                norm_ovp,
                norm_ocp,
                norm_opp,
                norm_otp,
                patch.delay_s,
                patch.rev_s,
                &mut applied,
                &mut failed,
            );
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

        if options.include_hw_guard {
            self.push_hw_guard_fields(
                sh.ovp_mv,
                sh.ocp_ma,
                sh.opp_watts,
                sh.otp_c,
                sh.delay_s,
                sh.rev_s,
                &mut applied,
                &mut failed,
            );
        }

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
