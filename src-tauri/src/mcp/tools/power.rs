use std::sync::Arc;

use serde_json::{json, Value};

use crate::manager::DeviceManager;
use crate::protocol::AxCommand;
use crate::storage::{LocalPreset, McpSettings};
use crate::transport::probe_baud_rate;

use super::{
    amps_to_ma, arg_bool, arg_f64, arg_str, arg_u64, notify_ui, require_control, volts_to_mv,
    ToolOutcome,
};

/// B/C/D. 急停、连接管理、采样率、输出开关、电压电流、保护与预设工具
pub(crate) fn try_execute(
    name: &str,
    args: &Value,
    settings: &McpSettings,
    mgr: &Arc<DeviceManager>,
) -> Option<ToolOutcome> {
    let outcome = match name {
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
                return Some(e);
            }
            let Some(port_name) = arg_str(args, "port_name")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return Some(ToolOutcome::InvalidParams(
                    "缺少 port_name 参数（如 COM3）".to_string(),
                ));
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
                return Some(e);
            }
            let Some(port_name) = arg_str(args, "port_name")
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
            else {
                return Some(ToolOutcome::InvalidParams(
                    "缺少 port_name 参数（如 COM3）".to_string(),
                ));
            };
            let baud_rate = arg_u64(args, "baud_rate").unwrap_or(115200) as u32;
            match mgr.connect_serial(port_name.to_string(), baud_rate) {
                Ok(status) => {
                    notify_ui(
                        mgr,
                        format!("MCP 已连接串口 {port_name} ({baud_rate} bps)"),
                        "ok",
                    );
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
                return Some(e);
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
                return Some(e);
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
                return Some(e);
            }
            let Some(hz) = arg_u64(args, "hz") else {
                return Some(ToolOutcome::InvalidParams("缺少 hz 参数 (2..=20)".to_string()));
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
                return Some(ToolOutcome::InvalidParams("缺少布尔参数 on".to_string()));
            };
            // 关闭输出始终安全允许；开启输出需要控制权限
            if on {
                if let Err(e) = require_control(settings, name) {
                    return Some(e);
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
                return Some(e);
            }
            let v_opt = arg_f64(args, "voltage_v");
            let i_opt = arg_f64(args, "current_a");
            if v_opt.is_none() && i_opt.is_none() {
                return Some(ToolOutcome::InvalidParams(
                    "至少提供 voltage_v 或 current_a 中的一个参数".to_string(),
                ));
            }
            let mut applied = serde_json::Map::new();
            let mut parts = Vec::new();
            if let Some(i_a) = i_opt {
                let ma = match amps_to_ma(i_a, 10.1, "current_a") {
                    Ok(v) => v,
                    Err(err) => return Some(err),
                };
                if let Err(e) = mgr.send_command(AxCommand::SetCurrent(ma / 10)) {
                    return Some(ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置电流 {i_a:.2}A 失败"),
                    });
                }
                let eff_ma = (ma / 10) * 10;
                applied.insert("current_ma".into(), json!(eff_ma));
                applied.insert("current_a".into(), json!(eff_ma as f64 / 1000.0));
                parts.push(format!("ISET={:.2}A", eff_ma as f64 / 1000.0));
            }
            if let Some(v_v) = v_opt {
                let mv = match volts_to_mv(v_v, 30.0, "voltage_v") {
                    Ok(v) => v,
                    Err(err) => return Some(err),
                };
                if let Err(e) = mgr.send_command(AxCommand::SetVoltage(mv / 10)) {
                    return Some(ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置电压 {v_v:.2}V 失败"),
                    });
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
                return Some(e);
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
                return Some(ToolOutcome::InvalidParams(
                    "至少需要提供一项保护/定时参数 (ovp_v / ocp_a / opp_watts / otp_c / delay_s / rev_s)"
                        .to_string(),
                ));
            }
            let mut applied = serde_json::Map::new();
            let mut notes = Vec::new();
            if let Some(v) = ovp {
                let mv = match volts_to_mv(v, 30.5, "ovp_v") {
                    Ok(x) => x,
                    Err(err) => return Some(err),
                };
                if let Err(e) = mgr.send_command(AxCommand::SetOvp(mv / 10)) {
                    return Some(ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 OVP {v:.2}V 失败"),
                    });
                }
                applied.insert("ovp_v".into(), json!(((mv / 10) * 10) as f64 / 1000.0));
                notes.push(format!("OVP={v:.2}V"));
            }
            if let Some(a) = ocp {
                let ma = match amps_to_ma(a, 10.5, "ocp_a") {
                    Ok(x) => x,
                    Err(err) => return Some(err),
                };
                if let Err(e) = mgr.send_command(AxCommand::SetOcp(ma / 10)) {
                    return Some(ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 OCP {a:.2}A 失败"),
                    });
                }
                applied.insert("ocp_a".into(), json!(((ma / 10) * 10) as f64 / 1000.0));
                notes.push(format!("OCP={a:.2}A"));
            }
            if let Some(w) = opp {
                let w16 = w.min(u16::MAX as u64) as u16;
                if let Err(e) = mgr.set_opp_watts(w16) {
                    return Some(ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 OPP {w16}W 失败"),
                    });
                }
                applied.insert("opp_watts".into(), json!(w16));
                notes.push(format!("OPP={w16}W"));
            }
            if let Some(t) = otp {
                let t16 = t.min(u16::MAX as u64) as u16;
                if let Err(e) = mgr.set_otp_c(t16) {
                    return Some(ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 OTP {t16}℃ 失败"),
                    });
                }
                applied.insert("otp_c".into(), json!(t16));
                notes.push(format!("OTP={t16}℃"));
            }
            if let Some(d) = delay {
                if d > 9999 {
                    return Some(ToolOutcome::InvalidParams(
                        "delay_s 允许 0..=9999".to_string(),
                    ));
                }
                if let Err(e) = mgr.send_command(AxCommand::SetDelay(d as u16)) {
                    return Some(ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 DELAY {d}s 失败"),
                    });
                }
                applied.insert("delay_s".into(), json!(d));
                notes.push(format!("DELAY={d}s"));
            }
            if let Some(r) = rev {
                if r > 9999 {
                    return Some(ToolOutcome::InvalidParams("rev_s 允许 0..=9999".to_string()));
                }
                if let Err(e) = mgr.send_command(AxCommand::SetRev(r as u16)) {
                    return Some(ToolOutcome::ToolError {
                        message: e,
                        summary: format!("设置 REV {r}s 失败"),
                    });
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
                return Some(e);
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
                        return Some(ToolOutcome::ToolError {
                            message: format!(
                                "未找到预设 `{pid}`，请先调用 list_presets 查看可用预设 ID"
                            ),
                            summary: format!("预设 {pid} 不存在"),
                        })
                    }
                }
            } else {
                let Some(v) = arg_f64(args, "voltage_v") else {
                    return Some(ToolOutcome::InvalidParams(
                        "请提供 preset_id，或同时提供 voltage_v 和 current_a".to_string(),
                    ));
                };
                let Some(i) = arg_f64(args, "current_a") else {
                    return Some(ToolOutcome::InvalidParams("缺少 current_a 参数".to_string()));
                };
                let v_mv = match volts_to_mv(v, 30.0, "voltage_v") {
                    Ok(x) => x,
                    Err(err) => return Some(err),
                };
                let i_ma = match amps_to_ma(i, 10.1, "current_a") {
                    Ok(x) => x,
                    Err(err) => return Some(err),
                };
                let ovp_mv = match arg_f64(args, "ovp_v") {
                    Some(ov) => match volts_to_mv(ov, 30.5, "ovp_v") {
                        Ok(x) => x,
                        Err(err) => return Some(err),
                    },
                    None => v_mv.saturating_add(300).min(30500),
                };
                let ocp_ma = match arg_f64(args, "ocp_a") {
                    Some(oc) => match amps_to_ma(oc, 10.5, "ocp_a") {
                        Ok(x) => x,
                        Err(err) => return Some(err),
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
                return Some(e);
            }
            mgr.reset_energy();
            ToolOutcome::Ok {
                data: json!({ "reset": true }),
                summary: "清零电量与峰值统计".to_string(),
            }
        }

        _ => return None,
    };
    Some(outcome)
}
