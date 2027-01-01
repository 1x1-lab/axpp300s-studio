mod commands;
mod manager;
mod mcp;
mod mock_device;
mod protocol;
mod storage;
mod transport;

use std::sync::Arc;

use tauri::{Manager, Theme, WindowEvent};

pub(crate) use crate::commands::window::set_mini_hud_visible;
use crate::commands::window::{apply_native_window_theme, hud_bg_for_light};
use crate::manager::{DeviceManager, ThemeMode};
use crate::mcp::McpServerManager;

pub fn run_mcp_stdio(args: &[String]) -> i32 {
    mcp::run_stdio_bridge(args)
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
                main_win.on_window_event(move |event| match event {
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
                                    let _ = hud.set_background_color(Some(hud_bg_for_light(
                                        *new_theme == Theme::Light,
                                    )));
                                }
                            }
                        }
                    }
                    _ => {}
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::device::list_serial_ports,
            commands::device::probe_port_baud,
            commands::device::get_app_snapshot,
            commands::device::connect_serial,
            commands::device::connect_mock,
            commands::device::disconnect_device,
            commands::device::set_output,
            commands::device::emergency_stop,
            commands::device::set_voltage_mv,
            commands::device::set_current_ma,
            commands::device::set_ovp_mv,
            commands::device::set_ocp_ma,
            commands::device::set_opp_watts,
            commands::device::set_otp_c,
            commands::device::set_delay_s,
            commands::device::set_rev_s,
            commands::device::apply_quick_preset,
            commands::device::select_hw_preset_group,
            commands::device::write_hw_preset_group,
            commands::device::set_poll_rate_hz,
            commands::device::reset_energy_counters,
            commands::device::start_pulse_injection,
            commands::device::start_current_ramp,
            commands::device::stop_injection,
            commands::device::send_raw_hex_frame,
            commands::device::update_mock_scenario,
            commands::device::save_local_presets,
            commands::settings::update_safety_guard,
            commands::settings::export_csv_log,
            commands::settings::set_theme_mode,
            commands::settings::update_connect_sync,
            commands::settings::update_chart_display,
            commands::settings::save_and_sync_hw_guard,
            commands::settings::override_device_with_shadow,
            commands::mcp::get_mcp_status,
            commands::mcp::update_mcp_settings,
            commands::mcp::get_mcp_logs,
            commands::mcp::clear_mcp_logs,
            commands::window::toggle_mini_hud,
            commands::window::hide_mini_hud,
            commands::window::is_mini_hud_open,
            commands::window::toggle_fullscreen,
            commands::window::is_fullscreen,
        ])
        .run(tauri::generate_context!())
        .expect("error while running AX PP300S Studio");
}
