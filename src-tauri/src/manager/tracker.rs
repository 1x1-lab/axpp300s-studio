use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::{AppHandle, Emitter};

use crate::protocol::{RawTelemetry, RegulationMode};
use crate::storage::SafetyGuardConfig;
use crate::transport::PowerTransport;

use super::analysis::is_effective_cc;
use super::injection::ActiveInjection;
use super::io::{emit_alert, now_ms};
use super::types::{AlertKind, SharedState, TelemetryPacket, MAX_TELEMETRY_HISTORY};

/// 进入 CC 判定的连续帧数门槛（10Hz 下约 300ms）
const CC_CONFIRM_FRAMES: u32 = 3;
/// 短路解除时允许的短暂 CV 过渡帧数（覆盖故障电容刚烧开时输出电容回充的 1~2 帧过渡）
const SHORT_CLEAR_CV_GRACE_FRAMES: u32 = 5;
/// 认定本次 CC 确实经历过低阻短路的迟滞系数（例如默认解除阈值 20Ω → CC 期间最低阻值须 < 16Ω）
const SHORT_ENTRY_HYSTERESIS_RATIO: f64 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CcShortTransition {
    EnteredCc,
    ShortCleared,
}

/// 恒流限流 (CC) 与短路解除 (CC → CV) 状态机
#[derive(Debug, Default)]
pub(crate) struct CcShortStateMachine {
    consecutive_cc_frames: u32,
    was_in_cc: bool,
    cc_min_resistance_ohm: Option<f64>,
    cv_grace_frames: u32,
}

impl CcShortStateMachine {
    pub(crate) fn reset(&mut self) {
        self.consecutive_cc_frames = 0;
        self.was_in_cc = false;
        self.cc_min_resistance_ohm = None;
        self.cv_grace_frames = 0;
    }

    pub(crate) fn step(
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
pub(crate) struct TelemetryTracker {
    mah_acc: f64,
    mwh_acc: f64,
    last_telemetry_instant: Option<Instant>,
    continuous_on_since: Option<Instant>,
    cc_state: CcShortStateMachine,
    temp_warned: bool,
    vin_warned: bool,
}

impl TelemetryTracker {
    pub(crate) fn new() -> Self {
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

    pub(crate) fn reset_energy(&mut self) {
        self.mah_acc = 0.0;
        self.mwh_acc = 0.0;
    }

    pub(crate) fn reset_on_emergency_stop(&mut self) {
        self.continuous_on_since = None;
        self.cc_state.reset();
    }

    pub(crate) fn process_sample(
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

        if raw.output_on {
            self.check_cc_and_timeout(
                app,
                shared,
                transport,
                safety,
                injection,
                raw,
                resistance_ohm,
                continuous_on_sec,
            );
        }

        self.check_environment_alerts(app, shared, safety, raw);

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
        record_telemetry_packet(app, shared, packet);
    }

    #[allow(clippy::too_many_arguments)]
    fn check_cc_and_timeout(
        &mut self,
        app: &AppHandle,
        shared: &Arc<Mutex<SharedState>>,
        transport: &mut dyn PowerTransport,
        safety: &SafetyGuardConfig,
        injection: &mut ActiveInjection,
        raw: RawTelemetry,
        resistance_ohm: Option<f64>,
        continuous_on_sec: f64,
    ) {
        let (shadow_vset_mv, shadow_iset_ma) = {
            let s = shared.lock().unwrap();
            (s.config.shadow.vset_mv, s.config.shadow.iset_ma)
        };

        // CC 进入与短路解除状态机：
        // 结合上电软启动假 CC 过滤、ISET/VSET 校验以及“曾处于低阻短路”前提，
        // 避免 AX PP300S 开机 ~1.5s 软启动滞留 CC 位或普通高阻负载限流退出时误报警并自动断电。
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

    fn check_environment_alerts(
        &mut self,
        app: &AppHandle,
        shared: &Arc<Mutex<SharedState>>,
        safety: &SafetyGuardConfig,
        raw: RawTelemetry,
    ) {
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
    }
}

fn record_telemetry_packet(
    app: &AppHandle,
    shared: &Arc<Mutex<SharedState>>,
    packet: TelemetryPacket,
) {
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
                    Some(prev) if r < prev => s.diagnostics.min_resistance_ohm = Some(r),
                    None => s.diagnostics.min_resistance_ohm = Some(r),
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

#[cfg(test)]
#[path = "tracker_tests.rs"]
mod tests;
