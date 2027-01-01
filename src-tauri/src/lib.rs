mod manager;
mod mcp;
mod mock_device;
mod protocol;
mod storage;
mod transport;

use std::sync::Arc;

use tauri::{
    window::Color, AppHandle, Emitter, Manager, State, Theme, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

use crate::manager::{
    AppSnapshot, ChartDisplaySettings, ConnectSyncSettings, ConnectionStatus, DeviceManager,
    HwGuardPatch, PulseConfig, RampConfig, SafetyGuardConfig, ShadowOverrideOptions,
    ShadowOverrideResult, ThemeMode,
};
use crate::mcp::{McpLogEntry, McpServerManager, McpServerStatus};
use crate::mock_device::MockScenarioUpdate;
use crate::protocol::AxCommand;
use crate::storage::{save_csv_export, HwPresetGroup, LocalPreset, McpSettings, ShadowSettings};
use crate::transport::{list_ports, probe_baud_rate, PortInfo};

pub fn run_mcp_stdio(args: &[String]) -> i32 {
    mcp::run_stdio_bridge(args)
}

#[tauri::command]
fn list_serial_ports() -> Vec<PortInfo> {
    list_ports()
}

#[tauri::command]
async fn probe_port_baud(port_name: String) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || probe_baud_rate(&port_name))
        .await
        .map_err(|e| format!("探测任务异常: {e}"))?
}

#[tauri::command]
fn get_app_snapshot(mgr: State<'_, Arc<DeviceManager>>) -> AppSnapshot {
    mgr.snapshot()
}

#[tauri::command]
fn connect_serial(
    mgr: State<'_, Arc<DeviceManager>>,
    port_name: String,
    baud_rate: u32,
) -> Result<ConnectionStatus, String> {
    mgr.connect_serial(port_name, baud_rate)
}

#[tauri::command]
fn connect_mock(mgr: State<'_, Arc<DeviceManager>>) -> Result<ConnectionStatus, String> {
    mgr.connect_mock()
}

#[tauri::command]
fn disconnect_device(mgr: State<'_, Arc<DeviceManager>>) -> ConnectionStatus {
    mgr.disconnect()
}

#[tauri::command]
fn set_output(mgr: State<'_, Arc<DeviceManager>>, on: bool) -> Result<(), String> {
    mgr.send_command(AxCommand::SetOutput(on))
}

#[tauri::command]
fn emergency_stop(mgr: State<'_, Arc<DeviceManager>>) -> Result<(), String> {
    mgr.emergency_stop()
}

#[tauri::command]
fn set_voltage_mv(mgr: State<'_, Arc<DeviceManager>>, voltage_mv: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetVoltage(voltage_mv / 10))
}

#[tauri::command]
fn set_current_ma(mgr: State<'_, Arc<DeviceManager>>, current_ma: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetCurrent(current_ma / 10))
}

#[tauri::command]
fn set_ovp_mv(mgr: State<'_, Arc<DeviceManager>>, ovp_mv: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetOvp(ovp_mv / 10))
}

#[tauri::command]
fn set_ocp_ma(mgr: State<'_, Arc<DeviceManager>>, ocp_ma: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetOcp(ocp_ma / 10))
}

#[tauri::command]
fn set_opp_watts(mgr: State<'_, Arc<DeviceManager>>, watts: u16) -> Result<(), String> {
    mgr.set_opp_watts(watts)
}

#[tauri::command]
fn set_otp_c(mgr: State<'_, Arc<DeviceManager>>, temp_c: u16) -> Result<(), String> {
    mgr.set_otp_c(temp_c)
}

#[tauri::command]
fn set_delay_s(mgr: State<'_, Arc<DeviceManager>>, seconds: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetDelay(seconds))
}

#[tauri::command]
fn set_rev_s(mgr: State<'_, Arc<DeviceManager>>, seconds: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetRev(seconds))
}

#[tauri::command]
fn apply_quick_preset(mgr: State<'_, Arc<DeviceManager>>, preset: LocalPreset) -> Result<(), String> {
    mgr.apply_quick_preset(preset)
}

#[tauri::command]
fn select_hw_preset_group(mgr: State<'_, Arc<DeviceManager>>, group: u8) -> Result<(), String> {
    mgr.send_command(AxCommand::SelectPresetList(group))
}

#[tauri::command]
fn write_hw_preset_group(
    mgr: State<'_, Arc<DeviceManager>>,
    group: HwPresetGroup,
) -> Result<ShadowSettings, String> {
    mgr.write_hw_preset_group(group)
}

#[tauri::command]
fn update_safety_guard(
    mgr: State<'_, Arc<DeviceManager>>,
    config: SafetyGuardConfig,
) -> SafetyGuardConfig {
    mgr.update_safety(config)
}

#[tauri::command]
fn set_poll_rate_hz(mgr: State<'_, Arc<DeviceManager>>, hz: u8) -> u8 {
    mgr.set_poll_hz(hz)
}

#[tauri::command]
fn reset_energy_counters(mgr: State<'_, Arc<DeviceManager>>) {
    mgr.reset_energy();
}

#[tauri::command]
fn start_pulse_injection(
    mgr: State<'_, Arc<DeviceManager>>,
    config: PulseConfig,
) -> Result<(), String> {
    mgr.start_pulse(config)
}

#[tauri::command]
fn start_current_ramp(
    mgr: State<'_, Arc<DeviceManager>>,
    config: RampConfig,
) -> Result<(), String> {
    mgr.start_ramp(config)
}

#[tauri::command]
fn stop_injection(mgr: State<'_, Arc<DeviceManager>>, turn_off: bool) {
    mgr.stop_injection(turn_off);
}

#[tauri::command]
fn send_raw_hex_frame(
    mgr: State<'_, Arc<DeviceManager>>,
    bytes: Vec<u8>,
    expect_ack: bool,
) -> Result<String, String> {
    mgr.send_raw_hex(bytes, expect_ack)
}

#[tauri::command]
fn update_mock_scenario(
    mgr: State<'_, Arc<DeviceManager>>,
    update: MockScenarioUpdate,
) -> Result<(), String> {
    mgr.update_mock(update)
}

#[tauri::command]
fn save_local_presets(
    mgr: State<'_, Arc<DeviceManager>>,
    presets: Vec<LocalPreset>,
) -> Result<Vec<LocalPreset>, String> {
    mgr.save_presets(presets)
}

#[tauri::command]
fn export_csv_log(app: AppHandle, csv_content: String, prefix: String) -> Result<String, String> {
    save_csv_export(&app, &csv_content, &prefix)
}

fn resolve_hud_bg_color(app: &AppHandle, mode: ThemeMode) -> Color {
    let is_light = match mode {
        ThemeMode::Light => true,
        ThemeMode::Dark => false,
        ThemeMode::System => app
            .get_webview_window("main")
            .and_then(|w| w.theme().ok())
            .map(|t| t == Theme::Light)
            .unwrap_or(false),
    };
    if is_light {
        Color(248, 249, 251, 255)
    } else {
        Color(9, 10, 13, 255)
    }
}

fn apply_native_window_theme(app: &AppHandle, mode: ThemeMode) {
    let tauri_theme = match mode {
        ThemeMode::System => None,
        ThemeMode::Light => Some(Theme::Light),
        ThemeMode::Dark => Some(Theme::Dark),
    };
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.set_theme(tauri_theme);
    }
    if let Some(hud) = app.get_webview_window("mini-hud") {
        let _ = hud.set_theme(tauri_theme);
        let _ = hud.set_background_color(Some(resolve_hud_bg_color(app, mode)));
    }
}

#[tauri::command]
fn set_theme_mode(
    app: AppHandle,
    mgr: State<'_, Arc<DeviceManager>>,
    mode: ThemeMode,
) -> Result<ThemeMode, String> {
    let saved = mgr.set_theme_mode(mode)?;
    apply_native_window_theme(&app, saved);
    Ok(saved)
}

#[tauri::command]
fn update_connect_sync(
    mgr: State<'_, Arc<DeviceManager>>,
    config: ConnectSyncSettings,
) -> Result<ConnectSyncSettings, String> {
    mgr.update_connect_sync(config)
}

#[tauri::command]
fn update_chart_display(
    mgr: State<'_, Arc<DeviceManager>>,
    config: ChartDisplaySettings,
) -> Result<ChartDisplaySettings, String> {
    mgr.update_chart_display(config)
}

#[tauri::command]
fn save_and_sync_hw_guard(
    mgr: State<'_, Arc<DeviceManager>>,
    patch: HwGuardPatch,
) -> Result<ShadowOverrideResult, String> {
    mgr.save_and_sync_hw_guard(patch)
}

#[tauri::command]
fn override_device_with_shadow(
    mgr: State<'_, Arc<DeviceManager>>,
    options: Option<ShadowOverrideOptions>,
) -> Result<ShadowOverrideResult, String> {
    mgr.override_device_with_shadow(options.unwrap_or_default())
}

#[tauri::command]
fn get_mcp_status(mcp: State<'_, McpServerManager>) -> McpServerStatus {
    mcp.status()
}

#[tauri::command]
fn update_mcp_settings(
    mcp: State<'_, McpServerManager>,
    settings: McpSettings,
) -> Result<McpServerStatus, String> {
    mcp.update_settings(settings)
}

#[tauri::command]
fn get_mcp_logs(mcp: State<'_, McpServerManager>) -> Vec<McpLogEntry> {
    mcp.logs()
}

#[tauri::command]
fn clear_mcp_logs(mcp: State<'_, McpServerManager>) {
    mcp.clear_logs();
}

pub(crate) fn set_mini_hud_visible(app: &AppHandle, target: Option<bool>) -> Result<bool, String> {
    let current_theme = app
        .try_state::<Arc<DeviceManager>>()
        .map(|m| m.get_theme_mode())
        .unwrap_or(ThemeMode::System);

    if let Some(win) = app.get_webview_window("mini-hud") {
        let visible = win.is_visible().unwrap_or(false);
        let next = target.unwrap_or(!visible);
        if !next {
            win.hide().map_err(|e| format!("隐藏悬浮窗失败: {e}"))?;
            let _ = app.emit("mini-hud-state", false);
            return Ok(false);
        } else {
            apply_native_window_theme(app, current_theme);
            win.show().map_err(|e| format!("显示悬浮窗失败: {e}"))?;
            let _ = win.set_always_on_top(true);
            let _ = win.set_focus();
            let _ = app.emit("mini-hud-state", true);
            return Ok(true);
        }
    }

    if target == Some(false) {
        let _ = app.emit("mini-hud-state", false);
        return Ok(false);
    }

    let hud_bg = resolve_hud_bg_color(app, current_theme);
    let mut builder = WebviewWindowBuilder::new(app, "mini-hud", WebviewUrl::App("index.html".into()))
        .title("AX PP300S Mini HUD")
        .inner_size(368.0, 162.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .skip_taskbar(false)
        .background_color(hud_bg);

    builder = match current_theme {
        ThemeMode::Light => builder.theme(Some(Theme::Light)),
        ThemeMode::Dark => builder.theme(Some(Theme::Dark)),
        ThemeMode::System => builder.theme(None),
    };

    let hud = builder
        .build()
        .map_err(|e| format!("创建迷你悬浮窗失败: {e}"))?;

    let app_for_event = app.clone();
    let hud_for_event = hud.clone();
    hud.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            let _ = hud_for_event.hide();
            let _ = app_for_event.emit("mini-hud-state", false);
        }
    });

    let _ = app.emit("mini-hud-state", true);
    Ok(true)
}

#[tauri::command]
async fn toggle_mini_hud(app: AppHandle) -> Result<bool, String> {
    set_mini_hud_visible(&app, None)
}

#[tauri::command]
async fn hide_mini_hud(app: AppHandle) -> Result<(), String> {
    let _ = set_mini_hud_visible(&app, Some(false))?;
    Ok(())
}

#[tauri::command]
fn is_mini_hud_open(app: AppHandle) -> bool {
    app.get_webview_window("mini-hud")
        .and_then(|w| w.is_visible().ok())
        .unwrap_or(false)
}

#[tauri::command]
async fn toggle_fullscreen(app: AppHandle) -> Result<bool, String> {
    let win = app
        .get_webview_window("main")
        .ok_or_else(|| "未找到主窗口".to_string())?;
    let next = !win.is_fullscreen().unwrap_or(false);
    win.set_fullscreen(next)
        .map_err(|e| format!("切换全屏失败: {e}"))?;
    Ok(next)
}

#[tauri::command]
fn is_fullscreen(app: AppHandle) -> bool {
    app.get_webview_window("main")
        .and_then(|w| w.is_fullscreen().ok())
        .unwrap_or(false)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let mgr = Arc::new(DeviceManager::new(app.handle().clone()));
            let initial_theme = mgr.get_theme_mode();
            let mcp_mgr = McpServerManager::new(app.handle().clone(), Arc::clone(&mgr));
            app.manage(mgr);
            app.manage(mcp_mgr);
            apply_native_window_theme(app.handle(), initial_theme);
            if let Some(main_win) = app.get_webview_window("main") {
                let app_handle = app.handle().clone();
                main_win.on_window_event(move |event| {
                    match event {
                        WindowEvent::CloseRequested { .. } => {
                            if let Some(mcp_state) = app_handle.try_state::<McpServerManager>() {
                                mcp_state.shutdown();
                            }
                            app_handle.exit(0);
                        }
                        WindowEvent::ThemeChanged(new_theme) => {
                            if let Some(mgr) = app_handle.try_state::<Arc<DeviceManager>>() {
                                if mgr.get_theme_mode() == ThemeMode::System {
                                    if let Some(hud) = app_handle.get_webview_window("mini-hud") {
                                        let bg = if *new_theme == Theme::Light {
                                            Color(248, 249, 251, 255)
                                        } else {
                                            Color(9, 10, 13, 255)
                                        };
                                        let _ = hud.set_background_color(Some(bg));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            list_serial_ports,
            probe_port_baud,
            get_app_snapshot,
            connect_serial,
            connect_mock,
            disconnect_device,
            set_output,
            emergency_stop,
            set_voltage_mv,
            set_current_ma,
            set_ovp_mv,
            set_ocp_ma,
            set_opp_watts,
            set_otp_c,
            set_delay_s,
            set_rev_s,
            apply_quick_preset,
            select_hw_preset_group,
            write_hw_preset_group,
            update_safety_guard,
            set_poll_rate_hz,
            reset_energy_counters,
            start_pulse_injection,
            start_current_ramp,
            stop_injection,
            send_raw_hex_frame,
            update_mock_scenario,
            save_local_presets,
            export_csv_log,
            set_theme_mode,
            update_connect_sync,
            update_chart_display,
            save_and_sync_hw_guard,
            override_device_with_shadow,
            get_mcp_status,
            update_mcp_settings,
            get_mcp_logs,
            clear_mcp_logs,
            toggle_mini_hud,
            hide_mini_hud,
            is_mini_hud_open,
            toggle_fullscreen,
            is_fullscreen,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AX PP300S Studio");
}
