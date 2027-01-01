use crate::protocol::{AxCommand, FRAME_HEAD, FRAME_TAIL, TX_FRAME_LEN};
use crate::storage::SafetyGuardConfig;

use super::types::{PulseConfig, RampConfig};

pub(crate) fn validate_safety_for_command(
    safety: &SafetyGuardConfig,
    cmd: &AxCommand,
) -> Result<(), String> {
    if !safety.ceiling_lock_enabled {
        return Ok(());
    }
    match *cmd {
        AxCommand::SetVoltage(v_10mv) => {
            let mv = v_10mv.saturating_mul(10);
            if mv > safety.max_voltage_mv {
                return Err(format!(
                    "安全电压锁已生效：目标 {:.2}V 超过上限 {:.2}V，Rust 后端已拒绝下发！",
                    mv as f64 / 1000.0,
                    safety.max_voltage_mv as f64 / 1000.0
                ));
            }
        }
        AxCommand::SetCurrent(i_10ma) => {
            let ma = i_10ma.saturating_mul(10);
            if ma > safety.max_current_ma {
                return Err(format!(
                    "安全电流锁已生效：目标 {:.2}A 超过上限 {:.2}A，Rust 后端已拒绝下发！",
                    ma as f64 / 1000.0,
                    safety.max_current_ma as f64 / 1000.0
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

pub(crate) fn validate_safety_for_raw_hex(
    safety: &SafetyGuardConfig,
    bytes: &[u8],
) -> Result<(), String> {
    if !safety.ceiling_lock_enabled {
        return Ok(());
    }
    if bytes.len() == TX_FRAME_LEN && bytes[0] == FRAME_HEAD && bytes[5] == FRAME_TAIL {
        let val = u16::from_le_bytes([bytes[2], bytes[3]]);
        match bytes[1] {
            0x00 => validate_safety_for_command(safety, &AxCommand::SetVoltage(val))?,
            0x01 => validate_safety_for_command(safety, &AxCommand::SetCurrent(val))?,
            _ => {}
        }
    }
    Ok(())
}

pub(crate) fn validate_pulse_safety(
    safety: &SafetyGuardConfig,
    cfg: &PulseConfig,
) -> Result<(), String> {
    if !safety.ceiling_lock_enabled {
        return Ok(());
    }
    if cfg.voltage_mv > safety.max_voltage_mv {
        return Err(format!(
            "脉冲电压 {:.2}V 超过安全天花板 {:.2}V，已拦截！",
            cfg.voltage_mv as f64 / 1000.0,
            safety.max_voltage_mv as f64 / 1000.0
        ));
    }
    if cfg.current_ma > safety.max_current_ma {
        return Err(format!(
            "脉冲电流 {:.2}A 超过安全电流上限 {:.2}A，已拦截！",
            cfg.current_ma as f64 / 1000.0,
            safety.max_current_ma as f64 / 1000.0
        ));
    }
    Ok(())
}

pub(crate) fn validate_ramp_safety(
    safety: &SafetyGuardConfig,
    cfg: &RampConfig,
) -> Result<(), String> {
    if !safety.ceiling_lock_enabled {
        return Ok(());
    }
    if cfg.voltage_mv > safety.max_voltage_mv {
        return Err(format!(
            "缓升电压 {:.2}V 超过安全天花板 {:.2}V，已拦截！",
            cfg.voltage_mv as f64 / 1000.0,
            safety.max_voltage_mv as f64 / 1000.0
        ));
    }
    if cfg.end_ma > safety.max_current_ma {
        return Err(format!(
            "缓升目标电流 {:.2}A 超过安全上限 {:.2}A，已拦截！",
            cfg.end_ma as f64 / 1000.0,
            safety.max_current_ma as f64 / 1000.0
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_safety_ceiling_blocks_overvoltage_and_overcurrent() {
        let guard = SafetyGuardConfig {
            ceiling_lock_enabled: true,
            max_voltage_mv: 3300,
            max_current_ma: 2000,
            ..SafetyGuardConfig::default()
        };
        assert!(validate_safety_for_command(&guard, &AxCommand::SetVoltage(330)).is_ok());
        assert!(validate_safety_for_command(&guard, &AxCommand::SetVoltage(331)).is_err());
        assert!(validate_safety_for_command(&guard, &AxCommand::SetCurrent(200)).is_ok());
        assert!(validate_safety_for_command(&guard, &AxCommand::SetCurrent(201)).is_err());
        // 关闭输出始终放行
        assert!(validate_safety_for_command(&guard, &AxCommand::SetOutput(false)).is_ok());

        // 原始 Hex 帧同样受安全天花板拦截
        let safe_raw = AxCommand::SetVoltage(330).encode().unwrap();
        let over_raw = AxCommand::SetVoltage(500).encode().unwrap();
        assert!(validate_safety_for_raw_hex(&guard, &safe_raw).is_ok());
        assert!(validate_safety_for_raw_hex(&guard, &over_raw).is_err());
    }
}
