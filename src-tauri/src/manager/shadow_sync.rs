use tauri::Emitter;

use crate::protocol::{opp_watts_to_raw, otp_c_to_raw, AxCommand};
use crate::storage::{save_config, HwPresetGroup, LocalPreset, ShadowSettings};

use super::types::{HwGuardPatch, ShadowOverrideOptions, ShadowOverrideResult};
use super::DeviceManager;

/// 已校验且按协议步进对齐后的硬件护栏与定时参数集合
struct NormalizedHwGuard {
    ovp_mv: Option<u16>,
    ocp_ma: Option<u16>,
    opp_watts: Option<u16>,
    otp_c: Option<u16>,
    delay_s: Option<u16>,
    rev_s: Option<u16>,
}

impl NormalizedHwGuard {
    fn from_patch(patch: &HwGuardPatch) -> Result<Self, String> {
        if let Some(ovp) = patch.ovp_mv {
            if ovp > 30500 {
                return Err(format!(
                    "OVP 超出协议范围 (0~30.50V): {:.2}V",
                    ovp as f64 / 1000.0
                ));
            }
        }
        if let Some(ocp) = patch.ocp_ma {
            if ocp > 10500 {
                return Err(format!(
                    "OCP 超出协议范围 (0~10.50A): {:.2}A",
                    ocp as f64 / 1000.0
                ));
            }
        }
        let opp_watts = match patch.opp_watts {
            Some(opp) => Some(opp_watts_to_raw(opp).map_err(|e| e.to_string())? * 10 + 10),
            None => None,
        };
        let otp_c = match patch.otp_c {
            Some(otp) => Some(otp_c_to_raw(otp).map_err(|e| e.to_string())? * 10),
            None => None,
        };
        if let Some(delay) = patch.delay_s {
            if delay > 9999 {
                return Err(format!("DELAY 超出协议范围 (0~9999s): {delay}s"));
            }
        }
        if let Some(rev) = patch.rev_s {
            if rev > 9999 {
                return Err(format!("REV 超出协议范围 (0~9999s): {rev}s"));
            }
        }

        Ok(Self {
            ovp_mv: patch.ovp_mv.map(|v| (v / 10) * 10),
            ocp_ma: patch.ocp_ma.map(|v| (v / 10) * 10),
            opp_watts,
            otp_c,
            delay_s: patch.delay_s,
            rev_s: patch.rev_s,
        })
    }

    fn from_shadow(sh: &ShadowSettings) -> Self {
        Self {
            ovp_mv: sh.ovp_mv.map(|v| (v / 10) * 10),
            ocp_ma: sh.ocp_ma.map(|v| (v / 10) * 10),
            opp_watts: sh.opp_watts,
            otp_c: sh.otp_c,
            delay_s: sh.delay_s,
            rev_s: sh.rev_s,
        }
    }

    fn apply_to_shadow(&self, sh: &mut ShadowSettings) -> Vec<String> {
        let mut saved = Vec::new();
        if let Some(v) = self.ovp_mv {
            sh.ovp_mv = Some(v);
            saved.push(format!("OVP={:.2}V", v as f64 / 1000.0));
        }
        if let Some(v) = self.ocp_ma {
            sh.ocp_ma = Some(v);
            saved.push(format!("OCP={:.2}A", v as f64 / 1000.0));
        }
        if let Some(v) = self.opp_watts {
            sh.opp_watts = Some(v);
            saved.push(format!("OPP={v}W"));
        }
        if let Some(v) = self.otp_c {
            sh.otp_c = Some(v);
            saved.push(format!("OTP={v}℃"));
        }
        if let Some(v) = self.delay_s {
            sh.delay_s = Some(v);
            saved.push(format!("DELAY={v}s"));
        }
        if let Some(v) = self.rev_s {
            sh.rev_s = Some(v);
            saved.push(format!("REV={v}s"));
        }
        saved
    }
}

impl DeviceManager {
    pub fn write_hw_preset_group(&self, group: HwPresetGroup) -> Result<ShadowSettings, String> {
        let g = group.group;
        self.send_command(AxCommand::SetListVoltage {
            group: g,
            value_10mv: group.voltage_mv / 10,
        })?;
        self.send_command(AxCommand::SetListCurrent {
            group: g,
            value_10ma: group.current_ma / 10,
        })?;
        self.send_command(AxCommand::SetListOvp {
            group: g,
            value_10mv: group.ovp_mv / 10,
        })?;
        self.send_command(AxCommand::SetListOcp {
            group: g,
            value_10ma: group.ocp_ma / 10,
        })?;
        self.send_command(AxCommand::SetListCutoffCurrent {
            group: g,
            value_10ma: group.cutoff_current_ma / 10,
        })?;
        self.send_command(AxCommand::SetListCutoffTime {
            group: g,
            value: group.cutoff_time_value,
            unit: group.cutoff_time_unit,
        })?;

        let shadow = {
            let mut s = self.shared.lock().unwrap();
            if let Some(slot) = s.config.shadow.hw_groups.iter_mut().find(|x| x.group == g) {
                *slot = group;
            }
            let _ = save_config(&self.app, &s.config);
            s.config.shadow.clone()
        };
        let _ = self.app.emit("shadow-state", &shadow);
        Ok(shadow)
    }

    pub fn apply_quick_preset(&self, preset: LocalPreset) -> Result<(), String> {
        // 安全顺序：先拉高/同步 OVP、OCP，再下发 ISET，最后设置 VSET，防止切换瞬间误触发或过冲
        self.send_command(AxCommand::SetOvp(preset.ovp_mv / 10))?;
        self.send_command(AxCommand::SetOcp(preset.ocp_ma / 10))?;
        self.send_command(AxCommand::SetCurrent(preset.current_ma / 10))?;
        self.send_command(AxCommand::SetVoltage(preset.voltage_mv / 10))?;
        Ok(())
    }

    fn push_hw_guard_fields(
        &self,
        guard: &NormalizedHwGuard,
        applied: &mut Vec<String>,
        failed: &mut Vec<String>,
    ) {
        let mut try_push = |label: String, res: Result<(), String>| match res {
            Ok(()) => applied.push(label),
            Err(e) => failed.push(format!("{label} ({e})")),
        };

        if let Some(v) = guard.ovp_mv {
            try_push(
                format!("OVP={:.2}V", v as f64 / 1000.0),
                self.send_command(AxCommand::SetOvp(v / 10)),
            );
        }
        if let Some(v) = guard.ocp_ma {
            try_push(
                format!("OCP={:.2}A", v as f64 / 1000.0),
                self.send_command(AxCommand::SetOcp(v / 10)),
            );
        }
        if let Some(v) = guard.opp_watts {
            try_push(format!("OPP={v}W"), self.set_opp_watts(v));
        }
        if let Some(v) = guard.otp_c {
            try_push(format!("OTP={v}℃"), self.set_otp_c(v));
        }
        if let Some(v) = guard.delay_s {
            try_push(
                format!("DELAY={v}s"),
                self.send_command(AxCommand::SetDelay(v)),
            );
        }
        if let Some(v) = guard.rev_s {
            try_push(format!("REV={v}s"), self.send_command(AxCommand::SetRev(v)));
        }
    }

    /// 保存硬件护栏与定时参数（OVP/OCP/OPP/OTP/DELAY/REV）到本地影子配置；
    /// 若 push_to_device 为 true 且设备已连接，则立即按安全顺序下发至电源本机。
    pub fn save_and_sync_hw_guard(
        &self,
        patch: HwGuardPatch,
    ) -> Result<ShadowOverrideResult, String> {
        let guard = NormalizedHwGuard::from_patch(&patch)?;

        let (saved, connected, shadow_after) = {
            let mut s = self.shared.lock().unwrap();
            let saved = guard.apply_to_shadow(&mut s.config.shadow);
            if saved.is_empty() {
                return Err("未提供任何需要保存的硬件护栏参数".to_string());
            }
            save_config(&self.app, &s.config)?;
            (saved, s.connection.connected, s.config.shadow.clone())
        };
        let _ = self.app.emit("shadow-state", &shadow_after);

        let mut applied = Vec::new();
        let mut failed = Vec::new();
        if patch.push_to_device && connected {
            self.push_hw_guard_fields(&guard, &mut applied, &mut failed);
        }

        Ok(ShadowOverrideResult {
            saved,
            applied,
            failed,
        })
    }

    /// 将当前上位机保存的影子配置（硬件护栏 + 电压/电流设定）按安全顺序覆盖下发至电源（绝不自动开启输出）
    pub fn override_device_with_shadow(
        &self,
        options: ShadowOverrideOptions,
    ) -> Result<ShadowOverrideResult, String> {
        let (connected, sh) = {
            let s = self.shared.lock().unwrap();
            (s.connection.connected, s.config.shadow.clone())
        };
        if !connected {
            return Err("尚未连接电源设备".to_string());
        }

        let mut applied = Vec::new();
        let mut failed = Vec::new();

        if options.include_hw_guard {
            let guard = NormalizedHwGuard::from_shadow(&sh);
            self.push_hw_guard_fields(&guard, &mut applied, &mut failed);
        }

        if options.include_setpoints {
            if let Some(iset) = sh.iset_ma {
                let label = format!("ISET={:.2}A", iset as f64 / 1000.0);
                match self.send_command(AxCommand::SetCurrent(iset / 10)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
            if let Some(vset) = sh.vset_mv {
                let label = format!("VSET={:.2}V", vset as f64 / 1000.0);
                match self.send_command(AxCommand::SetVoltage(vset / 10)) {
                    Ok(()) => applied.push(label),
                    Err(e) => failed.push(format!("{label} ({e})")),
                }
            }
        }

        if applied.is_empty() && failed.is_empty() {
            return Err("当前所选范围内尚无已保存的参数配置可覆盖下发".to_string());
        }

        Ok(ShadowOverrideResult {
            saved: Vec::new(),
            applied,
            failed,
        })
    }

    pub fn set_opp_watts(&self, watts: u16) -> Result<(), String> {
        let raw = opp_watts_to_raw(watts).map_err(|e| e.to_string())?;
        self.send_command(AxCommand::SetOppRaw(raw))
    }

    pub fn set_otp_c(&self, temp_c: u16) -> Result<(), String> {
        let raw = otp_c_to_raw(temp_c).map_err(|e| e.to_string())?;
        self.send_command(AxCommand::SetOtpRaw(raw))
    }
}
