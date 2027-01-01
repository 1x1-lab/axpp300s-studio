use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::AppHandle;

use crate::protocol::AxCommand;
use crate::storage::SafetyGuardConfig;
use crate::transport::PowerTransport;

use super::safety::validate_safety_for_command;
use super::types::{
    AlertKind, InjectionMode, InjectionStatus, PulseConfig, RampConfig, SharedState,
};
use super::worker::{
    emit_alert, publish_injection, send_write_with_ack, update_shadow_after_cmd,
};

pub(crate) enum ActiveInjection {
    None,
    Pulse {
        cfg: PulseConfig,
        current_cycle: u32,
        phase_on: bool,
        phase_started: Instant,
    },
    Ramp {
        cfg: RampConfig,
        current_ma: u16,
        last_step: Instant,
    },
}

impl ActiveInjection {
    pub(crate) fn is_continuous_mode(&self) -> bool {
        matches!(self, ActiveInjection::None | ActiveInjection::Ramp { .. })
    }

    pub(crate) fn start_pulse(
        &mut self,
        app: &AppHandle,
        shared: &Arc<Mutex<SharedState>>,
        transport: &mut dyn PowerTransport,
        cfg: PulseConfig,
    ) -> Result<(), String> {
        let ovp_mv = cfg.voltage_mv.saturating_add(300).min(30500);
        send_write_with_ack(app, shared, transport, &AxCommand::SetOvp(ovp_mv / 10))?;
        send_write_with_ack(
            app,
            shared,
            transport,
            &AxCommand::SetVoltage(cfg.voltage_mv / 10),
        )?;
        send_write_with_ack(
            app,
            shared,
            transport,
            &AxCommand::SetCurrent(cfg.current_ma / 10),
        )?;
        send_write_with_ack(app, shared, transport, &AxCommand::SetOutput(true))?;
        update_shadow_after_cmd(app, shared, &AxCommand::SetVoltage(cfg.voltage_mv / 10));
        update_shadow_after_cmd(app, shared, &AxCommand::SetCurrent(cfg.current_ma / 10));

        let status = InjectionStatus {
            mode: InjectionMode::Pulse,
            running: true,
            phase_on: true,
            current_cycle: 1,
            max_cycles: cfg.max_cycles,
            current_step_ma: cfg.current_ma,
            target_ma: cfg.current_ma,
            detail: format!("脉冲注入中：ON {}ms / OFF {}ms", cfg.on_ms, cfg.off_ms),
        };
        publish_injection(app, shared, status);
        *self = ActiveInjection::Pulse {
            cfg,
            current_cycle: 1,
            phase_on: true,
            phase_started: Instant::now(),
        };
        Ok(())
    }

    pub(crate) fn start_ramp(
        &mut self,
        app: &AppHandle,
        shared: &Arc<Mutex<SharedState>>,
        transport: &mut dyn PowerTransport,
        cfg: RampConfig,
    ) -> Result<(), String> {
        let ovp_mv = cfg.voltage_mv.saturating_add(300).min(30500);
        send_write_with_ack(app, shared, transport, &AxCommand::SetOvp(ovp_mv / 10))?;
        send_write_with_ack(
            app,
            shared,
            transport,
            &AxCommand::SetVoltage(cfg.voltage_mv / 10),
        )?;
        send_write_with_ack(
            app,
            shared,
            transport,
            &AxCommand::SetCurrent(cfg.start_ma / 10),
        )?;
        send_write_with_ack(app, shared, transport, &AxCommand::SetOutput(true))?;
        update_shadow_after_cmd(app, shared, &AxCommand::SetVoltage(cfg.voltage_mv / 10));
        update_shadow_after_cmd(app, shared, &AxCommand::SetCurrent(cfg.start_ma / 10));

        let status = InjectionStatus {
            mode: InjectionMode::Ramp,
            running: true,
            phase_on: true,
            current_cycle: 0,
            max_cycles: 0,
            current_step_ma: cfg.start_ma,
            target_ma: cfg.end_ma,
            detail: format!(
                "自动缓升中：{:.2}A → {:.2}A",
                cfg.start_ma as f64 / 1000.0,
                cfg.end_ma as f64 / 1000.0
            ),
        };
        publish_injection(app, shared, status);
        *self = ActiveInjection::Ramp {
            current_ma: cfg.start_ma,
            cfg,
            last_step: Instant::now(),
        };
        Ok(())
    }

    pub(crate) fn stop(
        &mut self,
        app: &AppHandle,
        shared: &Arc<Mutex<SharedState>>,
        transport: &mut dyn PowerTransport,
        turn_off: bool,
    ) {
        *self = ActiveInjection::None;
        publish_injection(app, shared, InjectionStatus::default());
        if turn_off {
            let _ = send_write_with_ack(app, shared, transport, &AxCommand::SetOutput(false));
        }
    }

    /// 推进一次脉冲烧机 / 自动缓升状态机
    pub(crate) fn tick(
        &mut self,
        app: &AppHandle,
        shared: &Arc<Mutex<SharedState>>,
        transport: &mut dyn PowerTransport,
        safety: &SafetyGuardConfig,
    ) {
        match self {
            ActiveInjection::Pulse {
                cfg,
                current_cycle,
                phase_on,
                phase_started,
            } => {
                let elapsed_ms = phase_started.elapsed().as_millis() as u64;
                if *phase_on && elapsed_ms >= cfg.on_ms {
                    let _ =
                        send_write_with_ack(app, shared, transport, &AxCommand::SetOutput(false));
                    *phase_on = false;
                    *phase_started = Instant::now();
                    if cfg.max_cycles > 0 && *current_cycle >= cfg.max_cycles {
                        let done_cycles = *current_cycle;
                        *self = ActiveInjection::None;
                        publish_injection(app, shared, InjectionStatus::default());
                        emit_alert(
                            app,
                            shared,
                            AlertKind::Info,
                            "脉冲烧机完成",
                            format!("已完成设定的 {done_cycles} 个脉冲周期，输出已自动关闭。"),
                        );
                    } else {
                        publish_injection(
                            app,
                            shared,
                            InjectionStatus {
                                mode: InjectionMode::Pulse,
                                running: true,
                                phase_on: false,
                                current_cycle: *current_cycle,
                                max_cycles: cfg.max_cycles,
                                current_step_ma: cfg.current_ma,
                                target_ma: cfg.current_ma,
                                detail: format!("脉冲休止冷却中 (第 {} 轮)", *current_cycle),
                            },
                        );
                    }
                } else if !*phase_on && elapsed_ms >= cfg.off_ms {
                    *current_cycle += 1;
                    let _ =
                        send_write_with_ack(app, shared, transport, &AxCommand::SetOutput(true));
                    *phase_on = true;
                    *phase_started = Instant::now();
                    publish_injection(
                        app,
                        shared,
                        InjectionStatus {
                            mode: InjectionMode::Pulse,
                            running: true,
                            phase_on: true,
                            current_cycle: *current_cycle,
                            max_cycles: cfg.max_cycles,
                            current_step_ma: cfg.current_ma,
                            target_ma: cfg.current_ma,
                            detail: format!("脉冲导通注入中 (第 {} 轮)", *current_cycle),
                        },
                    );
                }
            }
            ActiveInjection::Ramp {
                cfg,
                current_ma,
                last_step,
            } => {
                if (last_step.elapsed().as_millis() as u64) < cfg.interval_ms {
                    return;
                }
                let latest_power_mw = shared
                    .lock()
                    .unwrap()
                    .latest_telemetry
                    .as_ref()
                    .map(|t| (t.power_10mw as u32) * 10)
                    .unwrap_or(0);

                if let Some(target_p) = cfg.stop_at_power_mw {
                    if latest_power_mw >= target_p {
                        let reached = *current_ma;
                        *self = ActiveInjection::None;
                        publish_injection(app, shared, InjectionStatus::default());
                        emit_alert(
                            app,
                            shared,
                            AlertKind::Info,
                            "缓升达到目标热功率",
                            format!(
                                "当前已达 {:.2}W（限流 {:.2}A），已保持输出便于热成像观察。",
                                latest_power_mw as f64 / 1000.0,
                                reached as f64 / 1000.0
                            ),
                        );
                        return;
                    }
                }

                if *current_ma >= cfg.end_ma {
                    let reached = *current_ma;
                    *self = ActiveInjection::None;
                    publish_injection(app, shared, InjectionStatus::default());
                    emit_alert(
                        app,
                        shared,
                        AlertKind::Info,
                        "缓升达到目标电流",
                        format!(
                            "已到达设定目标电流 {:.2}A 并保持输出。",
                            reached as f64 / 1000.0
                        ),
                    );
                    return;
                }

                let next_ma = current_ma.saturating_add(cfg.step_ma).min(cfg.end_ma);
                let cmd = AxCommand::SetCurrent(next_ma / 10);
                if validate_safety_for_command(safety, &cmd).is_ok() {
                    if send_write_with_ack(app, shared, transport, &cmd).is_ok() {
                        update_shadow_after_cmd(app, shared, &cmd);
                        *current_ma = next_ma;
                        *last_step = Instant::now();
                        publish_injection(
                            app,
                            shared,
                            InjectionStatus {
                                mode: InjectionMode::Ramp,
                                running: true,
                                phase_on: true,
                                current_cycle: 0,
                                max_cycles: 0,
                                current_step_ma: next_ma,
                                target_ma: cfg.end_ma,
                                detail: format!(
                                    "缓升步进：{:.2}A / {:.2}A",
                                    next_ma as f64 / 1000.0,
                                    cfg.end_ma as f64 / 1000.0
                                ),
                            },
                        );
                    }
                } else {
                    *self = ActiveInjection::None;
                    publish_injection(app, shared, InjectionStatus::default());
                }
            }
            ActiveInjection::None => {}
        }
    }
}
