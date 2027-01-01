use std::sync::Arc;

use tauri::State;

use crate::manager::{
    AppSnapshot, ConnectionStatus, DeviceManager, PulseConfig, RampConfig,
};
use crate::mock_device::MockScenarioUpdate;
use crate::protocol::AxCommand;
use crate::storage::{HwPresetGroup, LocalPreset, ShadowSettings};
use crate::transport::{list_ports, probe_baud_rate, PortInfo};

#[tauri::command]
pub fn list_serial_ports() -> Vec<PortInfo> {
    list_ports()
}

#[tauri::command]
pub async fn probe_port_baud(port_name: String) -> Result<u32, String> {
    tauri::async_runtime::spawn_blocking(move || probe_baud_rate(&port_name))
        .await
        .map_err(|e| format!("探测任务异常: {e}"))?
}

#[tauri::command]
pub fn get_app_snapshot(mgr: State<'_, Arc<DeviceManager>>) -> AppSnapshot {
    mgr.snapshot()
}

#[tauri::command]
pub fn connect_serial(
    mgr: State<'_, Arc<DeviceManager>>,
    port_name: String,
    baud_rate: u32,
) -> Result<ConnectionStatus, String> {
    mgr.connect_serial(port_name, baud_rate)
}

#[tauri::command]
pub fn connect_mock(mgr: State<'_, Arc<DeviceManager>>) -> Result<ConnectionStatus, String> {
    mgr.connect_mock()
}

#[tauri::command]
pub fn disconnect_device(mgr: State<'_, Arc<DeviceManager>>) -> ConnectionStatus {
    mgr.disconnect()
}

#[tauri::command]
pub fn set_output(mgr: State<'_, Arc<DeviceManager>>, on: bool) -> Result<(), String> {
    mgr.send_command(AxCommand::SetOutput(on))
}

#[tauri::command]
pub fn emergency_stop(mgr: State<'_, Arc<DeviceManager>>) -> Result<(), String> {
    mgr.emergency_stop()
}

#[tauri::command]
pub fn set_voltage_mv(mgr: State<'_, Arc<DeviceManager>>, voltage_mv: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetVoltage(voltage_mv / 10))
}

#[tauri::command]
pub fn set_current_ma(mgr: State<'_, Arc<DeviceManager>>, current_ma: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetCurrent(current_ma / 10))
}

#[tauri::command]
pub fn set_ovp_mv(mgr: State<'_, Arc<DeviceManager>>, ovp_mv: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetOvp(ovp_mv / 10))
}

#[tauri::command]
pub fn set_ocp_ma(mgr: State<'_, Arc<DeviceManager>>, ocp_ma: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetOcp(ocp_ma / 10))
}

#[tauri::command]
pub fn set_opp_watts(mgr: State<'_, Arc<DeviceManager>>, watts: u16) -> Result<(), String> {
    mgr.set_opp_watts(watts)
}

#[tauri::command]
pub fn set_otp_c(mgr: State<'_, Arc<DeviceManager>>, temp_c: u16) -> Result<(), String> {
    mgr.set_otp_c(temp_c)
}

#[tauri::command]
pub fn set_delay_s(mgr: State<'_, Arc<DeviceManager>>, seconds: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetDelay(seconds))
}

#[tauri::command]
pub fn set_rev_s(mgr: State<'_, Arc<DeviceManager>>, seconds: u16) -> Result<(), String> {
    mgr.send_command(AxCommand::SetRev(seconds))
}

#[tauri::command]
pub fn apply_quick_preset(
    mgr: State<'_, Arc<DeviceManager>>,
    preset: LocalPreset,
) -> Result<(), String> {
    mgr.apply_quick_preset(preset)
}

#[tauri::command]
pub fn select_hw_preset_group(mgr: State<'_, Arc<DeviceManager>>, group: u8) -> Result<(), String> {
    mgr.send_command(AxCommand::SelectPresetList(group))
}

#[tauri::command]
pub fn write_hw_preset_group(
    mgr: State<'_, Arc<DeviceManager>>,
    group: HwPresetGroup,
) -> Result<ShadowSettings, String> {
    mgr.write_hw_preset_group(group)
}

#[tauri::command]
pub fn set_poll_rate_hz(mgr: State<'_, Arc<DeviceManager>>, hz: u8) -> u8 {
    mgr.set_poll_hz(hz)
}

#[tauri::command]
pub fn reset_energy_counters(mgr: State<'_, Arc<DeviceManager>>) {
    mgr.reset_energy();
}

#[tauri::command]
pub fn start_pulse_injection(
    mgr: State<'_, Arc<DeviceManager>>,
    config: PulseConfig,
) -> Result<(), String> {
    mgr.start_pulse(config)
}

#[tauri::command]
pub fn start_current_ramp(
    mgr: State<'_, Arc<DeviceManager>>,
    config: RampConfig,
) -> Result<(), String> {
    mgr.start_ramp(config)
}

#[tauri::command]
pub fn stop_injection(mgr: State<'_, Arc<DeviceManager>>, turn_off: bool) {
    mgr.stop_injection(turn_off);
}

#[tauri::command]
pub fn send_raw_hex_frame(
    mgr: State<'_, Arc<DeviceManager>>,
    bytes: Vec<u8>,
    expect_ack: bool,
) -> Result<String, String> {
    mgr.send_raw_hex(bytes, expect_ack)
}

#[tauri::command]
pub fn update_mock_scenario(
    mgr: State<'_, Arc<DeviceManager>>,
    update: MockScenarioUpdate,
) -> Result<(), String> {
    mgr.update_mock(update)
}

#[tauri::command]
pub fn save_local_presets(
    mgr: State<'_, Arc<DeviceManager>>,
    presets: Vec<LocalPreset>,
) -> Result<Vec<LocalPreset>, String> {
    mgr.save_presets(presets)
}
