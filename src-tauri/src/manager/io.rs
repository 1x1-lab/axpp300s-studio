use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use chrono::Utc;
use tauri::{AppHandle, Emitter};

use crate::protocol::{
    describe_rx_telemetry, describe_tx_frame, extract_telemetry_frame, format_hex, AxCommand,
    RawTelemetry, ScreenScope, ACK_BYTE,
};
use crate::storage::{save_config, SafetyGuardConfig};
use crate::transport::PowerTransport;

use super::safety::validate_safety_for_raw_hex;
use super::types::{
    AlertEvent, AlertKind, HexLogEntry, InjectionStatus, SharedState, MAX_ALERT_HISTORY,
    MAX_HEX_ALL_LOGS, MAX_HEX_CONTROL_LOGS,
};

pub(crate) fn now_ms() -> u64 {
    Utc::now().timestamp_millis().max(0) as u64
}

pub(crate) fn record_io_error(shared: &Arc<Mutex<SharedState>>, err: &str) {
    let mut s = shared.lock().unwrap();
    s.diagnostics.io_errors = s.diagnostics.io_errors.saturating_add(1);
    s.diagnostics.last_error = Some(err.to_string());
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
            record_io_error(shared, &e);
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
                    record_io_error(shared, &e);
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

pub(crate) fn poll_once(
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

pub(crate) fn send_raw_frame(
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
