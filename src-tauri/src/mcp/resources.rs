use std::sync::Arc;

use serde_json::{json, Value};

use crate::manager::DeviceManager;

use super::tools::format_telemetry_rich;

pub(crate) fn mcp_resources_list() -> Value {
    json!([
        {
            "uri": "axpp300s://snapshot",
            "name": "Live Power Supply Snapshot",
            "description": "当前上位机完整实时快照（连接、遥测、影子设定、安全护栏、注入任务、通信诊断）",
            "mimeType": "application/json"
        },
        {
            "uri": "axpp300s://telemetry/latest",
            "name": "Latest Telemetry & Short Diagnosis",
            "description": "最新遥测数值与实时短路阻抗诊断结论",
            "mimeType": "application/json"
        },
        {
            "uri": "axpp300s://alerts",
            "name": "Recent Alerts & State Transitions",
            "description": "最近 100 条告警与状态跃迁记录",
            "mimeType": "application/json"
        },
        {
            "uri": "axpp300s://hex/recent",
            "name": "Recent Control Hex Frames",
            "description": "最近 100 条控制指令与 ACK 串口 Hex 帧记录",
            "mimeType": "application/json"
        },
        {
            "uri": "axpp300s://protocol/reference",
            "name": "AX PP300/PP300S Serial Protocol Reference",
            "description": "AX PP300 串口协议帧结构、命令表、校验规则与界面作用域说明",
            "mimeType": "text/markdown"
        }
    ])
}

pub(crate) fn read_resource(
    uri: &str,
    mgr: &Arc<DeviceManager>,
) -> Result<(&'static str, String), String> {
    match uri {
        "axpp300s://snapshot" => {
            let payload = json!({
                "snapshot": mgr.snapshot(),
                "diagnostics": mgr.diagnostics(),
                "short_diagnosis": mgr.diagnose_short_circuit(),
            });
            Ok((
                "application/json",
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            ))
        }
        "axpp300s://telemetry/latest" => {
            let snap = mgr.snapshot();
            let payload = json!({
                "telemetry": snap.latest_telemetry.as_ref().map(format_telemetry_rich),
                "short_diagnosis": mgr.diagnose_short_circuit(),
            });
            Ok((
                "application/json",
                serde_json::to_string_pretty(&payload).unwrap_or_default(),
            ))
        }
        "axpp300s://alerts" => {
            let alerts = mgr.alerts(100, None);
            Ok((
                "application/json",
                serde_json::to_string_pretty(&alerts).unwrap_or_default(),
            ))
        }
        "axpp300s://hex/recent" => {
            let logs = mgr.hex_logs(100, false);
            Ok((
                "application/json",
                serde_json::to_string_pretty(&logs).unwrap_or_default(),
            ))
        }
        "axpp300s://protocol/reference" => Ok(("text/markdown", PROTOCOL_REFERENCE_MD.to_string())),
        _ => Err(format!("Unknown resource URI: {uri}")),
    }
}

const PROTOCOL_REFERENCE_MD: &str = r#"# AX PP300 / PP300S 串口通信协议速查

## 1. 发送帧格式（6 字节）
`[0xA5, CMD, DATA_LO, DATA_HI, CHECKSUM, 0x5A]`
- 小端序：`u16 = DATA_LO | (DATA_HI << 8)`
- 校验和：`CHECKSUM = (CMD + DATA_LO + DATA_HI) & 0xFF`
- 写指令确认：设备成功执行后返回单字节 `0x01` (ACK)

## 2. 0xFF 数据查询回传帧（15 字节）
`[0xA5, V_LO, V_HI, I_LO, I_HI, P_LO, P_HI, VIN_LO, VIN_HI, T_LO, T_HI, MODE, ON, CHECKSUM, 0x5A]`
- `V`：1mV 单位；`I`：1mA 单位；`P`：10mW 单位；`Vin`：10mV 单位；`Temp`：0.1℃ 单位
- `MODE`：`0x00=CV`, `0x01=CC`；`ON`：`0x00=OFF`, `0x01=ON`
- `CHECKSUM = sum(frame[1..=12]) & 0xFF`

## 3. 指令表与屏幕界面作用域
| 指令 | 含义 | 单位/范围 | 生效界面 |
|---|---|---|---|
| `0x00` | VSET 设置电压 | 10mV (0..=3000 => 0~30V) | 仅数字/曲线界面 |
| `0x01` | ISET 设置电流 | 10mA (0..=1010 => 0~10.1A) | 仅数字/曲线界面 |
| `0x02` | OVP 过压保护 | 10mV (0..=3050 => 0~30.5V) | 仅数字/曲线界面 |
| `0x03` | OCP 过流保护 | 10mA (0..=1050 => 0~10.5A) | 仅数字/曲线界面 |
| `0x04` | DELAY 延时输出 | 1s (0..=9999) | 仅数字/曲线界面 |
| `0x05` | REV 开关翻转时间 | 1s (0..=9999) | 仅数字/曲线界面 |
| `0x06` | OPP 过功率保护 | raw 0..=30 (W = raw*10 + 10) | 全界面 |
| `0x07` | OTP 过温保护 | raw 6..=10 (℃ = raw*10) | 全界面 |
| `0x08` | 输出开关 | 0=OFF, 1=ON | 全界面 |
| `0x09` | 切换中文参数列表 | 0..=4 | 仅中文界面 |
| `0x0A..0x4F` | 5 组列表 V/I/OVP/OCP/关断电流/关断时间 | 步进 0x10 / 组 | 仅中文界面 |
| `0xFF` | 实时数据查询 | 返回 15 字节帧 | 全界面 |
"#;
