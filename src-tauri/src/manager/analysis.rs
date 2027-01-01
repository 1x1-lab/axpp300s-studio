use std::collections::VecDeque;

use chrono::{DateTime, Utc};

use crate::protocol::RegulationMode;
use crate::storage::{SafetyGuardConfig, ShadowSettings};

use super::types::{
    CommDiagnostics, ConnectionStatus, MetricStats, ShortDiagnosis, TelemetryAnalysis,
    TelemetryPacket,
};

/// AX PP300S 实机在输出关闭态及刚打开输出的软启动期间（实测约 1.0~1.6s），
/// 遥测帧第 12 字节会持续上报 0x01 (CC)，直到输出电压稳定后才切回 0x00 (CV)。
pub(crate) const CC_STARTUP_SETTLE_SEC: f64 = 2.0;

/// 认定一帧遥测是否属于“真实有效的恒流限流 (CC)”而非固件软启动假 CC。
///
/// - 必须输出开启、硬件模式位为 CC，且实际电流 >= 10mA（过滤空态与 ISET=0 噪声）。
/// - 上电软启动前 2.0s 内，硬件模式位可能滞留为假 CC，此时仅当以下电学特征之一佐证时才信任 CC：
///   1. 已知影子 ISET (>=10mA) 且实测电流已达到 ISET 的 75% 以上；
///   2. 等效阻抗处于短路/低阻区间 (< 15Ω)，确保脉冲烧机与直接上电短路能第一时间触发。
/// - 超过 2.0s 后硬件软启动已结束：若实测电压仍紧贴影子 VSET (±150mV) 且电流不到影子 ISET 的一半，
///   仍视为固件假 CC；其余情况信任硬件模式位（兼容在电源面板旋钮手动调节 ISET/VSET 的场景）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn is_effective_cc(
    output_on: bool,
    mode: RegulationMode,
    voltage_mv: u16,
    current_ma: u16,
    resistance_ohm: Option<f64>,
    continuous_on_sec: f64,
    shadow_vset_mv: Option<u16>,
    shadow_iset_ma: Option<u16>,
) -> bool {
    if !output_on || mode != RegulationMode::Cc || current_ma < 10 {
        return false;
    }

    let near_iset = shadow_iset_ma
        .filter(|&iset| iset >= 10)
        .map(|iset| current_ma >= (iset.saturating_mul(75) / 100).max(10))
        .unwrap_or(false);
    let is_low_resistance = resistance_ohm.map(|r| r < 15.0).unwrap_or(false);

    if continuous_on_sec < CC_STARTUP_SETTLE_SEC {
        return near_iset || is_low_resistance;
    }

    if let (Some(vset), Some(iset)) = (shadow_vset_mv, shadow_iset_ma) {
        let voltage_at_vset = (voltage_mv as i32 - vset as i32).abs() <= 150;
        if iset >= 20 && current_ma < (iset / 2) && voltage_at_vset {
            return false;
        }
    }

    true
}

pub(crate) fn filter_telemetry_window(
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

pub(crate) fn compute_metric_stats(values: &[f64]) -> Option<MetricStats> {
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

pub(crate) fn analyze_telemetry_slice(
    samples: &[TelemetryPacket],
    total_buffered: usize,
    window_sec: f64,
    safety: &SafetyGuardConfig,
    shadow_vset_mv: Option<u16>,
    shadow_iset_ma: Option<u16>,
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
            let is_cc = is_effective_cc(
                p.output_on,
                p.mode,
                p.voltage_mv,
                p.current_ma,
                p.resistance_ohm,
                p.continuous_on_sec,
                shadow_vset_mv,
                shadow_iset_ma,
            );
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
        if r.min < safety.cleared_resistance_ohm && r.max > r.min * 3.0 && r.max - r.min > 5.0 {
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

pub(crate) fn build_short_diagnosis(
    conn: &ConnectionStatus,
    latest: Option<&TelemetryPacket>,
    safety: &SafetyGuardConfig,
    shadow: &ShadowSettings,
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
            let effective_cc = is_effective_cc(
                pkt.output_on,
                pkt.mode,
                pkt.voltage_mv,
                pkt.current_ma,
                pkt.resistance_ohm,
                pkt.continuous_on_sec,
                shadow.vset_mv,
                shadow.iset_ma,
            );
            if effective_cc {
                actions.push("当前阻抗正常但处于 CC 限流，可按需逐步提高 ISET。".to_string());
            } else {
                actions.push("供电处于稳压 (CV) 正常状态。".to_string());
            }
            (
                "normal".to_string(),
                format!("阻值正常 ({r:.1} Ω)"),
                if effective_cc {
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

pub(crate) fn format_telemetry_csv(samples: &[TelemetryPacket]) -> String {
    let start_ms = samples.first().map(|s| s.timestamp_ms).unwrap_or(0);
    let mut lines = Vec::with_capacity(samples.len() + 1);
    lines.push(
        "Time(ISO),Elapsed(s),Vout(V),Iout(A),Pout(W),R_eq(Ohm),Vin(V),Temp(C),Mode,Output"
            .to_string(),
    );
    for p in samples {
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
    lines.join("\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let analysis = analyze_telemetry_slice(&samples, 2, 10.0, &safety, Some(3300), Some(1000));
        assert_eq!(analysis.sample_count, 2);
        assert_eq!(analysis.cc_ratio_pct, 50.0);
        assert!(analysis.anomalies.iter().any(|a| a.contains("死短路")));
        assert!(analysis.anomalies.iter().any(|a| a.contains("阻抗显著波动")));
    }

    #[test]
    fn test_telemetry_analysis_ignores_soft_start_fake_cc_and_normal_load_swing() {
        let safety = SafetyGuardConfig::default();
        let samples = vec![
            TelemetryPacket {
                timestamp_ms: 1000,
                voltage_mv: 4190,
                current_ma: 10,
                power_10mw: 4,
                input_voltage_10mv: 2004,
                temp_01c: 280,
                mode: RegulationMode::Cc,
                output_on: true,
                resistance_ohm: Some(419.0),
                mah_acc: 0.0,
                mwh_acc: 0.0,
                continuous_on_sec: 1.1,
            },
            TelemetryPacket {
                timestamp_ms: 1300,
                voltage_mv: 4216,
                current_ma: 13,
                power_10mw: 5,
                input_voltage_10mv: 2004,
                temp_01c: 280,
                mode: RegulationMode::Cc,
                output_on: true,
                resistance_ohm: Some(324.3),
                mah_acc: 0.0,
                mwh_acc: 0.0,
                continuous_on_sec: 1.4,
            },
            TelemetryPacket {
                timestamp_ms: 1500,
                voltage_mv: 4300,
                current_ma: 47,
                power_10mw: 20,
                input_voltage_10mv: 2004,
                temp_01c: 280,
                mode: RegulationMode::Cv,
                output_on: true,
                resistance_ohm: Some(91.5),
                mah_acc: 0.01,
                mwh_acc: 0.04,
                continuous_on_sec: 1.6,
            },
        ];
        let analysis = analyze_telemetry_slice(&samples, 3, 10.0, &safety, Some(4300), Some(200));
        assert_eq!(analysis.cc_ratio_pct, 0.0);
        assert!(analysis.anomalies.is_empty());
    }
}
