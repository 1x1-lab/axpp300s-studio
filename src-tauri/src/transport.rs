use std::io::{ErrorKind, Read, Write};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serialport::{SerialPort, SerialPortType};

use crate::mock_device::MockScenarioUpdate;
use crate::protocol::{extract_telemetry_frame, AxCommand};

pub const COMMON_BAUD_RATES: &[u32] = &[115200, 9600, 57600, 38400, 19200];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortInfo {
    pub port_name: String,
    pub description: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub is_ch340: bool,
}

pub trait PowerTransport: Send {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String>;
    fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String>;
    fn clear_buffers(&mut self) -> Result<(), String>;
    fn update_mock(&mut self, _update: MockScenarioUpdate) {}
}

pub struct SerialTransport {
    port: Box<dyn SerialPort>,
}

impl SerialTransport {
    pub fn open(port_name: &str, baud_rate: u32) -> Result<Self, String> {
        let port = serialport::new(port_name, baud_rate)
            .timeout(Duration::from_millis(25))
            .open()
            .map_err(|e| format!("无法打开串口 {port_name} ({baud_rate} bps): {e}"))?;
        Ok(Self { port })
    }
}

impl PowerTransport for SerialTransport {
    fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        self.port
            .write_all(data)
            .map_err(|e| format!("串口写入失败: {e}"))?;
        self.port
            .flush()
            .map_err(|e| format!("串口刷新失败: {e}"))?;
        Ok(())
    }

    fn read_available(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        match self.port.read(buf) {
            Ok(n) => Ok(n),
            Err(e) if e.kind() == ErrorKind::TimedOut || e.kind() == ErrorKind::WouldBlock => Ok(0),
            Err(e) => Err(format!("串口读取失败: {e}")),
        }
    }

    fn clear_buffers(&mut self) -> Result<(), String> {
        let _ = self.port.clear(serialport::ClearBuffer::All);
        Ok(())
    }
}

pub fn list_ports() -> Vec<PortInfo> {
    let Ok(ports) = serialport::available_ports() else {
        return Vec::new();
    };
    let mut result: Vec<PortInfo> = ports
        .into_iter()
        .map(|p| match p.port_type {
            SerialPortType::UsbPort(usb) => {
                let prod = usb.product.unwrap_or_default();
                let mfg = usb.manufacturer.unwrap_or_default();
                let desc = if !prod.is_empty() {
                    prod
                } else if !mfg.is_empty() {
                    mfg
                } else {
                    format!("USB VID:{:04X} PID:{:04X}", usb.vid, usb.pid)
                };
                let upper = desc.to_uppercase();
                let is_ch340 = usb.vid == 0x1A86
                    || upper.contains("CH340")
                    || upper.contains("CH341")
                    || upper.contains("USB-SERIAL");
                PortInfo {
                    port_name: p.port_name,
                    description: desc,
                    vid: Some(usb.vid),
                    pid: Some(usb.pid),
                    is_ch340,
                }
            }
            SerialPortType::PciPort => PortInfo {
                port_name: p.port_name,
                description: "PCI 串口".to_string(),
                vid: None,
                pid: None,
                is_ch340: false,
            },
            SerialPortType::BluetoothPort => PortInfo {
                port_name: p.port_name,
                description: "蓝牙串口".to_string(),
                vid: None,
                pid: None,
                is_ch340: false,
            },
            SerialPortType::Unknown => PortInfo {
                port_name: p.port_name,
                description: "系统串口".to_string(),
                vid: None,
                pid: None,
                is_ch340: false,
            },
        })
        .collect();

    // CH340 排在最前，便于用户一键选中 AX PP300S
    result.sort_by(|a, b| {
        b.is_ch340
            .cmp(&a.is_ch340)
            .then_with(|| a.port_name.cmp(&b.port_name))
    });
    result
}

/// 依次尝试常见波特率并下发 0xFF 查询帧，校验合法 15 字节回传以自动识别波特率。
pub fn probe_baud_rate(port_name: &str) -> Result<u32, String> {
    let query = AxCommand::Query
        .encode()
        .map_err(|e| format!("编码查询帧失败: {e}"))?;

    for &baud in COMMON_BAUD_RATES {
        let Ok(mut transport) = SerialTransport::open(port_name, baud) else {
            continue;
        };
        let _ = transport.clear_buffers();
        let mut rx_ring = Vec::with_capacity(64);
        let mut tmp = [0u8; 64];

        for _attempt in 0..2 {
            if transport.write_all(&query).is_err() {
                break;
            }
            let deadline = Instant::now() + Duration::from_millis(160);
            while Instant::now() < deadline {
                match transport.read_available(&mut tmp) {
                    Ok(n) if n > 0 => {
                        rx_ring.extend_from_slice(&tmp[..n]);
                        if extract_telemetry_frame(&mut rx_ring).is_some() {
                            return Ok(baud);
                        }
                    }
                    Ok(_) => std::thread::sleep(Duration::from_millis(10)),
                    Err(_) => break,
                }
            }
        }
    }

    Err(format!(
        "在 {port_name} 上未探测到 AX PP300 响应（已尝试 {:?}），请检查数据线或设备供电",
        COMMON_BAUD_RATES
    ))
}
