mod advanced;
mod diagnostics;
mod power;
mod schema;
mod short_debug;

use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde_json::{json, Value};
use tauri::AppHandle;

use crate::manager::{DeviceManager, TelemetryPacket, UiActionEvent};
use crate::storage::McpSettings;

pub(crate) use self::schema::mcp_tools_schema;

pub(crate) enum ToolOutcome {
    Ok { data: Value, summary: String },
    ToolError { message: String, summary: String },
    InvalidParams(String),
}

pub(crate) fn require_control(settings: &McpSettings, tool: &str) -> Result<(), ToolOutcome> {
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

pub(crate) fn arg_f64(args: &Value, key: &str) -> Option<f64> {
    args.get(key).and_then(|v| v.as_f64())
}

pub(crate) fn arg_u64(args: &Value, key: &str) -> Option<u64> {
    args.get(key).and_then(|v| {
        v.as_u64()
            .or_else(|| v.as_f64().filter(|f| *f >= 0.0).map(|f| f.round() as u64))
    })
}

pub(crate) fn arg_bool(args: &Value, key: &str) -> Option<bool> {
    args.get(key).and_then(|v| v.as_bool())
}

pub(crate) fn arg_str<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key).and_then(|v| v.as_str())
}

pub(crate) fn volts_to_mv(v: f64, max_v: f64, label: &str) -> Result<u16, ToolOutcome> {
    if !v.is_finite() || v < 0.0 || v > max_v {
        return Err(ToolOutcome::InvalidParams(format!(
            "{label} 超出范围，允许 0.00 ~ {max_v:.2} V，当前为 {v}"
        )));
    }
    Ok((v * 1000.0).round() as u16)
}

pub(crate) fn amps_to_ma(a: f64, max_a: f64, label: &str) -> Result<u16, ToolOutcome> {
    if !a.is_finite() || a < 0.0 || a > max_a {
        return Err(ToolOutcome::InvalidParams(format!(
            "{label} 超出范围，允许 0.00 ~ {max_a:.2} A，当前为 {a}"
        )));
    }
    Ok((a * 1000.0).round() as u16)
}

pub(crate) fn notify_ui(mgr: &DeviceManager, msg: impl Into<String>, toast_type: &str) {
    mgr.emit_ui_action(UiActionEvent {
        tab: None,
        drawer_open: None,
        drawer_tab: None,
        toast_message: Some(msg.into()),
        toast_type: Some(toast_type.to_string()),
    });
}

pub(crate) fn format_telemetry_rich(pkt: &TelemetryPacket) -> Value {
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

pub(crate) fn parse_hex_string(s: &str) -> Result<Vec<u8>, String> {
    let tokens: Vec<&str> = s
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return Err("Hex 字符串为空".to_string());
    }
    let mut out = Vec::with_capacity(tokens.len());
    for tok in tokens {
        let clean = tok
            .strip_prefix("0x")
            .or_else(|| tok.strip_prefix("0X"))
            .unwrap_or(tok);
        let b =
            u8::from_str_radix(clean, 16).map_err(|_| format!("无效的十六进制字节: `{tok}`"))?;
        out.push(b);
    }
    Ok(out)
}

pub(crate) fn execute_tool(
    name: &str,
    args: &Value,
    settings: &McpSettings,
    app: &AppHandle,
    mgr: &Arc<DeviceManager>,
    stop_flag: &AtomicBool,
) -> ToolOutcome {
    if let Some(res) = diagnostics::try_execute(name, args, mgr, stop_flag) {
        return res;
    }
    if let Some(res) = power::try_execute(name, args, settings, mgr) {
        return res;
    }
    if let Some(res) = short_debug::try_execute(name, args, settings, mgr) {
        return res;
    }
    if let Some(res) = advanced::try_execute(name, args, settings, app, mgr) {
        return res;
    }
    ToolOutcome::InvalidParams(format!("Unknown tool: {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_hex_string() {
        let bytes = parse_hex_string("A5 FF 00 00 FF 5A").unwrap();
        assert_eq!(bytes, vec![0xA5, 0xFF, 0x00, 0x00, 0xFF, 0x5A]);
        let bytes2 = parse_hex_string("0xA5,0x08,0x01,0x00,0x09,0x5A").unwrap();
        assert_eq!(bytes2, vec![0xA5, 0x08, 0x01, 0x00, 0x09, 0x5A]);
        assert!(parse_hex_string("ZZ").is_err());
    }
}
