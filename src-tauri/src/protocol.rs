use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const FRAME_HEAD: u8 = 0xA5;
pub const FRAME_TAIL: u8 = 0x5A;
pub const ACK_BYTE: u8 = 0x01;
pub const TX_FRAME_LEN: usize = 6;
pub const QUERY_RX_FRAME_LEN: usize = 15;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("参数超出协议范围: {0}")]
    OutOfRange(String),
    #[error("无效帧长度: 期望 {expected}, 实际 {actual}")]
    InvalidLength { expected: usize, actual: usize },
    #[error("无效帧头或帧尾: head=0x{head:02X}, tail=0x{tail:02X}")]
    InvalidFraming { head: u8, tail: u8 },
    #[error("校验和错误: 期望 0x{expected:02X}, 实际 0x{actual:02X}")]
    ChecksumMismatch { expected: u8, actual: u8 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum RegulationMode {
    Cv,
    Cc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CutoffTimeUnit {
    Seconds = 0,
    Minutes = 1,
    Hours = 2,
}

impl CutoffTimeUnit {
    pub fn as_byte(self) -> u8 {
        match self {
            CutoffTimeUnit::Seconds => 0,
            CutoffTimeUnit::Minutes => 1,
            CutoffTimeUnit::Hours => 2,
        }
    }

    pub fn from_byte(b: u8) -> Option<Self> {
        match b {
            0 => Some(CutoffTimeUnit::Seconds),
            1 => Some(CutoffTimeUnit::Minutes),
            2 => Some(CutoffTimeUnit::Hours),
            _ => None,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            CutoffTimeUnit::Seconds => "秒",
            CutoffTimeUnit::Minutes => "分",
            CutoffTimeUnit::Hours => "时",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenScope {
    DigitalOrCurve,
    All,
    ChineseUi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxCommand {
    /// 0x00: 设置电压 (10mV, 0..=3000 => 0.00V..=30.00V)
    SetVoltage(u16),
    /// 0x01: 设置电流 (10mA, 0..=1010 => 0.00A..=10.10A)
    SetCurrent(u16),
    /// 0x02: 过压保护 (10mV, 0..=3050 => 0.00V..=30.50V)
    SetOvp(u16),
    /// 0x03: 过流保护 (10mA, 0..=1050 => 0.00A..=10.50A)
    SetOcp(u16),
    /// 0x04: 延时输出时间 (S, 0..=9999)
    SetDelay(u16),
    /// 0x05: 开关状态翻转时间 (S, 0..=9999)
    SetRev(u16),
    /// 0x06: 过功率保护值 (raw 0..=30, OPP = raw*10 + 10W => 10W..=310W)
    SetOppRaw(u16),
    /// 0x07: 过温保护值 (10℃, 6..=10 => 60℃..=100℃)
    SetOtpRaw(u16),
    /// 0x08: 输出开关 (0=关闭, 1=打开)
    SetOutput(bool),
    /// 0x09: 中文界面参数列表切换 (0..=4)
    SelectPresetList(u8),
    /// 0x0A/1A/2A/3A/4A: 中文界面参数列表 0..=4 设置电压 (10mV, 0..=3000)
    SetListVoltage { group: u8, value_10mv: u16 },
    /// 0x0B/1B/2B/3B/4B: 设置电流 (10mA, 0..=1010)
    SetListCurrent { group: u8, value_10ma: u16 },
    /// 0x0C/1C/2C/3C/4C: 过压保护 (10mV, 0..=3050)
    SetListOvp { group: u8, value_10mv: u16 },
    /// 0x0D/1D/2D/3D/4D: 过流保护 (10mA, 0..=1050)
    SetListOcp { group: u8, value_10ma: u16 },
    /// 0x0E/1E/2E/3E/4E: 关断电流 (10mA, 0..=1000)
    SetListCutoffCurrent { group: u8, value_10ma: u16 },
    /// 0x0F/1F/2F/3F/4F: 关断时间 (低八位数值, 高八位单位 0=秒/1=分/2=时)
    SetListCutoffTime {
        group: u8,
        value: u8,
        unit: CutoffTimeUnit,
    },
    /// 0xFF: 数据查询
    Query,
}

impl AxCommand {
    pub fn scope(&self) -> ScreenScope {
        match self {
            AxCommand::SetVoltage(_)
            | AxCommand::SetCurrent(_)
            | AxCommand::SetOvp(_)
            | AxCommand::SetOcp(_)
            | AxCommand::SetDelay(_)
            | AxCommand::SetRev(_) => ScreenScope::DigitalOrCurve,
            AxCommand::SetOppRaw(_)
            | AxCommand::SetOtpRaw(_)
            | AxCommand::SetOutput(_)
            | AxCommand::Query => ScreenScope::All,
            AxCommand::SelectPresetList(_)
            | AxCommand::SetListVoltage { .. }
            | AxCommand::SetListCurrent { .. }
            | AxCommand::SetListOvp { .. }
            | AxCommand::SetListOcp { .. }
            | AxCommand::SetListCutoffCurrent { .. }
            | AxCommand::SetListCutoffTime { .. } => ScreenScope::ChineseUi,
        }
    }

    pub fn encode(&self) -> Result<[u8; TX_FRAME_LEN], ProtocolError> {
        let (cmd, lo, hi) = match *self {
            AxCommand::SetVoltage(v) => {
                ensure_range("VSET (10mV)", v, 0, 3000)?;
                let [l, h] = v.to_le_bytes();
                (0x00, l, h)
            }
            AxCommand::SetCurrent(v) => {
                ensure_range("ISET (10mA)", v, 0, 1010)?;
                let [l, h] = v.to_le_bytes();
                (0x01, l, h)
            }
            AxCommand::SetOvp(v) => {
                ensure_range("OVP (10mV)", v, 0, 3050)?;
                let [l, h] = v.to_le_bytes();
                (0x02, l, h)
            }
            AxCommand::SetOcp(v) => {
                ensure_range("OCP (10mA)", v, 0, 1050)?;
                let [l, h] = v.to_le_bytes();
                (0x03, l, h)
            }
            AxCommand::SetDelay(v) => {
                ensure_range("DELAY (s)", v, 0, 9999)?;
                let [l, h] = v.to_le_bytes();
                (0x04, l, h)
            }
            AxCommand::SetRev(v) => {
                ensure_range("REV (s)", v, 0, 9999)?;
                let [l, h] = v.to_le_bytes();
                (0x05, l, h)
            }
            AxCommand::SetOppRaw(v) => {
                ensure_range("OPP raw (0-30 => 10W-310W)", v, 0, 30)?;
                let [l, h] = v.to_le_bytes();
                (0x06, l, h)
            }
            AxCommand::SetOtpRaw(v) => {
                ensure_range("OTP raw (6-10 => 60-100℃)", v, 6, 10)?;
                let [l, h] = v.to_le_bytes();
                (0x07, l, h)
            }
            AxCommand::SetOutput(on) => (0x08, if on { 1 } else { 0 }, 0x00),
            AxCommand::SelectPresetList(group) => {
                ensure_range("参数列表编号", group as u16, 0, 4)?;
                (0x09, group, 0x00)
            }
            AxCommand::SetListVoltage { group, value_10mv } => {
                ensure_range("参数列表编号", group as u16, 0, 4)?;
                ensure_range("列表电压 (10mV)", value_10mv, 0, 3000)?;
                let [l, h] = value_10mv.to_le_bytes();
                (group * 0x10 + 0x0A, l, h)
            }
            AxCommand::SetListCurrent { group, value_10ma } => {
                ensure_range("参数列表编号", group as u16, 0, 4)?;
                ensure_range("列表电流 (10mA)", value_10ma, 0, 1010)?;
                let [l, h] = value_10ma.to_le_bytes();
                (group * 0x10 + 0x0B, l, h)
            }
            AxCommand::SetListOvp { group, value_10mv } => {
                ensure_range("参数列表编号", group as u16, 0, 4)?;
                ensure_range("列表OVP (10mV)", value_10mv, 0, 3050)?;
                let [l, h] = value_10mv.to_le_bytes();
                (group * 0x10 + 0x0C, l, h)
            }
            AxCommand::SetListOcp { group, value_10ma } => {
                ensure_range("参数列表编号", group as u16, 0, 4)?;
                ensure_range("列表OCP (10mA)", value_10ma, 0, 1050)?;
                let [l, h] = value_10ma.to_le_bytes();
                (group * 0x10 + 0x0D, l, h)
            }
            AxCommand::SetListCutoffCurrent { group, value_10ma } => {
                ensure_range("参数列表编号", group as u16, 0, 4)?;
                ensure_range("关断电流 (10mA)", value_10ma, 0, 1000)?;
                let [l, h] = value_10ma.to_le_bytes();
                (group * 0x10 + 0x0E, l, h)
            }
            AxCommand::SetListCutoffTime { group, value, unit } => {
                ensure_range("参数列表编号", group as u16, 0, 4)?;
                let max_val = match unit {
                    CutoffTimeUnit::Hours => 99,
                    CutoffTimeUnit::Minutes | CutoffTimeUnit::Seconds => 60,
                };
                ensure_range("关断时间数值", value as u16, 0, max_val)?;
                (group * 0x10 + 0x0F, value, unit.as_byte())
            }
            AxCommand::Query => (0xFF, 0x00, 0x00),
        };

        Ok(encode_raw_frame(cmd, lo, hi))
    }
}

pub fn encode_raw_frame(cmd: u8, data_lo: u8, data_hi: u8) -> [u8; TX_FRAME_LEN] {
    let checksum = cmd.wrapping_add(data_lo).wrapping_add(data_hi);
    [FRAME_HEAD, cmd, data_lo, data_hi, checksum, FRAME_TAIL]
}

pub fn opp_watts_to_raw(watts: u16) -> Result<u16, ProtocolError> {
    if !(10..=310).contains(&watts) {
        return Err(ProtocolError::OutOfRange(format!(
            "OPP 功率须在 10W..=310W，当前 {watts}W"
        )));
    }
    Ok(((watts - 10) + 5) / 10)
}

pub fn raw_to_opp_watts(raw: u16) -> u16 {
    raw * 10 + 10
}

pub fn otp_c_to_raw(temp_c: u16) -> Result<u16, ProtocolError> {
    if !(60..=100).contains(&temp_c) {
        return Err(ProtocolError::OutOfRange(format!(
            "OTP 温度须在 60℃..=100℃，当前 {temp_c}℃"
        )));
    }
    Ok((temp_c + 5) / 10)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawTelemetry {
    /// 电压 (1mV)
    pub voltage_mv: u16,
    /// 电流 (1mA)
    pub current_ma: u16,
    /// 功率 (10mW)
    pub power_10mw: u16,
    /// 输入电压 (0.01V)
    pub input_voltage_10mv: u16,
    /// 温度 (0.1℃)
    pub temp_01c: u16,
    /// 00=CV, 01=CC
    pub mode: RegulationMode,
    /// 00=关闭, 01=打开
    pub output_on: bool,
}

impl RawTelemetry {
    pub fn decode(frame: &[u8]) -> Result<Self, ProtocolError> {
        if frame.len() != QUERY_RX_FRAME_LEN {
            return Err(ProtocolError::InvalidLength {
                expected: QUERY_RX_FRAME_LEN,
                actual: frame.len(),
            });
        }
        if frame[0] != FRAME_HEAD || frame[14] != FRAME_TAIL {
            return Err(ProtocolError::InvalidFraming {
                head: frame[0],
                tail: frame[14],
            });
        }
        let expected_sum = frame[1..=12]
            .iter()
            .fold(0u8, |acc, &b| acc.wrapping_add(b));
        if expected_sum != frame[13] {
            return Err(ProtocolError::ChecksumMismatch {
                expected: expected_sum,
                actual: frame[13],
            });
        }

        Ok(Self {
            voltage_mv: u16::from_le_bytes([frame[1], frame[2]]),
            current_ma: u16::from_le_bytes([frame[3], frame[4]]),
            power_10mw: u16::from_le_bytes([frame[5], frame[6]]),
            input_voltage_10mv: u16::from_le_bytes([frame[7], frame[8]]),
            temp_01c: u16::from_le_bytes([frame[9], frame[10]]),
            mode: if frame[11] == 0 {
                RegulationMode::Cv
            } else {
                RegulationMode::Cc
            },
            output_on: frame[12] != 0,
        })
    }

    pub fn encode(&self) -> [u8; QUERY_RX_FRAME_LEN] {
        let mut frame = [0u8; QUERY_RX_FRAME_LEN];
        frame[0] = FRAME_HEAD;
        let [v_lo, v_hi] = self.voltage_mv.to_le_bytes();
        let [i_lo, i_hi] = self.current_ma.to_le_bytes();
        let [p_lo, p_hi] = self.power_10mw.to_le_bytes();
        let [vin_lo, vin_hi] = self.input_voltage_10mv.to_le_bytes();
        let [t_lo, t_hi] = self.temp_01c.to_le_bytes();
        frame[1] = v_lo;
        frame[2] = v_hi;
        frame[3] = i_lo;
        frame[4] = i_hi;
        frame[5] = p_lo;
        frame[6] = p_hi;
        frame[7] = vin_lo;
        frame[8] = vin_hi;
        frame[9] = t_lo;
        frame[10] = t_hi;
        frame[11] = match self.mode {
            RegulationMode::Cv => 0x00,
            RegulationMode::Cc => 0x01,
        };
        frame[12] = if self.output_on { 0x01 } else { 0x00 };
        frame[13] = frame[1..=12]
            .iter()
            .fold(0u8, |acc, &b| acc.wrapping_add(b));
        frame[14] = FRAME_TAIL;
        frame
    }
}

/// 从串口接收缓冲区中提取一帧有效的 15 字节遥测回传帧，自动跳过前置噪声或粘连字节。
pub fn extract_telemetry_frame(buf: &mut Vec<u8>) -> Option<(RawTelemetry, [u8; QUERY_RX_FRAME_LEN])> {
    let mut i = 0;
    while i + QUERY_RX_FRAME_LEN <= buf.len() {
        if buf[i] == FRAME_HEAD && buf[i + QUERY_RX_FRAME_LEN - 1] == FRAME_TAIL {
            let slice = &buf[i..i + QUERY_RX_FRAME_LEN];
            if let Ok(parsed) = RawTelemetry::decode(slice) {
                let mut raw = [0u8; QUERY_RX_FRAME_LEN];
                raw.copy_from_slice(slice);
                buf.drain(..i + QUERY_RX_FRAME_LEN);
                return Some((parsed, raw));
            }
        }
        i += 1;
    }

    // 防止缓冲无限增长：只保留可能构成半包的最后字节
    if buf.len() > 64 {
        if let Some(pos) = buf.iter().rposition(|&b| b == FRAME_HEAD) {
            if pos > 0 {
                buf.drain(..pos);
            }
        } else {
            buf.clear();
        }
    }
    None
}

pub fn format_hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn describe_tx_frame(frame: &[u8]) -> String {
    if frame.len() != TX_FRAME_LEN || frame[0] != FRAME_HEAD || frame[5] != FRAME_TAIL {
        return "自定义/非标准帧".to_string();
    }
    let cmd = frame[1];
    let val = u16::from_le_bytes([frame[2], frame[3]]);
    match cmd {
        0x00 => format!("VSET = {:.2} V", val as f64 / 100.0),
        0x01 => format!("ISET = {:.2} A", val as f64 / 100.0),
        0x02 => format!("OVP = {:.2} V", val as f64 / 100.0),
        0x03 => format!("OCP = {:.2} A", val as f64 / 100.0),
        0x04 => format!("DELAY = {val} s"),
        0x05 => format!("REV = {val} s"),
        0x06 => format!("OPP = {} W (raw={val})", raw_to_opp_watts(val)),
        0x07 => format!("OTP = {} ℃", val * 10),
        0x08 => {
            if frame[2] != 0 {
                "输出开关 = ON".to_string()
            } else {
                "输出开关 = OFF".to_string()
            }
        }
        0x09 => format!("切换中文界面参数列表 {}", frame[2]),
        0xFF => "数据查询 (0xFF)".to_string(),
        c if (0x0A..=0x4F).contains(&c) => {
            let group = c / 0x10;
            let sub = c % 0x10;
            match sub {
                0x0A => format!("列表{group} VSET = {:.2} V", val as f64 / 100.0),
                0x0B => format!("列表{group} ISET = {:.2} A", val as f64 / 100.0),
                0x0C => format!("列表{group} OVP = {:.2} V", val as f64 / 100.0),
                0x0D => format!("列表{group} OCP = {:.2} A", val as f64 / 100.0),
                0x0E => format!("列表{group} 关断电流 = {:.2} A", val as f64 / 100.0),
                0x0F => {
                    let unit = CutoffTimeUnit::from_byte(frame[3])
                        .map(|u| u.label_zh())
                        .unwrap_or("未知单位");
                    format!("列表{group} 关断时间 = {} {unit}", frame[2])
                }
                _ => format!("未知指令 0x{c:02X}"),
            }
        }
        other => format!("扩展/未知指令 0x{other:02X} (data=0x{val:04X})"),
    }
}

pub fn describe_rx_telemetry(t: &RawTelemetry) -> String {
    format!(
        "V={:.3}V I={:.3}A P={:.2}W Vin={:.2}V T={:.1}℃ {:?} {}",
        t.voltage_mv as f64 / 1000.0,
        t.current_ma as f64 / 1000.0,
        t.power_10mw as f64 / 100.0,
        t.input_voltage_10mv as f64 / 100.0,
        t.temp_01c as f64 / 10.0,
        t.mode,
        if t.output_on { "ON" } else { "OFF" }
    )
}

fn ensure_range(name: &str, value: u16, min: u16, max: u16) -> Result<(), ProtocolError> {
    if value < min || value > max {
        Err(ProtocolError::OutOfRange(format!(
            "{name} 允许 {min}..={max}，当前为 {value}"
        )))
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pdf_example_1_query_response() {
        // 例 1：回传数据 A5 88 13 00 00 00 00 B4 07 25 01 00 01 7D 5A
        let raw = [
            0xA5, 0x88, 0x13, 0x00, 0x00, 0x00, 0x00, 0xB4, 0x07, 0x25, 0x01, 0x00, 0x01, 0x7D,
            0x5A,
        ];
        let parsed = RawTelemetry::decode(&raw).expect("例1回传帧应成功解析");
        assert_eq!(parsed.voltage_mv, 5000); // 5.000V
        assert_eq!(parsed.current_ma, 0); // 0.000A
        assert_eq!(parsed.power_10mw, 0); // 0.00W
        assert_eq!(parsed.input_voltage_10mv, 1972); // 19.72V
        assert_eq!(parsed.temp_01c, 293); // 29.3℃
        assert_eq!(parsed.mode, RegulationMode::Cv);
        assert!(parsed.output_on);
        assert_eq!(parsed.encode(), raw);
    }

    #[test]
    fn test_pdf_example_2_set_voltage_10v() {
        // 例 2：发送数据 0XA5 0X00 0XE8 0X03 0XEB 0X5A (设置电压=10V)
        let frame = AxCommand::SetVoltage(1000).encode().unwrap();
        assert_eq!(frame, [0xA5, 0x00, 0xE8, 0x03, 0xEB, 0x5A]);
    }

    #[test]
    fn test_pdf_example_3_output_on() {
        // 例 3：发送数据 0XA5 0X08 0X01 0X00 0X09 0X5A (打开输出)
        let frame = AxCommand::SetOutput(true).encode().unwrap();
        assert_eq!(frame, [0xA5, 0x08, 0x01, 0x00, 0x09, 0x5A]);
    }

    #[test]
    fn test_pdf_example_4_list0_cutoff_time_5min() {
        // 例 4：发送数据 0XA5 0X0F 0X05 0X01 0X15 0X5A (参数列表0, 关断时间分钟=5)
        let frame = AxCommand::SetListCutoffTime {
            group: 0,
            value: 5,
            unit: CutoffTimeUnit::Minutes,
        }
        .encode()
        .unwrap();
        assert_eq!(frame, [0xA5, 0x0F, 0x05, 0x01, 0x15, 0x5A]);
    }

    #[test]
    fn test_pdf_example_5_list1_cutoff_time_5hours() {
        // 例 5：发送数据 0XA5 0X1F 0X05 0X02 0X26 0X5A (参数列表1, 关断时间小时=5)
        let frame = AxCommand::SetListCutoffTime {
            group: 1,
            value: 5,
            unit: CutoffTimeUnit::Hours,
        }
        .encode()
        .unwrap();
        assert_eq!(frame, [0xA5, 0x1F, 0x05, 0x02, 0x26, 0x5A]);
    }

    #[test]
    fn test_opp_and_otp_and_range_checks() {
        assert_eq!(opp_watts_to_raw(10).unwrap(), 0);
        assert_eq!(opp_watts_to_raw(310).unwrap(), 30);
        assert_eq!(raw_to_opp_watts(15), 160);
        assert!(AxCommand::SetVoltage(3001).encode().is_err());
        assert!(AxCommand::SetCurrent(1011).encode().is_err());
        assert!(AxCommand::SetOtpRaw(5).encode().is_err());
        assert!(AxCommand::SetOtpRaw(10).encode().is_ok());
    }

    #[test]
    fn test_stream_resync_with_leading_noise() {
        let mut buf = vec![0x01, 0xFF, 0xA5, 0x00]; // stray ACK & garbage
        let valid = [
            0xA5, 0x88, 0x13, 0xE8, 0x03, 0xF4, 0x01, 0xB4, 0x07, 0x25, 0x01, 0x01, 0x01, 0x5A,
            0x5A,
        ];
        // Recompute checksum cleanly via RawTelemetry::encode
        let sample = RawTelemetry {
            voltage_mv: 3300,
            current_ma: 1500,
            power_10mw: 495,
            input_voltage_10mv: 1995,
            temp_01c: 342,
            mode: RegulationMode::Cc,
            output_on: true,
        };
        let encoded = sample.encode();
        let _ = valid;
        buf.extend_from_slice(&encoded);
        let (parsed, raw) = extract_telemetry_frame(&mut buf).expect("应成功过滤噪声并提取有效帧");
        assert_eq!(parsed, sample);
        assert_eq!(raw, encoded);
        assert!(buf.is_empty());
    }
}
