use crate::mock_device::{MockLoadProfile, MockScenarioUpdate, MockTransport};
use crate::protocol::{AxCommand, RawTelemetry, RegulationMode, ACK_BYTE};
use crate::storage::SafetyGuardConfig;
use crate::transport::PowerTransport;

use super::{CcShortStateMachine, CcShortTransition};

#[test]
fn test_mock_dead_short_then_cleared_transition() {
    let mut mock = MockTransport::new();
    mock.update_mock(MockScenarioUpdate {
        profile: Some(MockLoadProfile::DeadShort {
            resistance_ohm: 0.5,
        }),
        trigger_short_cleared: None,
        input_voltage_v: None,
    });

    let mut buf = [0u8; 64];
    mock.write_all(&AxCommand::SetVoltage(330).encode().unwrap())
        .unwrap();
    assert_eq!(mock.read_available(&mut buf).unwrap(), 1);
    assert_eq!(buf[0], ACK_BYTE);

    mock.write_all(&AxCommand::SetCurrent(100).encode().unwrap())
        .unwrap();
    assert_eq!(mock.read_available(&mut buf).unwrap(), 1);

    mock.write_all(&AxCommand::SetOutput(true).encode().unwrap())
        .unwrap();
    assert_eq!(mock.read_available(&mut buf).unwrap(), 1);

    mock.write_all(&AxCommand::Query.encode().unwrap()).unwrap();
    let n = mock.read_available(&mut buf).unwrap();
    assert_eq!(n, 15);
    let t_short = RawTelemetry::decode(&buf[..n]).unwrap();
    assert!(t_short.output_on);
    assert_eq!(t_short.mode, RegulationMode::Cc);
    assert!((t_short.voltage_mv as i32 - 500).abs() <= 10);
    assert!((t_short.current_ma as i32 - 1000).abs() <= 10);

    mock.update_mock(MockScenarioUpdate {
        profile: None,
        trigger_short_cleared: Some(true),
        input_voltage_v: None,
    });
    mock.write_all(&AxCommand::Query.encode().unwrap()).unwrap();
    let n2 = mock.read_available(&mut buf).unwrap();
    let t_clear = RawTelemetry::decode(&buf[..n2]).unwrap();
    assert_eq!(t_clear.mode, RegulationMode::Cv);
    assert!((t_clear.voltage_mv as i32 - 3300).abs() <= 10);
    assert!(t_clear.current_ma < 100);
}

fn sample(output_on: bool, mode: RegulationMode, voltage_mv: u16, current_ma: u16) -> RawTelemetry {
    RawTelemetry {
        voltage_mv,
        current_ma,
        power_10mw: ((voltage_mv as u32 * current_ma as u32) / 10_000) as u16,
        input_voltage_10mv: 2004,
        temp_01c: 280,
        mode,
        output_on,
    }
}

fn resistance_of(raw: RawTelemetry) -> Option<f64> {
    if raw.output_on && raw.current_ma >= 5 {
        Some(raw.voltage_mv as f64 / raw.current_ma as f64)
    } else {
        None
    }
}

#[test]
fn test_soft_start_fake_cc_does_not_trigger_alerts_or_auto_off() {
    // 复现实机 AX PP300S 在 4.30V / 0.20A 上电软启动约 1.4s 滞留 CC 标志的场景
    let safety = SafetyGuardConfig::default();
    let mut sm = CcShortStateMachine::default();
    let frames = [
        (0.2, sample(true, RegulationMode::Cc, 0, 0)),
        (0.7, sample(true, RegulationMode::Cc, 4191, 6)),
        (1.1, sample(true, RegulationMode::Cc, 4189, 10)),
        (1.2, sample(true, RegulationMode::Cc, 4202, 12)),
        (1.3, sample(true, RegulationMode::Cc, 4216, 13)),
        (1.4, sample(true, RegulationMode::Cv, 4248, 15)),
        (1.6, sample(true, RegulationMode::Cv, 4300, 45)),
    ];
    for (t_sec, raw) in frames {
        let tr = sm.step(raw, resistance_of(raw), t_sec, &safety, Some(4300), Some(200));
        assert_eq!(tr, None, "软启动假 CC 不应误触发告警 (t={t_sec}s)");
    }
}

#[test]
fn test_soft_start_fake_cc_without_shadow_also_ignored() {
    let safety = SafetyGuardConfig::default();
    let mut sm = CcShortStateMachine::default();
    let frames = [
        (1.1, sample(true, RegulationMode::Cc, 4189, 10)),
        (1.2, sample(true, RegulationMode::Cc, 4202, 12)),
        (1.3, sample(true, RegulationMode::Cc, 4216, 13)),
        (1.4, sample(true, RegulationMode::Cv, 4248, 15)),
    ];
    for (t_sec, raw) in frames {
        let tr = sm.step(raw, resistance_of(raw), t_sec, &safety, None, None);
        assert_eq!(tr, None);
    }
}

#[test]
fn test_normal_high_resistance_cc_exit_does_not_trigger_short_cleared() {
    // 4.50V / 0.10A 下 38Ω 正常负载真实进入限流，随后降压至 4.30V 回到 CV：
    // 应当报 EnteredCc，但绝不能误报“短路已解除”或自动断电
    let safety = SafetyGuardConfig::default();
    let mut sm = CcShortStateMachine::default();
    let cc_frames = [
        (5.0, sample(true, RegulationMode::Cc, 4500, 106)),
        (5.1, sample(true, RegulationMode::Cc, 4480, 110)),
        (5.2, sample(true, RegulationMode::Cc, 4450, 114)),
    ];
    let mut entered = false;
    for (t_sec, raw) in cc_frames {
        if sm.step(raw, resistance_of(raw), t_sec, &safety, Some(4500), Some(100))
            == Some(CcShortTransition::EnteredCc)
        {
            entered = true;
        }
    }
    assert!(entered, "真实高阻限流应报告 EnteredCc");

    let exit_raw = sample(true, RegulationMode::Cv, 4300, 98);
    let tr = sm.step(
        exit_raw,
        resistance_of(exit_raw),
        5.5,
        &safety,
        Some(4300),
        Some(100),
    );
    assert_eq!(tr, None, "高阻负载退出限流不应误判为短路解除");
}

#[test]
fn test_real_dead_short_and_blown_capacitor_triggers_short_cleared() {
    // 真实 0.45Ω 死短路（即使在上电/脉冲 1s 窗口内）应立即识别 CC，并在电容烧开（含 1 帧回充过渡）后报 ShortCleared
    let safety = SafetyGuardConfig::default();
    let mut sm = CcShortStateMachine::default();

    let short_raw = sample(true, RegulationMode::Cc, 450, 1000);
    assert_eq!(
        sm.step(short_raw, resistance_of(short_raw), 0.1, &safety, Some(1000), Some(1000)),
        None
    );
    assert_eq!(
        sm.step(short_raw, resistance_of(short_raw), 0.2, &safety, Some(1000), Some(1000)),
        None
    );
    assert_eq!(
        sm.step(short_raw, resistance_of(short_raw), 0.3, &safety, Some(1000), Some(1000)),
        Some(CcShortTransition::EnteredCc)
    );

    // 第 1 帧 CV 过渡（电容回充瞬间 R≈10Ω）等待，第 2 帧回升至 48.5Ω 触发 ShortCleared
    let transition_raw = sample(true, RegulationMode::Cv, 2000, 200);
    assert_eq!(
        sm.step(transition_raw, resistance_of(transition_raw), 0.4, &safety, Some(3300), Some(1000)),
        None
    );
    let cleared_raw = sample(true, RegulationMode::Cv, 3300, 68);
    assert_eq!(
        sm.step(cleared_raw, resistance_of(cleared_raw), 0.5, &safety, Some(3300), Some(1000)),
        Some(CcShortTransition::ShortCleared)
    );
}

#[test]
fn test_partial_short_cleared_to_open_circuit_triggers_short_cleared() {
    let safety = SafetyGuardConfig::default();
    let mut sm = CcShortStateMachine::default();

    let partial = sample(true, RegulationMode::Cc, 1500, 300); // 5.0Ω
    for (i, t) in [0.1, 0.2, 0.3].into_iter().enumerate() {
        let tr = sm.step(partial, resistance_of(partial), t, &safety, Some(3300), Some(300));
        assert_eq!(tr, if i == 2 { Some(CcShortTransition::EnteredCc) } else { None });
    }

    // 移除短路件后开路 (<5mA -> resistance_ohm = None)
    let open = sample(true, RegulationMode::Cv, 3300, 0);
    assert_eq!(
        sm.step(open, resistance_of(open), 0.4, &safety, Some(3300), Some(300)),
        Some(CcShortTransition::ShortCleared)
    );
}

#[test]
fn test_manual_panel_knob_lower_iset_still_detects_cc_after_settle() {
    // 软件影子 ISET=200mA，用户在电源实体面板把旋钮拧低到 50mA 导致 40Ω 负载压降至 2.0V 限流
    let safety = SafetyGuardConfig::default();
    let mut sm = CcShortStateMachine::default();
    let raw = sample(true, RegulationMode::Cc, 2000, 50);

    assert_eq!(sm.step(raw, resistance_of(raw), 2.1, &safety, Some(4300), Some(200)), None);
    assert_eq!(sm.step(raw, resistance_of(raw), 2.2, &safety, Some(4300), Some(200)), None);
    assert_eq!(
        sm.step(raw, resistance_of(raw), 2.3, &safety, Some(4300), Some(200)),
        Some(CcShortTransition::EnteredCc)
    );
}
