use std::sync::Arc;

use serde_json::{json, Value};

use crate::manager::{DeviceManager, PulseConfig, RampConfig, SafetyGuardConfig};
use crate::protocol::AxCommand;
use crate::storage::McpSettings;

use super::{
    amps_to_ma, arg_bool, arg_f64, arg_u64, notify_ui, require_control, volts_to_mv, ToolOutcome,
};

/// E. 短路调试与安全护栏工具
pub(crate) fn try_execute(
    name: &str,
    args: &Value,
    settings: &McpSettings,
    mgr: &Arc<DeviceManager>,
) -> Option<ToolOutcome> {
    let outcome = match name {
        "update_safety_guard" => {
            if let Err(e) = require_control(settings, name) {
                return Some(e);
            }
            let mut cfg: SafetyGuardConfig = mgr.snapshot().safety;
            if let Some(en) = arg_bool(args, "ceiling_lock_enabled") {
                cfg.ceiling_lock_enabled = en;
            }
            if let Some(mv_v) = arg_f64(args, "max_voltage_v") {
                cfg.max_voltage_mv = match volts_to_mv(mv_v, 30.0, "max_voltage_v") {
                    Ok(v) => v.max(100),
                    Err(err) => return Some(err),
                };
            }
            if let Some(ma_a) = arg_f64(args, "max_current_a") {
                cfg.max_current_ma = match amps_to_ma(ma_a, 10.1, "max_current_a") {
                    Ok(v) => v.max(50),
                    Err(err) => return Some(err),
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
                    return Some(ToolOutcome::InvalidParams(
                        "cleared_resistance_ohm 须在 1.0 ~ 1000.0 Ω".to_string(),
                    ));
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
                return Some(e);
            }
            let Some(max_v) = arg_f64(args, "max_voltage_v") else {
                return Some(ToolOutcome::InvalidParams(
                    "缺少 max_voltage_v 参数（如 0.8 / 1.2 / 1.8 / 3.3 / 5.0 / 12.0）".to_string(),
                ));
            };
            let max_mv = match volts_to_mv(max_v, 30.0, "max_voltage_v") {
                Ok(v) => v.max(100),
                Err(err) => return Some(err),
            };
            let mut cfg = mgr.snapshot().safety;
            cfg.ceiling_lock_enabled = true;
            cfg.max_voltage_mv = max_mv;
            if let Some(max_i) = arg_f64(args, "max_current_a") {
                cfg.max_current_ma = match amps_to_ma(max_i, 10.1, "max_current_a") {
                    Ok(v) => v.max(50),
                    Err(err) => return Some(err),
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
                return Some(e);
            }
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
                return Some(e);
            }
            let Some(v) = arg_f64(args, "voltage_v") else {
                return Some(ToolOutcome::InvalidParams("缺少 voltage_v 参数".to_string()));
            };
            let Some(start_a) = arg_f64(args, "start_a") else {
                return Some(ToolOutcome::InvalidParams("缺少 start_a 参数".to_string()));
            };
            let Some(end_a) = arg_f64(args, "end_a") else {
                return Some(ToolOutcome::InvalidParams("缺少 end_a 参数".to_string()));
            };
            let voltage_mv = match volts_to_mv(v, 30.0, "voltage_v") {
                Ok(x) => x,
                Err(err) => return Some(err),
            };
            let start_ma = match amps_to_ma(start_a, 10.1, "start_a") {
                Ok(x) => x,
                Err(err) => return Some(err),
            };
            let end_ma = match amps_to_ma(end_a, 10.1, "end_a") {
                Ok(x) => x,
                Err(err) => return Some(err),
            };
            if end_ma < start_ma {
                return Some(ToolOutcome::InvalidParams(
                    "end_a 须大于等于 start_a".to_string(),
                ));
            }
            let step_a = arg_f64(args, "step_a").unwrap_or(0.2);
            let step_ma = match amps_to_ma(step_a, 10.1, "step_a") {
                Ok(x) => x.max(10),
                Err(err) => return Some(err),
            };
            let interval_ms = arg_u64(args, "interval_ms")
                .unwrap_or(1500)
                .clamp(300, 30000);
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
                    return Some(e);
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

        _ => return None,
    };
    Some(outcome)
}
