use serde_json::{json, Value};

use super::tools::arg_str;

pub(crate) fn mcp_prompts_list() -> Value {
    json!([
        {
            "name": "investigate-issue",
            "description": "系统排查当前被测板供电异常、限流、掉压、过温或串口通信问题",
            "arguments": [
                {
                    "name": "symptom",
                    "description": "可选，描述用户观察到的现象（例如：上电立刻掉压 / 频繁断电 / 命令无响应）",
                    "required": false
                }
            ]
        },
        {
            "name": "safe-short-circuit-hunt",
            "description": "按安全规范执行嵌入式主板短路定位流程（锁定电源轨天花板 → 测阻抗 → 缓升或脉冲烧机 → 监测 CC→CV 解除）",
            "arguments": [
                {
                    "name": "rail_voltage",
                    "description": "待测电源轨额定电压，例如 3.3V / 1.8V / 1.2V / 5V",
                    "required": true
                }
            ]
        },
        {
            "name": "diagnose-comm-failure",
            "description": "排查 AX PP300S 串口连接失败、波特率不匹配、ACK 超时或界面模式不匹配问题",
            "arguments": []
        }
    ])
}

pub(crate) fn get_prompt(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "investigate-issue" => {
            let symptom = arg_str(args, "symptom").unwrap_or("请全面体检当前电源与被测板状态");
            Ok(json!({
                "description": "AX PP300S 上位机与被测板综合问题排查",
                "messages": [{
                    "role": "user",
                    "content": {
                        "type": "text",
                        "text": format!(
                            "请使用 AX PP300S Studio 的只读诊断工具排查以下问题：{symptom}\n\
                             建议步骤：\n\
                             1. 调用 `get_status` 和 `diagnose_short_circuit` 获取当前电压/电流/功率/等效阻抗/CV-CC/安全护栏状态。\n\
                             2. 调用 `analyze_telemetry(window_sec=120)` 检查近期波动与自动异常检测结论。\n\
                             3. 调用 `get_alerts` 与 `get_hex_logs` 查看告警历史与最近控制帧/ACK 交互。\n\
                             4. 调用 `get_comm_diagnostics` 排除串口丢包或界面模式不匹配。\n\
                             5. 汇总根因判断，并在执行任何改变输出电压/电流的操作前说明风险与安全护栏设置。"
                        )
                    }
                }]
            }))
        }
        "safe-short-circuit-hunt" => {
            let rail = arg_str(args, "rail_voltage").unwrap_or("3.3V");
            Ok(json!({
                "description": "嵌入式电源轨安全短路排查流程",
                "messages": [{
                    "role": "user",
                    "content": {
                        "type": "text",
                        "text": format!(
                            "我需要排查一条额定耐压 {rail} 的嵌入式电源轨短路。请严格遵循安全规范协助操作 AX PP300S：\n\
                             1. 先调用 `get_status` 检查连接状态和当前输出状态。\n\
                             2. 调用 `lock_power_rail` 锁定该电源轨安全电压天花板，防止误设高压损坏芯片。\n\
                             3. 用低电压（≤1.0V 或不超过轨压）+ 小电流（如 0.3A~0.5A）短时试探上电，调用 `wait_and_sample` 测算等效短路阻抗 R_eq。\n\
                             4. 根据 `diagnose_short_circuit` 结论：若为 <1Ω 死短路，建议脉冲烧机 `start_pulse_injection` 配合热成像/松香定位；若为 1~15Ω 漏电，使用 `start_current_ramp` 缓升至目标热功率（如 1.0~1.5W）。\n\
                             5. 密切关注告警与 CC→CV 短路解除事件，必要时随时调用 `emergency_stop`。"
                        )
                    }
                }]
            }))
        }
        "diagnose-comm-failure" => Ok(json!({
            "description": "AX PP300S 串口协议与通信故障排查",
            "messages": [{
                "role": "user",
                "content": {
                    "type": "text",
                    "text": "请排查 AX PP300S 串口通信问题：\n\
                             1. 调用 `list_serial_ports` 确认是否识别到 CH340 串口。\n\
                             2. 调用 `get_comm_diagnostics` 和 `get_hex_logs(include_telemetry_polls=false)` 检查轮询超时、ACK 失败与原始帧。\n\
                             3. 若出现 0x00~0x05 无 ACK，提示用户检查电源屏幕是否处于「数字或曲线界面」；若 0x09~0x4F 无 ACK，提示切换到「中文界面」。\n\
                             4. 如需确认波特率，可调用 `probe_port_baud` 自动探测。"
                }
            }]
        })),
        other => Err(format!("Unknown prompt: {other}")),
    }
}
