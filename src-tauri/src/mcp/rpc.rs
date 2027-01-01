use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde_json::{json, Value};
use tauri::AppHandle;

use crate::manager::DeviceManager;

use super::prompts::{get_prompt, mcp_prompts_list};
use super::resources::{mcp_resources_list, read_resource};
use super::tools::{execute_tool, mcp_tools_schema, ToolOutcome};
use super::{record_mcp_log, McpRuntimeState, SERVER_NAME, SERVER_VERSION};

pub(crate) fn contains_initialize(val: &Value) -> bool {
    match val {
        Value::Object(map) => map.get("method").and_then(|m| m.as_str()) == Some("initialize"),
        Value::Array(arr) => arr.iter().any(contains_initialize),
        _ => false,
    }
}

pub(crate) fn jsonrpc_ok(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result,
    })
}

pub(crate) fn jsonrpc_error(id: Value, code: i64, message: String) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
        }
    })
}

pub(crate) fn dispatch_jsonrpc_value(
    val: &Value,
    app: &AppHandle,
    device_mgr: &Arc<DeviceManager>,
    state: &Arc<Mutex<McpRuntimeState>>,
    seq: &Arc<AtomicU64>,
    stop_flag: &AtomicBool,
) -> Option<Value> {
    match val {
        Value::Array(items) => {
            if items.is_empty() {
                return Some(jsonrpc_error(
                    Value::Null,
                    -32600,
                    "Invalid Request: empty batch".to_string(),
                ));
            }
            let mut responses = Vec::new();
            for item in items {
                if let Some(r) =
                    dispatch_single_rpc(item, app, device_mgr, state, seq, stop_flag)
                {
                    responses.push(r);
                }
            }
            if responses.is_empty() {
                None
            } else {
                Some(Value::Array(responses))
            }
        }
        Value::Object(_) => dispatch_single_rpc(val, app, device_mgr, state, seq, stop_flag),
        _ => Some(jsonrpc_error(
            Value::Null,
            -32600,
            "Invalid Request: expected JSON object or batch array".to_string(),
        )),
    }
}

fn dispatch_single_rpc(
    req: &Value,
    app: &AppHandle,
    device_mgr: &Arc<DeviceManager>,
    state: &Arc<Mutex<McpRuntimeState>>,
    seq: &Arc<AtomicU64>,
    stop_flag: &AtomicBool,
) -> Option<Value> {
    let Some(obj) = req.as_object() else {
        return Some(jsonrpc_error(
            Value::Null,
            -32600,
            "Invalid Request".to_string(),
        ));
    };

    let id = obj.get("id").cloned();
    let Some(method) = obj.get("method").and_then(|m| m.as_str()) else {
        return id.map(|i| jsonrpc_error(i, -32600, "Missing method".to_string()));
    };
    let params = obj.get("params").cloned().unwrap_or_else(|| json!({}));

    // 通知类消息无需响应
    if id.is_none() || method.starts_with("notifications/") {
        return None;
    }
    let id_val = id.unwrap();
    let started = Instant::now();

    match method {
        "initialize" => {
            let requested_ver = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-03-26");
            let negotiated = match requested_ver {
                "2025-06-18" | "2025-03-26" | "2024-11-05" => requested_ver,
                _ => "2025-03-26",
            };
            let client_name = params
                .pointer("/clientInfo/name")
                .and_then(|v| v.as_str())
                .unwrap_or("unknown-client");

            record_mcp_log(
                app,
                state,
                seq,
                "initialize",
                None,
                format!("客户端连接: {client_name} (协议 {negotiated})"),
                true,
                started.elapsed().as_millis() as u64,
                None,
            );

            Some(jsonrpc_ok(
                id_val,
                json!({
                    "protocolVersion": negotiated,
                    "capabilities": {
                        "tools": { "listChanged": false },
                        "resources": { "subscribe": false, "listChanged": false },
                        "prompts": { "listChanged": false }
                    },
                    "serverInfo": {
                        "name": SERVER_NAME,
                        "version": SERVER_VERSION
                    },
                    "instructions": server_instructions()
                }),
            ))
        }

        "ping" => Some(jsonrpc_ok(id_val, json!({}))),

        "tools/list" => Some(jsonrpc_ok(id_val, json!({ "tools": mcp_tools_schema() }))),

        "tools/call" => {
            let Some(tool_name) = params.get("name").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(
                    id_val,
                    -32602,
                    "Missing tool name in tools/call".to_string(),
                ));
            };
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

            let settings = state.lock().unwrap().settings.clone();
            let outcome = execute_tool(tool_name, &args, &settings, app, device_mgr, stop_flag);
            let elapsed_ms = started.elapsed().as_millis() as u64;

            match outcome {
                ToolOutcome::Ok { data, summary } => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "tools/call",
                        Some(tool_name.to_string()),
                        summary,
                        true,
                        elapsed_ms,
                        None,
                    );
                    let text =
                        serde_json::to_string_pretty(&data).unwrap_or_else(|_| data.to_string());
                    Some(jsonrpc_ok(
                        id_val,
                        json!({
                            "content": [{ "type": "text", "text": text }],
                            "isError": false
                        }),
                    ))
                }
                ToolOutcome::ToolError { message, summary } => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "tools/call",
                        Some(tool_name.to_string()),
                        summary,
                        false,
                        elapsed_ms,
                        Some(message.clone()),
                    );
                    Some(jsonrpc_ok(
                        id_val,
                        json!({
                            "content": [{ "type": "text", "text": message }],
                            "isError": true
                        }),
                    ))
                }
                ToolOutcome::InvalidParams(msg) => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "tools/call",
                        Some(tool_name.to_string()),
                        format!("参数错误: {msg}"),
                        false,
                        elapsed_ms,
                        Some(msg.clone()),
                    );
                    Some(jsonrpc_error(id_val, -32602, msg))
                }
            }
        }

        "resources/list" => Some(jsonrpc_ok(
            id_val,
            json!({ "resources": mcp_resources_list() }),
        )),

        "resources/read" => {
            let Some(uri) = params.get("uri").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(
                    id_val,
                    -32602,
                    "Missing resource uri".to_string(),
                ));
            };
            match read_resource(uri, device_mgr) {
                Ok((mime, text)) => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "resources/read",
                        None,
                        format!("读取资源 {uri}"),
                        true,
                        started.elapsed().as_millis() as u64,
                        None,
                    );
                    Some(jsonrpc_ok(
                        id_val,
                        json!({
                            "contents": [{
                                "uri": uri,
                                "mimeType": mime,
                                "text": text
                            }]
                        }),
                    ))
                }
                Err(msg) => Some(jsonrpc_error(id_val, -32002, msg)),
            }
        }

        "prompts/list" => Some(jsonrpc_ok(
            id_val,
            json!({ "prompts": mcp_prompts_list() }),
        )),

        "prompts/get" => {
            let Some(name) = params.get("name").and_then(|v| v.as_str()) else {
                return Some(jsonrpc_error(
                    id_val,
                    -32602,
                    "Missing prompt name".to_string(),
                ));
            };
            let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            match get_prompt(name, &args) {
                Ok(val) => {
                    record_mcp_log(
                        app,
                        state,
                        seq,
                        "prompts/get",
                        Some(name.to_string()),
                        format!("获取提示词模板 {name}"),
                        true,
                        started.elapsed().as_millis() as u64,
                        None,
                    );
                    Some(jsonrpc_ok(id_val, val))
                }
                Err(msg) => Some(jsonrpc_error(id_val, -32602, msg)),
            }
        }

        other => Some(jsonrpc_error(
            id_val,
            -32601,
            format!("Method not found: {other}"),
        )),
    }
}

fn server_instructions() -> &'static str {
    "AX PP300S Studio 嵌入式短路调试编程电源上位机 MCP 服务。\n\
     1. 调查问题优先使用只读工具：get_status、analyze_telemetry、diagnose_short_circuit、get_alerts、get_hex_logs、get_comm_diagnostics、wait_and_sample。\n\
     2. 操作真实电源前务必确认安全天花板（lock_power_rail / update_safety_guard），严禁对低耐压芯片电源轨直接下发高压。\n\
     3. 紧急情况随时调用 emergency_stop（最高优先级插队发送 0x08 OFF 并中止烧机任务，即使处于只读模式也始终允许）。\n\
     4. AX PP300 协议注意：VSET/ISET/OVP/OCP/DELAY/REV (0x00~0x05) 仅在电源「数字或曲线界面」生效；5 组参数列表 (0x09~0x4F) 仅在「中文界面」生效；OPP/OTP/ON-OFF/0xFF 查询全界面有效。"
}
