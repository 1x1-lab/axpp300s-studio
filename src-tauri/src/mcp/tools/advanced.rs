use std::sync::Arc;

use serde_json::{json, Value};
use tauri::AppHandle;

use crate::manager::{DeviceManager, UiActionEvent};
use crate::mock_device::{MockLoadProfile, MockScenarioUpdate};
use crate::protocol::{AxCommand, CutoffTimeUnit};
use crate::storage::{HwPresetGroup, McpSettings};

use super::{
    amps_to_ma, arg_bool, arg_f64, arg_str, arg_u64, notify_ui, parse_hex_string, require_control,
    volts_to_mv, ToolOutcome,
};

/// F/G. 中文界面 5 组本机预设、原始 Hex 帧、仿真场景与上位机 UI 控制
pub(crate) fn try_execute(
    name: &str,
    args: &Value,
    settings: &McpSettings,
    app: &AppHandle,
    mgr: &Arc<DeviceManager>,
) -> Option<ToolOutcome> {
    let outcome = match name {
        // ==================== F. 中文界面 5 组本机预设 ====================
        "select_hw_preset_group" => {
            if let Err(e) = require_control(settings, name) {
                return Some(e);
            }
            let Some(group) = arg_u64(args, "group") else {
                return Some(ToolOutcome::InvalidParams(
                    "缺少 group 参数 (0..=4)".to_string(),
                ));
            };
            if group > 4 {
                return Some(ToolOutcome::InvalidParams("group 允许 0..=4".to_string()));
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
                return Some(e);
            }
            let Some(group) = arg_u64(args, "group").filter(|g| *g <= 4) else {
                return Some(ToolOutcome::InvalidParams(
                    "缺少合法的 group 参数 (0..=4)".to_string(),
                ));
            };
            let Some(v) = arg_f64(args, "voltage_v") else {
                return Some(ToolOutcome::InvalidParams("缺少 voltage_v 参数".to_string()));
            };
            let Some(i) = arg_f64(args, "current_a") else {
                return Some(ToolOutcome::InvalidParams("缺少 current_a 参数".to_string()));
            };
            let voltage_mv = match volts_to_mv(v, 30.0, "voltage_v") {
                Ok(x) => x,
                Err(err) => return Some(err),
            };
            let current_ma = match amps_to_ma(i, 10.1, "current_a") {
                Ok(x) => x,
                Err(err) => return Some(err),
            };
            let ovp_mv = match arg_f64(args, "ovp_v") {
                Some(ov) => match volts_to_mv(ov, 30.5, "ovp_v") {
                    Ok(x) => x,
                    Err(err) => return Some(err),
                },
                None => voltage_mv.saturating_add(300).min(30500),
            };
            let ocp_ma = match arg_f64(args, "ocp_a") {
                Some(oc) => match amps_to_ma(oc, 10.5, "ocp_a") {
                    Ok(x) => x,
                    Err(err) => return Some(err),
                },
                None => current_ma.saturating_add(250).min(10500),
            };
            let cutoff_current_ma = match arg_f64(args, "cutoff_current_a") {
                Some(ca) => match amps_to_ma(ca, 10.0, "cutoff_current_a") {
                    Ok(x) => x,
                    Err(err) => return Some(err),
                },
                None => 0,
            };
            let unit = match arg_str(args, "cutoff_time_unit").unwrap_or("minutes") {
                "seconds" => CutoffTimeUnit::Seconds,
                "minutes" => CutoffTimeUnit::Minutes,
                "hours" => CutoffTimeUnit::Hours,
                other => {
                    return Some(ToolOutcome::InvalidParams(format!(
                        "无效 cutoff_time_unit `{other}`，允许 seconds / minutes / hours"
                    )))
                }
            };
            let max_tv = if unit == CutoffTimeUnit::Hours { 99 } else { 60 };
            let cutoff_time_value =
                arg_u64(args, "cutoff_time_value").unwrap_or(0).min(max_tv) as u8;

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
                return Some(e);
            }
            if !settings.allow_raw_hex {
                return Some(ToolOutcome::ToolError {
                    message: "当前未开启「允许发送原始 Hex 帧」权限。请在软件「设置 → MCP AI 服务」中勾选允许后再试。".to_string(),
                    summary: "原始 Hex 权限未开启".to_string(),
                });
            }
            let Some(hex_str) = arg_str(args, "hex") else {
                return Some(ToolOutcome::InvalidParams(
                    "缺少 hex 参数（如 \"A5 FF 00 00 FF 5A\"）".to_string(),
                ));
            };
            let bytes = match parse_hex_string(hex_str) {
                Ok(b) => b,
                Err(e) => return Some(ToolOutcome::InvalidParams(e)),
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
                return Some(e);
            }
            if !mgr.snapshot().connection.is_mock {
                return Some(ToolOutcome::ToolError {
                    message: "当前未处于模拟电源模式，请先调用 connect_mock。".to_string(),
                    summary: "非模拟电源模式".to_string(),
                });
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
                    return Some(ToolOutcome::InvalidParams(format!(
                        "无效 profile_kind `{other}`，允许 open_circuit / normal_board / dead_short / intermittent_short"
                    )))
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
                return Some(e);
            }
            let tab = arg_str(args, "tab").map(|s| s.to_string());
            if let Some(ref t) = tab {
                if !matches!(t.as_str(), "dashboard" | "short" | "hw_presets" | "settings") {
                    return Some(ToolOutcome::InvalidParams(
                        "tab 仅支持 dashboard / short / hw_presets / settings".to_string(),
                    ));
                }
            }
            let drawer_open = match arg_str(args, "drawer") {
                Some("open") => Some(true),
                Some("close") => Some(false),
                Some(other) => {
                    return Some(ToolOutcome::InvalidParams(format!(
                        "drawer 仅支持 open / close，当前为 {other}"
                    )))
                }
                None => None,
            };
            let drawer_tab = arg_str(args, "drawer_tab").map(|s| s.to_string());
            if let Some(ref dt) = drawer_tab {
                if !matches!(dt.as_str(), "hex" | "events" | "sim" | "mcp") {
                    return Some(ToolOutcome::InvalidParams(
                        "drawer_tab 仅支持 hex / events / sim / mcp".to_string(),
                    ));
                }
            }
            let mut mini_hud_result: Option<bool> = None;
            if let Some(hud_cmd) = arg_str(args, "mini_hud") {
                let target = match hud_cmd {
                    "open" => Some(true),
                    "close" => Some(false),
                    "toggle" => None,
                    other => {
                        return Some(ToolOutcome::InvalidParams(format!(
                            "mini_hud 仅支持 open / close / toggle，当前为 {other}"
                        )))
                    }
                };
                match crate::set_mini_hud_visible(app, target) {
                    Ok(visible) => mini_hud_result = Some(visible),
                    Err(e) => {
                        return Some(ToolOutcome::ToolError {
                            message: e,
                            summary: "控制迷你悬浮窗失败".to_string(),
                        })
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

        _ => return None,
    };
    Some(outcome)
}
