use tauri::State;

use crate::mcp::{McpLogEntry, McpServerManager, McpServerStatus};
use crate::storage::McpSettings;

#[tauri::command]
pub fn get_mcp_status(mcp: State<'_, McpServerManager>) -> McpServerStatus {
    mcp.status()
}

#[tauri::command]
pub fn update_mcp_settings(
    mcp: State<'_, McpServerManager>,
    settings: McpSettings,
) -> Result<McpServerStatus, String> {
    mcp.update_settings(settings)
}

#[tauri::command]
pub fn get_mcp_logs(mcp: State<'_, McpServerManager>) -> Vec<McpLogEntry> {
    mcp.logs()
}

#[tauri::command]
pub fn clear_mcp_logs(mcp: State<'_, McpServerManager>) {
    mcp.clear_logs();
}
