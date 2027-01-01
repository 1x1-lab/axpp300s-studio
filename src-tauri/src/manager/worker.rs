use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;

use tauri::{AppHandle, Emitter};

use crate::protocol::{
    describe_rx_telemetry, describe_tx_frame, extract_telemetry_frame, format_hex, AxCommand,
    RawTelemetry, RegulationMode, ScreenScope, ACK_BYTE,
};
use crate::storage::{save_config, SafetyGuardConfig};
use crate::transport::PowerTransport;

use super::analysis::is_effective_cc;
use super::injection::ActiveInjection;
use super::safety::{validate_safety_for_command, validate_safety_for_raw_hex};
use super::types::{
    AlertEvent, AlertKind, HexLogEntry, InjectionStatus, SharedState, TelemetryPacket,
    WorkerRequest, MAX_ALERT_HISTORY, MAX_HEX_ALL_LOGS, MAX_HEX_CONTROL_LOGS,
    MAX_TELEMETRY_HISTORY,
};

pub(crate) fn now_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

pub(crate) fn emit_hex(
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

pub(crate) fn emit_alert(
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

pub(crate) fn send_write_with_ack(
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
        ScreenScope::DigitalOrCurve => "请确认电源屏幕当前处于「数字或曲线界面」",
        ScreenScope::ChineseUi => "请确认电源屏幕当前处于「中文界面」",
        ScreenScope::All => "请检查串口连接或波特率",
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

pub(crate) fn update_shadow_after_cmd(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    cmd: &AxCommand,
) {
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

pub(crate) fn publish_injection(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    st: InjectionStatus,
) {
    {
        let mut s = shared.lock().unwrap();
        s.injection = st.clone();
    }
    let _ = app.emit("injection-state", &st);
}

fn send_raw_frame(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    transport: &mut dyn PowerTransport,
    safety: &SafetyGuardConfig,
    bytes: &[u8],
    expect_ack: bool,
) -> Result<String, String> {
    validate_safety_for_raw_hex(safety, bytes)?;
    let _ = transport.clear_buffers();
    transport.write_all(bytes)?;
    emit_hex(app, shared, "TX", bytes, describe_tx_frame(bytes), true);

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
        app,
        shared,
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
}

/// 进入 CC 判定的连续帧数门槛（10Hz 下约 300ms）
const CC_CONFIRM_FRAMES: u32 = 3;
/// 短路解除时允许的短暂 CV 过渡帧数（覆盖故障电容刚烧开时输出电容回充的 1~2 帧过渡）
const SHORT_CLEAR_CV_GRACE_FRAMES: u32 = 5;
/// 认定本次 CC 确实经历过低阻短路的迟滞系数（例如默认解除阈值 20Ω → CC 期间最低阻值须 < 16Ω）
const SHORT_ENTRY_HYSTERESIS_RATIO: f64 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CcShortTransition {
    EnteredCc,
    ShortCleared,
}

/// 恒流限流 (CC) 与短路解除 (CC → CV) 状态机
#[derive(Debug, Default)]
struct CcShortStateMachine {
    consecutive_cc_frames: u32,
    was_in_cc: bool,
    cc_min_resistance_ohm: Option<f64>,
    cv_grace_frames: u32,
}

impl CcShortStateMachine {
    fn reset(&mut self) {
        self.consecutive_cc_frames = 0;
        self.was_in_cc = false;
        self.cc_min_resistance_ohm = None;
        self.cv_grace_frames = 0;
    }

    fn step(
        &mut self,
        raw: RawTelemetry,
        resistance_ohm: Option<f64>,
        continuous_on_sec: f64,
        safety: &SafetyGuardConfig,
        shadow_vset_mv: Option<u16>,
        shadow_iset_ma: Option<u16>,
    ) -> Option<CcShortTransition> {
        if !raw.output_on {
            self.reset();
            return None;
        }

        let is_real_cc = is_effective_cc(
            raw.output_on,
            raw.mode,
            raw.voltage_mv,
            raw.current_ma,
            resistance_ohm,
            continuous_on_sec,
            shadow_vset_mv,
            shadow_iset_ma,
        );

        if is_real_cc {
            self.cv_grace_frames = 0;
            if let Some(r) = resistance_ohm {
                self.cc_min_resistance_ohm = Some(match self.cc_min_resistance_ohm {
                    Some(prev) => prev.min(r),
                    None => r,
                });
            }
            self.consecutive_cc_frames = self.consecutive_cc_frames.saturating_add(1);
            if !self.was_in_cc && self.consecutive_cc_frames == CC_CONFIRM_FRAMES {
                self.was_in_cc = true;
                return Some(CcShortTransition::EnteredCc);
            }
            return None;
        }

        self.consecutive_cc_frames = 0;
        if !self.was_in_cc {
            self.cc_min_resistance_ohm = None;
            self.cv_grace_frames = 0;
            return None;
        }

        if raw.mode == RegulationMode::Cv {
            let short_entry_limit = safety.cleared_resistance_ohm * SHORT_ENTRY_HYSTERESIS_RATIO;
            let was_short_during_cc = self
                .cc_min_resistance_ohm
                .map(|r_min| r_min < short_entry_limit)
                .unwrap_or(false);

            if !was_short_during_cc {
                // 普通高阻负载限流退出（非短路），静默恢复即可，不误报“短路解除”也不自动断电
                self.reset();
                return None;
            }

            let r_cleared = resistance_ohm
                .map(|r| r >= safety.cleared_resistance_ohm)
                .unwrap_or(true);
            if r_cleared {
                self.reset();
                return Some(CcShortTransition::ShortCleared);
            }

            // 仍在低阻区间但已回到 CV（兼容电容刚烧开时的短暂回充帧；若持续低阻说明只是降压退出 CC）
            self.cv_grace_frames = self.cv_grace_frames.saturating_add(1);
            if self.cv_grace_frames >= SHORT_CLEAR_CV_GRACE_FRAMES {
                self.reset();
            }
        }

        None
    }
}

/// 遥测状态追踪器（能耗积分、连续上电超时、CC 限流/短路解除、温升与欠压告警）
struct TelemetryTracker {
    mah_acc: f64,
    mwh_acc: f64,
    last_telemetry_instant: Option<Instant>,
    continuous_on_since: Option<Instant>,
    cc_state: CcShortStateMachine,
    temp_warned: bool,
    vin_warned: bool,
}

impl TelemetryTracker {
    fn new() -> Self {
        Self {
            mah_acc: 0.0,
            mwh_acc: 0.0,
            last_telemetry_instant: None,
            continuous_on_since: None,
            cc_state: CcShortStateMachine::default(),
            temp_warned: false,
            vin_warned: false,
        }
    }

    fn reset_energy(&mut self) {
        self.mah_acc = 0.0;
        self.mwh_acc = 0.0;
    }

    fn reset_on_emergency_stop(&mut self) {
        self.continuous_on_since = None;
        self.cc_state.reset();
    }

    fn process_sample(
        &mut self,
        app: &AppHandle,
        shared: &Arc<Mutex<SharedState>>,
        transport: &mut dyn PowerTransport,
        safety: &SafetyGuardConfig,
        injection: &mut ActiveInjection,
        raw: RawTelemetry,
    ) {
        let now = Instant::now();
        let dt_sec = self
            .last_telemetry_instant
            .map(|prev| now.duration_since(prev).as_secs_f64().clamp(0.0, 2.0))
            .unwrap_or(0.0);
        self.last_telemetry_instant = Some(now);

        if raw.output_on {
            self.mah_acc += (raw.current_ma as f64) * (dt_sec / 3600.0);
            self.mwh_acc += (raw.power_10mw as f64 * 10.0) * (dt_sec / 3600.0);
            if self.continuous_on_since.is_none() {
                self.continuous_on_since = Some(now);
            }
        } else {
            self.continuous_on_since = None;
            self.cc_state.reset();
        }

        let continuous_on_sec = self
            .continuous_on_since
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);

        let resistance_ohm = if raw.output_on && raw.current_ma >= 5 {
            Some((raw.voltage_mv as f64) / (raw.current_ma as f64))
        } else {
            None
        };

        let (shadow_vset_mv, shadow_iset_ma) = {
            let s = shared.lock().unwrap();
            (s.config.shadow.vset_mv, s.config.shadow.iset_ma)
        };

        // CC 进入与短路解除状态机：
        // 结合上电软启动假 CC 过滤、ISET/VSET 校验以及“曾处于低阻短路”前提，
        // 避免 AX PP300S 开机 ~1.5s 软启动滞留 CC 位或普通高阻负载限流退出时误报警并自动断电。
        if raw.output_on {
            match self.cc_state.step(
                raw,
                resistance_ohm,
                continuous_on_sec,
                safety,
                shadow_vset_mv,
                shadow_iset_ma,
            ) {
                Some(CcShortTransition::EnteredCc) => {
                    let r_str = resistance_ohm
                        .map(|r| format!("{r:.2} Ω"))
                        .unwrap_or_else(|| "--".to_string());
                    emit_alert(
                        app,
                        shared,
                        AlertKind::EnteredCc,
                        "进入恒流限流 (CC)",
                        format!(
                            "检测到限流状态：{:.3}V / {:.3}A，等效阻抗 {r_str}",
                            raw.voltage_mv as f64 / 1000.0,
                            raw.current_ma as f64 / 1000.0
                        ),
                    );
                }
                Some(CcShortTransition::ShortCleared) => {
                    let r_str = resistance_ohm
                        .map(|r| format!("{r:.1} Ω"))
                        .unwrap_or_else(|| "OPEN".to_string());
                    emit_alert(
                        app,
                        shared,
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
                        injection.stop(app, shared, transport, true);
                    }
                }
                None => {}
            }

            // 单次连续烧机安全超时保护（仅在启用天花板锁且非脉冲休止时生效）
            if safety.ceiling_lock_enabled
                && safety.max_continuous_on_sec > 0
                && injection.is_continuous_mode()
                && continuous_on_sec >= safety.max_continuous_on_sec as f64
            {
                injection.stop(app, shared, transport, true);
                self.continuous_on_since = None;
                emit_alert(
                    app,
                    shared,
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
        if temp_c >= safety.temp_warn_c && !self.temp_warned {
            self.temp_warned = true;
            emit_alert(
                app,
                shared,
                AlertKind::OverTemp,
                "电源温度偏高",
                format!(
                    "当前机身温度 {temp_c:.1}℃，超过预警值 {:.1}℃",
                    safety.temp_warn_c
                ),
            );
        } else if temp_c < safety.temp_warn_c - 3.0 {
            self.temp_warned = false;
        }

        let vin_v = raw.input_voltage_10mv as f64 / 100.0;
        if vin_v > 0.5 && vin_v < safety.vin_low_warn_v && !self.vin_warned {
            self.vin_warned = true;
            emit_alert(
                app,
                shared,
                AlertKind::VinDrop,
                "输入电源压降告警",
                format!(
                    "当前输入电压 {vin_v:.2}V 低于 {:.1}V，请检查适配器/PD供电能力",
                    safety.vin_low_warn_v
                ),
            );
        } else if vin_v >= safety.vin_low_warn_v + 0.5 {
            self.vin_warned = false;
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
            mah_acc: self.mah_acc,
            mwh_acc: self.mwh_acc,
            continuous_on_sec,
        };

        {
            let mut s = shared.lock().unwrap();
            s.latest_telemetry = Some(packet.clone());
            s.diagnostics.telemetry_received = s.diagnostics.telemetry_received.saturating_add(1);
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
}

pub(crate) fn worker_loop(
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
    let mut tracker = TelemetryTracker::new();
    let mut consecutive_io_errors: u32 = 0;
    let mut injection = ActiveInjection::None;

    while !stop_flag.load(Ordering::SeqCst) {
        // 1. 排空请求通道，急停指令优先插队到队列头部
        while let Ok(req) = req_rx.try_recv() {
            match req {
                WorkerRequest::Shutdown => return,
                WorkerRequest::EmergencyStop { .. } => pending_queue.push_front(req),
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
                    tracker.reset_on_emergency_stop();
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
                    let res = send_raw_frame(
                        &app,
                        &shared,
                        transport.as_mut(),
                        &safety,
                        &bytes,
                        expect_ack,
                    );
                    let _ = reply.send(res);
                }
                WorkerRequest::UpdateSafety(cfg) => {
                    safety = cfg;
                }
                WorkerRequest::SetPollHz(hz) => {
                    poll_hz = hz.clamp(2, 20);
                }
                WorkerRequest::ResetEnergy => {
                    tracker.reset_energy();
                }
                WorkerRequest::StartPulse { cfg, reply } => {
                    let res = injection.start_pulse(&app, &shared, transport.as_mut(), cfg);
                    let _ = reply.send(res);
                }
                WorkerRequest::StartRamp { cfg, reply } => {
                    let res = injection.start_ramp(&app, &shared, transport.as_mut(), cfg);
                    let _ = reply.send(res);
                }
                WorkerRequest::StopInjection { turn_off } => {
                    injection.stop(&app, &shared, transport.as_mut(), turn_off);
                }
                WorkerRequest::UpdateMock(update) => {
                    transport.update_mock(update);
                }
                WorkerRequest::Shutdown => return,
            }
        }

        // 3. 推进 Rust 侧精准脉冲烧机 / 自动缓升任务
        injection.tick(&app, &shared, transport.as_mut(), &safety);

        // 4. 定时轮询 0xFF 遥测
        let poll_interval = Duration::from_millis((1000u64 / poll_hz.max(1) as u64).max(50));
        if last_poll.elapsed() >= poll_interval {
            last_poll = Instant::now();
            match poll_once(&app, &shared, transport.as_mut(), &mut rx_ring) {
                Ok(Some(raw)) => {
                    consecutive_io_errors = 0;
                    tracker.process_sample(
                        &app,
                        &shared,
                        transport.as_mut(),
                        &safety,
                        &mut injection,
                        raw,
                    );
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
    use crate::mock_device::{MockLoadProfile, MockScenarioUpdate, MockTransport};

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
        mock.write_all(&AxCommand::SetVoltage(330).encode().unwrap())
            .unwrap();
        assert_eq!(mock.read_available(&mut buf).unwrap(), 1);
        assert_eq!(buf[0], ACK_BYTE);

        mock.write_all(&AxCommand::SetCurrent(100).encode().unwrap())
            .unwrap();
        assert_eq!(mock.read_available(&mut buf).unwrap(), 1);

        mock.write_all(&AxCommand::SetOutput(true).encode().unwrap())
            .unwrap();
        assert_eq!(mock.read_available(&mut buf).unwrap(), 1);

        mock.write_all(&AxCommand::Query.encode().unwrap()).unwrap();
        let n = mock.read_available(&mut buf).unwrap();
        assert_eq!(n, 15);
        let t_short = RawTelemetry::decode(&buf[..n]).unwrap();
        assert!(t_short.output_on);
        assert_eq!(t_short.mode, RegulationMode::Cc);
        assert!((t_short.voltage_mv as i32 - 500).abs() <= 10);
        assert!((t_short.current_ma as i32 - 1000).abs() <= 10);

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

    fn sample(output_on: bool, mode: RegulationMode, voltage_mv: u16, current_ma: u16) -> RawTelemetry {
        RawTelemetry {
            voltage_mv,
            current_ma,
            power_10mw: ((voltage_mv as u32 * current_ma as u32) / 10_000) as u16,
            input_voltage_10mv: 2004,
            temp_01c: 280,
            mode,
            output_on,
        }
    }

    fn resistance_of(raw: RawTelemetry) -> Option<f64> {
        if raw.output_on && raw.current_ma >= 5 {
            Some(raw.voltage_mv as f64 / raw.current_ma as f64)
        } else {
            None
        }
    }

    #[test]
    fn test_soft_start_fake_cc_does_not_trigger_alerts_or_auto_off() {
        // 复现实机 AX PP300S 在 4.30V / 0.20A 上电软启动约 1.4s 滞留 CC 标志的场景
        let safety = SafetyGuardConfig::default();
        let mut sm = CcShortStateMachine::default();
        let frames = [
            (0.2, sample(true, RegulationMode::Cc, 0, 0)),
            (0.7, sample(true, RegulationMode::Cc, 4191, 6)),
            (1.1, sample(true, RegulationMode::Cc, 4189, 10)),
            (1.2, sample(true, RegulationMode::Cc, 4202, 12)),
            (1.3, sample(true, RegulationMode::Cc, 4216, 13)),
            (1.4, sample(true, RegulationMode::Cv, 4248, 15)),
            (1.6, sample(true, RegulationMode::Cv, 4300, 45)),
        ];
        for (t_sec, raw) in frames {
            let tr = sm.step(raw, resistance_of(raw), t_sec, &safety, Some(4300), Some(200));
            assert_eq!(tr, None, "软启动假 CC 不应误触发告警 (t={t_sec}s)");
        }
    }

    #[test]
    fn test_soft_start_fake_cc_without_shadow_also_ignored() {
        let safety = SafetyGuardConfig::default();
        let mut sm = CcShortStateMachine::default();
        let frames = [
            (1.1, sample(true, RegulationMode::Cc, 4189, 10)),
            (1.2, sample(true, RegulationMode::Cc, 4202, 12)),
            (1.3, sample(true, RegulationMode::Cc, 4216, 13)),
            (1.4, sample(true, RegulationMode::Cv, 4248, 15)),
        ];
        for (t_sec, raw) in frames {
            let tr = sm.step(raw, resistance_of(raw), t_sec, &safety, None, None);
            assert_eq!(tr, None);
        }
    }

    #[test]
    fn test_normal_high_resistance_cc_exit_does_not_trigger_short_cleared() {
        // 4.50V / 0.10A 下 38Ω 正常负载真实进入限流，随后降压至 4.30V 回到 CV：
        // 应当报 EnteredCc，但绝不能误报“短路已解除”或自动断电
        let safety = SafetyGuardConfig::default();
        let mut sm = CcShortStateMachine::default();
        let cc_frames = [
            (5.0, sample(true, RegulationMode::Cc, 4500, 106)),
            (5.1, sample(true, RegulationMode::Cc, 4480, 110)),
            (5.2, sample(true, RegulationMode::Cc, 4450, 114)),
        ];
        let mut entered = false;
        for (t_sec, raw) in cc_frames {
            if sm.step(raw, resistance_of(raw), t_sec, &safety, Some(4500), Some(100))
                == Some(CcShortTransition::EnteredCc)
            {
                entered = true;
            }
        }
        assert!(entered, "真实高阻限流应报告 EnteredCc");

        let exit_raw = sample(true, RegulationMode::Cv, 4300, 98);
        let tr = sm.step(
            exit_raw,
            resistance_of(exit_raw),
            5.5,
            &safety,
            Some(4300),
            Some(100),
        );
        assert_eq!(tr, None, "高阻负载退出限流不应误判为短路解除");
    }

    #[test]
    fn test_real_dead_short_and_blown_capacitor_triggers_short_cleared() {
        // 真实 0.45Ω 死短路（即使在上电/脉冲 1s 窗口内）应立即识别 CC，并在电容烧开（含 1 帧回充过渡）后报 ShortCleared
        let safety = SafetyGuardConfig::default();
        let mut sm = CcShortStateMachine::default();

        let short_raw = sample(true, RegulationMode::Cc, 450, 1000);
        assert_eq!(
            sm.step(short_raw, resistance_of(short_raw), 0.1, &safety, Some(1000), Some(1000)),
            None
        );
        assert_eq!(
            sm.step(short_raw, resistance_of(short_raw), 0.2, &safety, Some(1000), Some(1000)),
            None
        );
        assert_eq!(
            sm.step(short_raw, resistance_of(short_raw), 0.3, &safety, Some(1000), Some(1000)),
            Some(CcShortTransition::EnteredCc)
        );

        // 第 1 帧 CV 过渡（电容回充瞬间 R≈10Ω）等待，第 2 帧回升至 48.5Ω 触发 ShortCleared
        let transition_raw = sample(true, RegulationMode::Cv, 2000, 200);
        assert_eq!(
            sm.step(transition_raw, resistance_of(transition_raw), 0.4, &safety, Some(3300), Some(1000)),
            None
        );
        let cleared_raw = sample(true, RegulationMode::Cv, 3300, 68);
        assert_eq!(
            sm.step(cleared_raw, resistance_of(cleared_raw), 0.5, &safety, Some(3300), Some(1000)),
            Some(CcShortTransition::ShortCleared)
        );
    }

    #[test]
    fn test_partial_short_cleared_to_open_circuit_triggers_short_cleared() {
        let safety = SafetyGuardConfig::default();
        let mut sm = CcShortStateMachine::default();

        let partial = sample(true, RegulationMode::Cc, 1500, 300); // 5.0Ω
        for (i, t) in [0.1, 0.2, 0.3].into_iter().enumerate() {
            let tr = sm.step(partial, resistance_of(partial), t, &safety, Some(3300), Some(300));
            assert_eq!(tr, if i == 2 { Some(CcShortTransition::EnteredCc) } else { None });
        }

        // 移除短路件后开路 (<5mA -> resistance_ohm = None)
        let open = sample(true, RegulationMode::Cv, 3300, 0);
        assert_eq!(
            sm.step(open, resistance_of(open), 0.4, &safety, Some(3300), Some(300)),
            Some(CcShortTransition::ShortCleared)
        );
    }

    #[test]
    fn test_manual_panel_knob_lower_iset_still_detects_cc_after_settle() {
        // 软件影子 ISET=200mA，用户在电源实体面板把旋钮拧低到 50mA 导致 40Ω 负载压降至 2.0V 限流
        let safety = SafetyGuardConfig::default();
        let mut sm = CcShortStateMachine::default();
        let raw = sample(true, RegulationMode::Cc, 2000, 50);

        assert_eq!(sm.step(raw, resistance_of(raw), 2.1, &safety, Some(4300), Some(200)), None);
        assert_eq!(sm.step(raw, resistance_of(raw), 2.2, &safety, Some(4300), Some(200)), None);
        assert_eq!(
            sm.step(raw, resistance_of(raw), 2.3, &safety, Some(4300), Some(200)),
            Some(CcShortTransition::EnteredCc)
        );
    }
}
