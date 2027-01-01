use std::sync::Arc;

use tauri::{AppHandle, State};

use crate::manager::{
    ChartDisplaySettings, ConnectSyncSettings, DeviceManager, HwGuardPatch, SafetyGuardConfig,
    ShadowOverrideOptions, ShadowOverrideResult, ThemeMode,
};
use crate::storage::save_csv_export;

use super::window::apply_native_window_theme;

#[tauri::command]
pub fn update_safety_guard(
    mgr: State<'_, Arc<DeviceManager>>,
    config: SafetyGuardConfig,
) -> SafetyGuardConfig {
    mgr.update_safety(config)
}

#[tauri::command]
pub fn export_csv_log(app: AppHandle, csv_content: String, prefix: String) -> Result<String, String> {
    save_csv_export(&app, &csv_content, &prefix)
}

#[tauri::command]
pub fn set_theme_mode(
    app: AppHandle,
    mgr: State<'_, Arc<DeviceManager>>,
    mode: ThemeMode,
) -> Result<ThemeMode, String> {
    let saved = mgr.set_theme_mode(mode)?;
    apply_native_window_theme(&app, saved);
    Ok(saved)
}

#[tauri::command]
pub fn update_connect_sync(
    mgr: State<'_, Arc<DeviceManager>>,
    config: ConnectSyncSettings,
) -> Result<ConnectSyncSettings, String> {
    mgr.update_connect_sync(config)
}

#[tauri::command]
pub fn update_chart_display(
    mgr: State<'_, Arc<DeviceManager>>,
    config: ChartDisplaySettings,
) -> Result<ChartDisplaySettings, String> {
    mgr.update_chart_display(config)
}

#[tauri::command]
pub fn save_and_sync_hw_guard(
    mgr: State<'_, Arc<DeviceManager>>,
    patch: HwGuardPatch,
) -> Result<ShadowOverrideResult, String> {
    mgr.save_and_sync_hw_guard(patch)
}

#[tauri::command]
pub fn override_device_with_shadow(
    mgr: State<'_, Arc<DeviceManager>>,
    options: Option<ShadowOverrideOptions>,
) -> Result<ShadowOverrideResult, String> {
    mgr.override_device_with_shadow(options.unwrap_or_default())
}
