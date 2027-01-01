use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::manager::DeviceManager;
use crate::transport::list_ports;

use super::{arg_bool, arg_f64, arg_str, arg_u64, format_telemetry_rich, ToolOutcome};
use crate::mcp::now_ms;

/// A. 只读调查与诊断工具
pub(crate) fn try_execute(
    name: &str,
    args: &Value,
    mgr: &Arc<DeviceManager>,
    stop_flag: &AtomicBool,
) -> Option<ToolOutcome> {
    let outcome = match name {
        "get_status" => {
            let snap = mgr.snapshot();
            let diag = mgr.diagnostics();
            let short_diag = mgr.diagnose_short_circuit();
            let last_age_ms = diag.last_telemetry_ms.map(|t| now_ms().saturating_sub(t));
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
            let last_age_ms = diag.last_telemetry_ms.map(|t| now_ms().saturating_sub(t));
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

        _ => return None,
    };
    Some(outcome)
}
