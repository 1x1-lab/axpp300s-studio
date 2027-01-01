use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use super::McpLogEntry;

/// 审计日志保留天数（30 天）
pub(crate) const MCP_LOG_RETENTION_DAYS: u64 = 30;
pub(crate) const MCP_LOG_RETENTION_MS: u64 = MCP_LOG_RETENTION_DAYS * 24 * 60 * 60 * 1000;
/// 内存与磁盘最多保留的审计日志条数
pub(crate) const MAX_MCP_LOGS: usize = 1000;
/// 触发磁盘压缩清理的追加次数间隔
pub(crate) const COMPACT_EVERY_APPENDS: usize = 100;

const AUDIT_LOG_FILENAME: &str = "mcp_audit_logs.jsonl";

pub(crate) fn audit_log_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = fs::create_dir_all(&dir);
    Some(dir.join(AUDIT_LOG_FILENAME))
}

/// 从 JSONL 文件加载历史 MCP 审计日志，自动过滤超出保留期或超量记录；
/// 若存在过期、超量或损坏行，则在加载后自动重写压缩文件。
pub(crate) fn load_audit_logs(
    path: &Path,
    now_ms: u64,
    retention_ms: u64,
    max_entries: usize,
) -> VecDeque<McpLogEntry> {
    let Ok(content) = fs::read_to_string(path) else {
        return VecDeque::with_capacity(64);
    };

    let cutoff_ms = now_ms.saturating_sub(retention_ms);
    let mut entries = Vec::new();
    let mut needs_compact = false;

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        match serde_json::from_str::<McpLogEntry>(line) {
            Ok(entry) => {
                if entry.timestamp_ms >= cutoff_ms {
                    entries.push(entry);
                } else {
                    needs_compact = true;
                }
            }
            Err(_) => {
                // 跳过异常中断可能留下的残缺行，避免丢失其余历史记录
                needs_compact = true;
            }
        }
    }

    if entries.len() > max_entries {
        let excess = entries.len() - max_entries;
        entries.drain(..excess);
        needs_compact = true;
    }

    let deque: VecDeque<McpLogEntry> = entries.into_iter().collect();
    if needs_compact {
        let _ = rewrite_audit_logs(path, &deque);
    }
    deque
}

/// 将单条审计日志以 JSONL 格式追加落盘，立即刷出减少崩溃丢日志风险。
pub(crate) fn append_audit_log(path: &Path, entry: &McpLogEntry) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let line = serde_json::to_string(entry).map_err(|e| format!("序列化 MCP 审计日志失败: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| format!("打开 MCP 审计日志文件失败: {e}"))?;
    writeln!(file, "{line}").map_err(|e| format!("写入 MCP 审计日志失败: {e}"))?;
    file.flush()
        .map_err(|e| format!("刷新 MCP 审计日志失败: {e}"))
}

/// 全量压缩重写审计日志文件（保留期裁剪 / 容量上限回收）。
pub(crate) fn rewrite_audit_logs(path: &Path, logs: &VecDeque<McpLogEntry>) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let mut buf = String::with_capacity(logs.len().saturating_mul(160));
    for entry in logs {
        if let Ok(line) = serde_json::to_string(entry) {
            buf.push_str(&line);
            buf.push('\n');
        }
    }

    let tmp_path = path.with_extension("jsonl.tmp");
    fs::write(&tmp_path, &buf).map_err(|e| format!("写入临时审计日志文件失败: {e}"))?;
    if fs::rename(&tmp_path, path).is_err() {
        // Windows 上目标文件已存在时 rename 会失败，回退为覆盖写并清理临时文件
        let write_res = fs::write(path, &buf);
        let _ = fs::remove_file(&tmp_path);
        write_res.map_err(|e| format!("覆盖 MCP 审计日志文件失败: {e}"))?;
    }
    Ok(())
}

/// 清空磁盘上的审计日志文件。
pub(crate) fn clear_audit_logs(path: &Path) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    fs::write(path, "").map_err(|e| format!("清空 MCP 审计日志文件失败: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

    fn temp_log_path(tag: &str) -> PathBuf {
        let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "axpp300s_mcp_audit_{tag}_{}_{}.jsonl",
            std::process::id(),
            seq
        ))
    }

    fn make_entry(id: u64, timestamp_ms: u64, tool: &str) -> McpLogEntry {
        McpLogEntry {
            id,
            timestamp_ms,
            method: "tools/call".to_string(),
            tool_name: Some(tool.to_string()),
            summary: format!("调用 {tool}"),
            ok: true,
            duration_ms: 3,
            error: None,
        }
    }

    #[test]
    fn test_append_reload_and_clear_audit_logs() {
        let path = temp_log_path("roundtrip");
        let now = 2_000_000_000_000u64;

        append_audit_log(&path, &make_entry(1, now - 10_000, "get_status")).unwrap();
        append_audit_log(&path, &make_entry(2, now - 5_000, "get_alerts")).unwrap();

        let loaded = load_audit_logs(&path, now, MCP_LOG_RETENTION_MS, MAX_MCP_LOGS);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, 1);
        assert_eq!(loaded[1].tool_name.as_deref(), Some("get_alerts"));

        clear_audit_logs(&path).unwrap();
        let after_clear = load_audit_logs(&path, now, MCP_LOG_RETENTION_MS, MAX_MCP_LOGS);
        assert!(after_clear.is_empty());

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn test_load_prunes_expired_corrupt_and_excess_entries() {
        let path = temp_log_path("prune");
        let now = 2_000_000_000_000u64;
        let retention = 7 * 24 * 60 * 60 * 1000u64; // 7 天

        let expired = make_entry(1, now - retention - 1000, "old_tool");
        let valid_a = make_entry(2, now - 3000, "tool_a");
        let valid_b = make_entry(3, now - 2000, "tool_b");
        let valid_c = make_entry(4, now - 1000, "tool_c");

        let raw = format!(
            "{}\n{{corrupt json line\n{}\n{}\n{}\n",
            serde_json::to_string(&expired).unwrap(),
            serde_json::to_string(&valid_a).unwrap(),
            serde_json::to_string(&valid_b).unwrap(),
            serde_json::to_string(&valid_c).unwrap(),
        );
        fs::write(&path, raw).unwrap();

        // 限制最多保留 2 条，应当只保留最新的 valid_b 和 valid_c 并同步压缩文件
        let loaded = load_audit_logs(&path, now, retention, 2);
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].id, 3);
        assert_eq!(loaded[1].id, 4);

        // 文件已被压缩为仅 2 行合法 JSONL
        let compacted = fs::read_to_string(&path).unwrap();
        assert_eq!(compacted.lines().count(), 2);

        let _ = fs::remove_file(&path);
    }
}
