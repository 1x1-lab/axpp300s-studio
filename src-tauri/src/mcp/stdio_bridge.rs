use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

use serde_json::Value;
use url::Url;

use crate::storage::DEFAULT_MCP_PORT;

use super::rpc::jsonrpc_error;

/// 供仅支持 stdio 传输的 MCP 客户端调用：
/// `axpp300s-studio.exe --mcp-stdio [--port 19300] [--url http://127.0.0.1:19300/mcp]`
pub fn run_stdio_bridge(args: &[String]) -> i32 {
    let target_url = resolve_bridge_url(args);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(30)))
        .build()
        .into();

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let mut session_id: Option<String> = None;

    for line_res in BufReader::new(stdin.lock()).lines() {
        let Ok(line) = line_res else {
            break;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match http_post_mcp(&agent, &target_url, trimmed, session_id.as_deref()) {
            Ok((status_code, new_sid, resp_body)) => {
                if let Some(sid) = new_sid {
                    session_id = Some(sid);
                }
                if status_code == 202 || resp_body.trim().is_empty() {
                    continue;
                }
                let single_line = resp_body.replace(['\r', '\n'], " ");
                if writeln!(out, "{single_line}").is_err() || out.flush().is_err() {
                    break;
                }
            }
            Err(err_msg) => {
                if let Ok(req_val) = serde_json::from_str::<Value>(trimmed) {
                    if let Some(id) = req_val.get("id").cloned() {
                        let rpc_err = jsonrpc_error(
                            id,
                            -32000,
                            format!(
                                "无法连接到运行中的 AX PP300S Studio ({target_url}): {err_msg}。请先启动上位机桌面软件并确认「MCP AI 服务」已开启。"
                            ),
                        );
                        let _ = writeln!(out, "{rpc_err}");
                        let _ = out.flush();
                    }
                }
            }
        }
    }
    0
}

fn resolve_bridge_url(args: &[String]) -> String {
    let mut port = DEFAULT_MCP_PORT;
    let mut custom_url = std::env::var("AXPP300S_MCP_URL").ok();

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--port" => {
                if let Some(p) = args.get(i + 1).and_then(|s| s.parse::<u16>().ok()) {
                    port = p;
                    i += 1;
                }
            }
            "--url" | "--mcp-url" => {
                if let Some(u) = args.get(i + 1) {
                    custom_url = Some(u.clone());
                    i += 1;
                }
            }
            _ => {}
        }
        i += 1;
    }

    if let Some(raw) = custom_url {
        if let Some(normalized) = normalize_http_url(&raw) {
            return normalized;
        }
    }
    format!("http://127.0.0.1:{port}/mcp")
}

fn normalize_http_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let mut parsed = Url::parse(trimmed).ok()?;
    if parsed.scheme() != "http" || parsed.host_str().is_none() {
        return None;
    }
    if parsed.path() == "/" && !trimmed.ends_with('/') {
        parsed.set_path("/mcp");
    }
    Some(parsed.to_string())
}

fn http_post_mcp(
    agent: &ureq::Agent,
    url: &str,
    body: &str,
    session_id: Option<&str>,
) -> Result<(u16, Option<String>, String), String> {
    let mut req = agent
        .post(url)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json, text/event-stream");
    if let Some(sid) = session_id {
        req = req.header("Mcp-Session-Id", sid);
    }

    let mut resp = req.send(body).map_err(|e| e.to_string())?;
    let status_code = resp.status().as_u16();
    let resp_sid = resp
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string());
    let body_text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| format!("读取 HTTP 响应失败: {e}"))?;

    Ok((status_code, resp_sid, body_text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_http_url() {
        assert_eq!(
            normalize_http_url("http://127.0.0.1:19300/mcp"),
            Some("http://127.0.0.1:19300/mcp".to_string())
        );
        assert_eq!(
            normalize_http_url("http://127.0.0.1:19300"),
            Some("http://127.0.0.1:19300/mcp".to_string())
        );
        assert_eq!(normalize_http_url("https://example.com/mcp"), None);
    }
}
