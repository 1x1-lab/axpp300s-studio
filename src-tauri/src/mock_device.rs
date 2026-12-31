use std::collections::VecDeque;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::protocol::{
    raw_to_opp_watts, RawTelemetry, RegulationMode, ACK_BYTE, FRAME_HEAD, FRAME_TAIL, TX_FRAME_LEN,
};
use crate::transport::PowerTransport;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MockLoadProfile {
    OpenCircuit,
    NormalBoard { resistance_ohm: f64 },
    DeadShort { resistance_ohm: f64 },
    IntermittentShort { short_ohm: f64, normal_ohm: f64 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MockScenarioUpdate {
    pub profile: Option<MockLoadProfile>,
    pub trigger_short_cleared: Option<bool>,
    pub input_voltage_v: Option<f64>,
}

/// 逼真的 AX PP300S 物理仿真电源，用于离线开发、演练短路烧机与自动测试。
pub struct MockTransport {
    vset_mv: u16,
    iset_ma: u16,
    ovp_mv: u16,
    ocp_ma: u16,
    opp_w: u16,
    otp_c: u16,
    output_on: bool,

    base_vin_v: f64,
    temp_c: f64,
    last_tick: Instant,
    start_time: Instant,
    noise_seed: u32,

    profile: MockLoadProfile,
    rx_queue: VecDeque<u8>,
}

impl MockTransport {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            vset_mv: 3300,
            iset_ma: 500,
            ovp_mv: 3600,
            ocp_ma: 1000,
            opp_w: 150,
            otp_c: 80,
            output_on: false,
            base_vin_v: 20.00,
            temp_c: 27.2,
            last_tick: now,
            start_time: now,
            noise_seed: 0x1357_9BDF,
            // 默认进入典型嵌入式 0.45Ω 死短路场景，便于即刻演练短路调试
            profile: MockLoadProfile::DeadShort {
                resistance_ohm: 0.45,
            },
            rx_queue: VecDeque::with_capacity(64),
        }
    }

    fn next_noise(&mut self) -> i32 {
        // 简单确定的 LCG，零外部依赖
        self.noise_seed = self
            .noise_seed
            .wrapping_mul(1664525)
            .wrapping_add(1013904223);
        ((self.noise_seed >> 24) as i32 % 5) - 2 // -2..=+2
    }

    fn active_resistance(&self) -> Option<f64> {
        match self.profile {
            MockLoadProfile::OpenCircuit => None,
            MockLoadProfile::NormalBoard { resistance_ohm } => Some(resistance_ohm.max(0.05)),
            MockLoadProfile::DeadShort { resistance_ohm } => Some(resistance_ohm.max(0.05)),
            MockLoadProfile::IntermittentShort {
                short_ohm,
                normal_ohm,
            } => {
                let sec = self.start_time.elapsed().as_secs_f64();
                // 每 6 秒出现 2.2 秒间歇性短路
                if (sec % 6.0) < 2.2 {
                    Some(short_ohm.max(0.05))
                } else {
                    Some(normal_ohm.max(0.05))
                }
            }
        }
    }

    fn compute_telemetry(&mut self) -> RawTelemetry {
        let dt = self.last_tick.elapsed().as_secs_f64().clamp(0.01, 2.0);
        self.last_tick = Instant::now();

        let (v_out_v, i_out_a, mode) = if !self.output_on {
            (0.0, 0.0, RegulationMode::Cv)
        } else {
            let v_set = self.vset_mv as f64 / 1000.0;
            let i_set = self.iset_ma as f64 / 1000.0;

            match self.active_resistance() {
                None => (v_set, 0.0, RegulationMode::Cv),
                Some(r_ohm) => {
                    let i_ideal = if r_ohm > 0.0 { v_set / r_ohm } else { 999.0 };
                    if i_set <= 0.0001 {
                        (0.0, 0.0, RegulationMode::Cc)
                    } else if i_ideal > i_set {
                        // 触发恒流 (CC)
                        let v_cc = (i_set * r_ohm).min(v_set);
                        (v_cc, i_set, RegulationMode::Cc)
                    } else {
                        (v_set, i_ideal, RegulationMode::Cv)
                    }
                }
            }
        };

        let power_w = v_out_v * i_out_a;

        // 模拟 OPP / OTP 硬件保护自动关断
        if self.output_on {
            if power_w > self.opp_w as f64 || self.temp_c >= self.otp_c as f64 {
                self.output_on = false;
            }
        }

        // 温升一阶热模型：输出功率越高，温升越明显；关闭时缓慢回落到室温 26.8℃
        let ambient = 26.8;
        let target_temp = ambient + power_w * 1.45 + i_out_a * 1.2;
        self.temp_c += (target_temp - self.temp_c) * (dt * 0.18).min(1.0);

        // 输入电压随输出电流产生轻微压降
        let vin_v = (self.base_vin_v - i_out_a * 0.05).max(5.0);

        let n_v = if self.output_on { self.next_noise() } else { 0 };
        let n_i = if self.output_on && i_out_a > 0.002 {
            self.next_noise()
        } else {
            0
        };

        let v_mv = ((v_out_v * 1000.0).round() as i32 + n_v).clamp(0, 31000) as u16;
        let i_ma = ((i_out_a * 1000.0).round() as i32 + n_i).clamp(0, 10500) as u16;
        let p_10mw = (((v_mv as f64 * i_ma as f64) / 10_000.0).round() as u16).min(60000);
        let vin_10mv = (vin_v * 100.0).round().clamp(0.0, 4000.0) as u16;
        let temp_01c = (self.temp_c * 10.0).round().clamp(0.0, 1500.0) as u16;

        RawTelemetry {
            voltage_mv: v_mv,
            current_ma: i_ma,
            power_10mw: p_10mw,
            input_voltage_10mv: vin_10mv,
            temp_01c,
            mode,
            output_on: self.output_on,
        }
    }

    fn handle_frame(&mut self, frame: &[u8]) {
        if frame.len() != TX_FRAME_LEN || frame[0] != FRAME_HEAD || frame[5] != FRAME_TAIL {
            return;
        }
        let expected_sum = frame[1].wrapping_add(frame[2]).wrapping_add(frame[3]);
        if expected_sum != frame[4] {
            return;
        }

        let cmd = frame[1];
        let val = u16::from_le_bytes([frame[2], frame[3]]);

        match cmd {
            0xFF => {
                let t = self.compute_telemetry();
                let bytes = t.encode();
                self.rx_queue.extend(bytes);
            }
            0x00 => {
                self.vset_mv = val.saturating_mul(10);
                self.rx_queue.push_back(ACK_BYTE);
            }
            0x01 => {
                self.iset_ma = val.saturating_mul(10);
                self.rx_queue.push_back(ACK_BYTE);
            }
            0x02 => {
                self.ovp_mv = val.saturating_mul(10);
                self.rx_queue.push_back(ACK_BYTE);
            }
            0x03 => {
                self.ocp_ma = val.saturating_mul(10);
                self.rx_queue.push_back(ACK_BYTE);
            }
            0x04 | 0x05 | 0x09 => {
                self.rx_queue.push_back(ACK_BYTE);
            }
            0x06 => {
                self.opp_w = raw_to_opp_watts(val);
                self.rx_queue.push_back(ACK_BYTE);
            }
            0x07 => {
                self.otp_c = val.saturating_mul(10);
                self.rx_queue.push_back(ACK_BYTE);
            }
            0x08 => {
                self.output_on = frame[2] != 0;
                self.rx_queue.push_back(ACK_BYTE);
            }
            c if (0x0A..=0x4F).contains(&c) => {
                self.rx_queue.push_back(ACK_BYTE);
            }
            _ => {}
        }
    }
}

impl PowerTransport for MockTransport {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        for chunk in data.chunks(TX_FRAME_LEN) {
            self.handle_frame(chunk);
        }
        Ok(())
    }

    fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        let mut count = 0;
        while count < buf.len() {
            if let Some(b) = self.rx_queue.pop_front() {
                buf[count] = b;
                count += 1;
            } else {
                break;
            }
        }
        Ok(count)
    }

    fn clear_buffers(&mut self) -> Result<(), String> {
        self.rx_queue.clear();
        Ok(())
    }

    fn update_mock(&mut self, update: MockScenarioUpdate) {
        if let Some(profile) = update.profile {
            self.profile = profile;
        }
        if update.trigger_short_cleared.unwrap_or(false) {
            // 模拟短路故障电容被吹掉/焊下：阻值从短路跃升至正常待机板卡阻抗 (48Ω)
            self.profile = MockLoadProfile::NormalBoard {
                resistance_ohm: 48.0,
            };
        }
        if let Some(vin) = update.input_voltage_v {
            self.base_vin_v = vin.clamp(5.0, 36.0);
        }
    }
}
