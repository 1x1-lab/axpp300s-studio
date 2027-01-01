use serde_json::{json, Value};

fn tool_def(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    read_only: bool,
    destructive: bool,
) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": {
            "type": "object",
            "properties": properties,
            "required": required,
        },
        "annotations": {
            "readOnlyHint": read_only,
            "destructiveHint": destructive,
        }
    })
}

pub(crate) fn mcp_tools_schema() -> Value {
    json!([
        tool_def(
            "get_status",
            "获取 AX PP300S 上位机完整实时状态快照：连接状态、最新遥测(V/I/P/R_eq/Vin/Temp/CV-CC/输出开关/电量)、短路诊断、影子设定值、安全天花板锁、烧机任务进度及通信健康摘要。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "list_serial_ports",
            "枚举本机可用串口列表，自动高亮标注 CH340/CH341 设备与 USB VID/PID。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "get_telemetry_history",
            "获取后端环形缓冲中的历史遥测采样序列（最多缓存 6000 点），支持按最近秒数窗口筛选并自动均匀降采样。",
            json!({
                "window_sec": { "type": "number", "description": "最近多少秒的数据，0 表示全部缓存（默认 30）" },
                "limit": { "type": "integer", "description": "最多返回点数，1..=500（默认 100）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "analyze_telemetry",
            "对指定时间窗口内的遥测波形做统计分析与异常检测：电压/电流/功率/阻抗/温度/Vin 的最小/最大/均值/最新值、CC 限流占比、mAh/mWh 增量及自动异常识别。",
            json!({
                "window_sec": { "type": "number", "description": "分析最近多少秒的数据，0 表示全部缓存（默认 60）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "diagnose_short_circuit",
            "针对嵌入式板卡短路调试生成结构化诊断报告：判定死短路(<1Ω)/低阻漏电(1~15Ω)/正常/开路、检查安全天花板与最近告警，并给出安全操作建议。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "get_alerts",
            "获取上位机告警与状态跃迁事件日志（进入 CC、短路解除、安全超时断电、过温、Vin 压降、ACK 超时、串口断开等），按最新优先返回。",
            json!({
                "limit": { "type": "integer", "description": "最多返回条数，1..=200（默认 50）" },
                "kind": {
                    "type": "string",
                    "enum": ["entered_cc", "short_cleared", "safety_timeout", "over_temp", "vin_drop", "ack_timeout", "disconnected", "info"],
                    "description": "可选，仅筛选指定告警类型"
                }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "get_hex_logs",
            "获取串口收发 Hex 协议帧记录与解码说明。默认排除高频 0xFF 遥测回传帧，确保所有控制命令 TX/ACK/重试/超时完整保留。",
            json!({
                "limit": { "type": "integer", "description": "最多返回条数，1..=300（默认 50）" },
                "include_telemetry_polls": { "type": "boolean", "description": "是否包含高频 0xFF 遥测 RX 帧（默认 false）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "get_comm_diagnostics",
            "获取串口通信诊断计数（轮询发包/收帧/超时、ACK 成功/重试/失败、IO 错误、最近一帧年龄、最后错误）及 AX PP300 屏幕作用域提示。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "list_presets",
            "查看本地快捷预设库（含 1.2V/1.8V/3.3V/5V/12V 试探与烧机预设）及中文界面 5 组本机预设 M0~M4 的影子记录。",
            json!({}),
            &[],
            true,
            false
        ),
        tool_def(
            "wait_and_sample",
            "等待指定毫秒并持续采集实时遥测，返回等待前后对比、该窗口统计分析、期间触发的新告警与短路诊断。非常适合开启输出/调节参数/启动烧机后观察硬件反应。",
            json!({
                "duration_ms": { "type": "integer", "description": "等待观察时长，200..=10000 ms（默认 1500）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "export_telemetry_csv",
            "将后端缓存的遥测历史导出为带 UTF-8 BOM 的 CSV 文件到文档目录，返回保存路径与行数。",
            json!({
                "window_sec": { "type": "number", "description": "可选，仅导出最近多少秒；省略或 0 导出全部" },
                "prefix": { "type": "string", "description": "文件名前缀（默认 mcp_trace）" }
            }),
            &[],
            true,
            false
        ),
        tool_def(
            "emergency_stop",
            "最高优先级紧急停止：插队立即发送 0x08 OFF 并中止一切脉冲/缓升烧机任务。即使 MCP 处于只读模式也始终允许调用。",
            json!({}),
            &[],
            false,
            false
        ),
        tool_def(
            "probe_port_baud",
            "向指定串口依次尝试常见波特率 [115200, 9600, 57600, 38400, 19200] 发送 0xFF 探测 AX PP300 响应。",
            json!({
                "port_name": { "type": "string", "description": "串口名，例如 COM3" }
            }),
            &["port_name"],
            false,
            false
        ),
        tool_def(
            "connect_serial",
            "连接指定物理串口与波特率的 AX PP300 / PP300S 电源设备。",
            json!({
                "port_name": { "type": "string", "description": "串口名，例如 COM3" },
                "baud_rate": { "type": "integer", "description": "波特率（默认 115200）" }
            }),
            &["port_name"],
            false,
            false
        ),
        tool_def(
            "connect_mock",
            "启动内置离线物理仿真电源（默认 0.45Ω 死短路场景），用于安全演练、自动化测试或复现短路调试流程。",
            json!({}),
            &[],
            false,
            false
        ),
        tool_def(
            "disconnect_device",
            "断开当前串口或模拟电源连接。",
            json!({}),
            &[],
            false,
            false
        ),
        tool_def(
            "set_poll_rate_hz",
            "设置 0xFF 遥测轮询采样频率（2..=20 Hz，常用 5 / 10 / 20）。",
            json!({
                "hz": { "type": "integer", "description": "采样频率 2..=20 Hz" }
            }),
            &["hz"],
            false,
            false
        ),
        tool_def(
            "set_output",
            "打开或关闭电源输出 (0x08)。注意：打开输出前建议先确认电压/限流及安全天花板锁；关闭输出在只读模式下也允许。",
            json!({
                "on": { "type": "boolean", "description": "true=打开输出，false=关闭输出" }
            }),
            &["on"],
            false,
            true
        ),
        tool_def(
            "set_voltage_current",
            "下发电源设定电压 VSET (0x00) 和/或设定限流 ISET (0x01)。受 Rust 后端安全天花板锁硬拦截；仅在电源「数字或曲线界面」生效。",
            json!({
                "voltage_v": { "type": "number", "description": "目标电压，0.00 ~ 30.00 V（0.01V 步进）" },
                "current_a": { "type": "number", "description": "目标限流，0.00 ~ 10.10 A（0.01A 步进）" }
            }),
            &[],
            false,
            true
        ),
        tool_def(
            "set_protections",
            "设置电源硬件保护与定时参数：OVP(0~30.5V)、OCP(0~10.5A)、OPP(10~310W)、OTP(60~100℃)、DELAY(0~9999s)、REV(0~9999s)。",
            json!({
                "ovp_v": { "type": "number", "description": "过压保护 0.00 ~ 30.50 V（数字/曲线界面）" },
                "ocp_a": { "type": "number", "description": "过流保护 0.00 ~ 10.50 A（数字/曲线界面）" },
                "opp_watts": { "type": "integer", "description": "过功率保护 10 ~ 310 W（10W 步进，全界面有效）" },
                "otp_c": { "type": "integer", "description": "过温保护 60 ~ 100 ℃（10℃ 步进，全界面有效）" },
                "delay_s": { "type": "integer", "description": "延时输出 0 ~ 9999 s（数字/曲线界面）" },
                "rev_s": { "type": "integer", "description": "开关翻转周期 0 ~ 9999 s（数字/曲线界面）" }
            }),
            &[],
            false,
            false
        ),
        tool_def(
            "apply_preset",
            "按安全顺序（OVP → OCP → ISET → VSET）下发本地预设或自定义参数组，避免切换瞬间过冲或误触发保护。",
            json!({
                "preset_id": { "type": "string", "description": "可选，本地预设 ID 或名称（见 list_presets）" },
                "voltage_v": { "type": "number", "description": "未传 preset_id 时的目标电压 (V)" },
                "current_a": { "type": "number", "description": "未传 preset_id 时的目标电流 (A)" },
                "ovp_v": { "type": "number", "description": "可选过压保护 (V)，默认 voltage_v + 0.3V" },
                "ocp_a": { "type": "number", "description": "可选过流保护 (A)，默认 current_a + 0.25A" }
            }),
            &[],
            false,
            true
        ),
        tool_def(
            "reset_energy_counters",
            "清零累计电量 (mAh/mWh) 与峰值电流/峰值功率/最低阻抗记录。",
            json!({}),
            &[],
            false,
            false
        ),
        tool_def(
            "update_safety_guard",
            "更新 Rust 后端安全护栏配置（支持局部字段更新）：电压/电流天花板锁、连续通电超时断电、短路解除自动断电及告警阈值。",
            json!({
                "ceiling_lock_enabled": { "type": "boolean", "description": "是否启用电压/电流天花板硬锁" },
                "max_voltage_v": { "type": "number", "description": "安全电压上限 (0.10 ~ 30.00 V)" },
                "max_current_a": { "type": "number", "description": "安全电流上限 (0.05 ~ 10.10 A)" },
                "max_continuous_on_sec": { "type": "integer", "description": "连续输出超时自动断电秒数（0 表示禁用）" },
                "auto_off_on_short_cleared": { "type": "boolean", "description": "检测到短路解除 (CC→CV) 时是否自动断电" },
                "cleared_resistance_ohm": { "type": "number", "description": "判定短路解除的最小阻抗阈值 (Ω)" },
                "temp_warn_c": { "type": "number", "description": "机身温度预警值 (℃)" },
                "vin_low_warn_v": { "type": "number", "description": "输入欠压预警值 (V)" }
            }),
            &[],
            false,
            false
        ),
        tool_def(
            "lock_power_rail",
            "一键锁定待测嵌入式电源轨上限（如 0.8V/1.2V/1.8V/3.3V/5V/12V），启用 Rust 后端防过压硬锁，并默认同步拉紧设备 OVP 与起始注入电压。",
            json!({
                "max_voltage_v": { "type": "number", "description": "待测电源轨耐压上限 (V)，例如 1.2 / 1.8 / 3.3 / 5.0" },
                "max_current_a": { "type": "number", "description": "可选，同步设置安全电流上限 (A)" },
                "apply_to_device": { "type": "boolean", "description": "已连接设备时是否同步下发 OVP=rail+0.25V 和 VSET=min(rail,1.2V)（默认 true）" }
            }),
            &["max_voltage_v"],
            false,
            false
        ),
        tool_def(
            "start_pulse_injection",
            "启动 Rust 后端精准脉冲烧机（周期 ON/OFF），配合热成像仪或松香定位死短路故障点，防止大面积铺铜热扩散与烧断细走线。",
            json!({
                "voltage_v": { "type": "number", "description": "脉冲注入电压 (V)，受安全天花板拦截" },
                "current_a": { "type": "number", "description": "脉冲限流电流 (A)，受安全天花板拦截" },
                "on_ms": { "type": "integer", "description": "单轮导通时长 200..=15000 ms（默认 1000）" },
                "off_ms": { "type": "integer", "description": "单轮休止冷却时长 200..=30000 ms（默认 2000）" },
                "max_cycles": { "type": "integer", "description": "最大脉冲轮数，0 表示持续直至停止（默认 10）" }
            }),
            &["voltage_v", "current_a"],
            false,
            true
        ),
        tool_def(
            "start_current_ramp",
            "启动自动安全缓升：从低电流按步进温和抬升，达到目标发热功率 stop_at_power_w 或 end_a 后自动停靠保持输出，适合定位漏电发热点。",
            json!({
                "voltage_v": { "type": "number", "description": "缓升注入电压 (V)" },
                "start_a": { "type": "number", "description": "起始电流 (A)" },
                "end_a": { "type": "number", "description": "最高目标电流 (A)" },
                "step_a": { "type": "number", "description": "单步电流增量 (A，默认 0.2)" },
                "interval_ms": { "type": "integer", "description": "步进间隔 300..=30000 ms（默认 1500）" },
                "stop_at_power_w": { "type": "number", "description": "可选，达到该发热功率 (W) 自动停止抬流并保持" }
            }),
            &["voltage_v", "start_a", "end_a"],
            false,
            true
        ),
        tool_def(
            "stop_injection",
            "停止当前运行的脉冲烧机或自动缓升任务。",
            json!({
                "turn_off": { "type": "boolean", "description": "停止后是否同时关闭输出（默认 true）" }
            }),
            &[],
            false,
            false
        ),
        tool_def(
            "select_hw_preset_group",
            "切换电源本机中文界面参数列表 M0~M4 (0x09)。仅在电源处于「中文界面」时生效。",
            json!({
                "group": { "type": "integer", "description": "参数列表编号 0..=4" }
            }),
            &["group"],
            false,
            false
        ),
        tool_def(
            "write_hw_preset_group",
            "向电源本机中文界面参数列表 M0~M4 写入全部 6 项参数（电压/电流/OVP/OCP/关断电流/关断时间）。仅在「中文界面」有效。",
            json!({
                "group": { "type": "integer", "description": "参数列表编号 0..=4" },
                "voltage_v": { "type": "number", "description": "电压 0..=30 V" },
                "current_a": { "type": "number", "description": "电流 0..=10.1 A" },
                "ovp_v": { "type": "number", "description": "过压保护 0..=30.5 V" },
                "ocp_a": { "type": "number", "description": "过流保护 0..=10.5 A" },
                "cutoff_current_a": { "type": "number", "description": "关断电流 0..=10 A（默认 0）" },
                "cutoff_time_value": { "type": "integer", "description": "关断时间数值（秒/分 0..=60，时 0..=99，默认 0）" },
                "cutoff_time_unit": { "type": "string", "enum": ["seconds", "minutes", "hours"], "description": "关断时间单位（默认 minutes）" }
            }),
            &["group", "voltage_v", "current_a"],
            false,
            true
        ),
        tool_def(
            "send_raw_hex_frame",
            "发送自定义原始十六进制串口帧（如 A5 FF 00 00 FF 5A）并返回设备回传字节。需在 MCP 面板显式开启「允许发送原始 Hex 帧」，且同样受安全天花板拦截。",
            json!({
                "hex": { "type": "string", "description": "空格或逗号分隔的十六进制字节，例如 \"A5 FF 00 00 FF 5A\"" },
                "expect_ack": { "type": "boolean", "description": "是否等待 0x01 ACK（默认：0xFF 查询为 false，其余为 true）" }
            }),
            &["hex"],
            false,
            true
        ),
        tool_def(
            "update_mock_scenario",
            "在模拟电源模式下实时切换虚拟板卡负载（死短路/漏电/间歇性短路/正常板卡/开路）、模拟吹掉故障电容解除短路，或调整输入电压。",
            json!({
                "profile_kind": {
                    "type": "string",
                    "enum": ["open_circuit", "normal_board", "dead_short", "intermittent_short"],
                    "description": "可选，目标仿真负载类型"
                },
                "resistance_ohm": { "type": "number", "description": "dead_short 或 normal_board 的阻值 (Ω)" },
                "short_ohm": { "type": "number", "description": "intermittent_short 的短路阻值 (Ω)" },
                "normal_ohm": { "type": "number", "description": "intermittent_short 的正常阻值 (Ω)" },
                "trigger_short_cleared": { "type": "boolean", "description": "设为 true 立即模拟短路电容被吹掉（阻值跳变至 48Ω）" },
                "input_voltage_v": { "type": "number", "description": "模拟电源输入电压 Vin (5..=36 V)" }
            }),
            &[],
            false,
            false
        ),
        tool_def(
            "control_ui",
            "操控上位机桌面界面：切换主工作台页签（主控/短路烧机/本机预设/设置）、展开/收起底部调试抽屉（Hex/事件/仿真/MCP日志），或显示/隐藏置顶迷你悬浮窗 (Mini HUD)。",
            json!({
                "tab": { "type": "string", "enum": ["dashboard", "short", "hw_presets", "settings"], "description": "切换主页面标签" },
                "drawer": { "type": "string", "enum": ["open", "close"], "description": "展开或收起底部抽屉" },
                "drawer_tab": { "type": "string", "enum": ["hex", "events", "sim", "mcp"], "description": "切换底部抽屉页签" },
                "mini_hud": { "type": "string", "enum": ["open", "close", "toggle"], "description": "控制置顶迷你悬浮窗" }
            }),
            &[],
            false,
            false
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tools_schema_well_formed() {
        let tools = mcp_tools_schema();
        let arr = tools.as_array().expect("tools list must be an array");
        assert!(arr.len() >= 25);
        for t in arr {
            assert!(t.get("name").and_then(|v| v.as_str()).is_some());
            assert!(t.get("description").and_then(|v| v.as_str()).is_some());
            assert_eq!(
                t.pointer("/inputSchema/type").and_then(|v| v.as_str()),
                Some("object")
            );
        }
    }
}
