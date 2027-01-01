import { getIdentifier, getName, getTauriVersion, getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  AlertEvent,
  AppSnapshot,
  ChartDisplaySettings,
  ConnectionStatus,
  ConnectSyncSettings,
  HexLogEntry,
  HwGuardPatch,
  HwPresetGroup,
  InjectionStatus,
  LocalPreset,
  McpLogEntry,
  McpServerStatus,
  McpSettings,
  MockScenarioUpdate,
  PortInfo,
  PulseConfig,
  RampConfig,
  SafetyGuardConfig,
  ShadowOverrideOptions,
  ShadowOverrideResult,
  ShadowSettings,
  TelemetryPacket,
  ThemeMode,
  UiActionEvent,
} from "../types/power";

export interface AppRuntimeInfo {
  name: string;
  version: string;
  tauriVersion: string | null;
  identifier: string;
}

export function isTauriEnv(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function assertTauri(): void {
  if (!isTauriEnv()) {
    throw new Error("当前运行在浏览器预览模式，请通过 Tauri 桌面端启动以访问串口与硬件控制");
  }
}

export const tauriApi = {
  getAppInfo: async (): Promise<AppRuntimeInfo> => {
    const fallback: AppRuntimeInfo = {
      name: __APP_NAME__,
      version: __APP_VERSION__,
      tauriVersion: null,
      identifier: __APP_IDENTIFIER__,
    };
    if (!isTauriEnv()) return fallback;
    try {
      const [name, runtimeVersion, tauriVersion, identifier] = await Promise.all([
        getName(),
        getVersion(),
        getTauriVersion(),
        getIdentifier(),
      ]);
      // Keep build-injected prerelease display version (e.g. 0.2.0-beta.1) when its base matches runtimeVersion
      const version =
        __APP_VERSION__.includes("-") && __APP_VERSION__.startsWith(`${runtimeVersion}-`)
          ? __APP_VERSION__
          : runtimeVersion || __APP_VERSION__;
      return {
        name: name || fallback.name,
        version,
        tauriVersion: tauriVersion || null,
        identifier: identifier || fallback.identifier,
      };
    } catch {
      return fallback;
    }
  },

  listSerialPorts: (): Promise<PortInfo[]> => {
    if (!isTauriEnv()) return Promise.resolve([]);
    return invoke<PortInfo[]>("list_serial_ports");
  },

  probePortBaud: (portName: string): Promise<number> => {
    assertTauri();
    return invoke<number>("probe_port_baud", { portName });
  },

  getAppSnapshot: (): Promise<AppSnapshot> => {
    assertTauri();
    return invoke<AppSnapshot>("get_app_snapshot");
  },

  connectSerial: (portName: string, baudRate: number): Promise<ConnectionStatus> => {
    assertTauri();
    return invoke<ConnectionStatus>("connect_serial", { portName, baudRate });
  },

  connectMock: (): Promise<ConnectionStatus> => {
    assertTauri();
    return invoke<ConnectionStatus>("connect_mock");
  },

  disconnectDevice: (): Promise<ConnectionStatus> => {
    assertTauri();
    return invoke<ConnectionStatus>("disconnect_device");
  },

  setOutput: (on: boolean): Promise<void> => {
    assertTauri();
    return invoke<void>("set_output", { on });
  },

  emergencyStop: (): Promise<void> => {
    assertTauri();
    return invoke<void>("emergency_stop");
  },

  setVoltageMv: (voltageMv: number): Promise<void> => {
    assertTauri();
    return invoke<void>("set_voltage_mv", { voltageMv: Math.round(voltageMv) });
  },

  setCurrentMa: (currentMa: number): Promise<void> => {
    assertTauri();
    return invoke<void>("set_current_ma", { currentMa: Math.round(currentMa) });
  },

  setOvpMv: (ovpMv: number): Promise<void> => {
    assertTauri();
    return invoke<void>("set_ovp_mv", { ovpMv: Math.round(ovpMv) });
  },

  setOcpMa: (ocpMa: number): Promise<void> => {
    assertTauri();
    return invoke<void>("set_ocp_ma", { ocpMa: Math.round(ocpMa) });
  },

  setOppWatts: (watts: number): Promise<void> => {
    assertTauri();
    return invoke<void>("set_opp_watts", { watts: Math.round(watts) });
  },

  setOtpC: (tempC: number): Promise<void> => {
    assertTauri();
    return invoke<void>("set_otp_c", { tempC: Math.round(tempC) });
  },

  setDelayS: (seconds: number): Promise<void> => {
    assertTauri();
    return invoke<void>("set_delay_s", { seconds: Math.round(seconds) });
  },

  setRevS: (seconds: number): Promise<void> => {
    assertTauri();
    return invoke<void>("set_rev_s", { seconds: Math.round(seconds) });
  },

  applyQuickPreset: (preset: LocalPreset): Promise<void> => {
    assertTauri();
    return invoke<void>("apply_quick_preset", { preset });
  },

  selectHwPresetGroup: (group: number): Promise<void> => {
    assertTauri();
    return invoke<void>("select_hw_preset_group", { group });
  },

  writeHwPresetGroup: (group: HwPresetGroup): Promise<ShadowSettings> => {
    assertTauri();
    return invoke<ShadowSettings>("write_hw_preset_group", { group });
  },

  updateSafetyGuard: (config: SafetyGuardConfig): Promise<SafetyGuardConfig> => {
    assertTauri();
    return invoke<SafetyGuardConfig>("update_safety_guard", { config });
  },

  setPollRateHz: (hz: number): Promise<number> => {
    assertTauri();
    return invoke<number>("set_poll_rate_hz", { hz });
  },

  resetEnergyCounters: (): Promise<void> => {
    assertTauri();
    return invoke<void>("reset_energy_counters");
  },

  startPulseInjection: (config: PulseConfig): Promise<void> => {
    assertTauri();
    return invoke<void>("start_pulse_injection", { config });
  },

  startCurrentRamp: (config: RampConfig): Promise<void> => {
    assertTauri();
    return invoke<void>("start_current_ramp", { config });
  },

  stopInjection: (turnOff: boolean): Promise<void> => {
    assertTauri();
    return invoke<void>("stop_injection", { turnOff });
  },

  sendRawHexFrame: (bytes: number[], expectAck: boolean): Promise<string> => {
    assertTauri();
    return invoke<string>("send_raw_hex_frame", { bytes, expectAck });
  },

  updateMockScenario: (update: MockScenarioUpdate): Promise<void> => {
    assertTauri();
    return invoke<void>("update_mock_scenario", { update });
  },

  saveLocalPresets: (presets: LocalPreset[]): Promise<LocalPreset[]> => {
    assertTauri();
    return invoke<LocalPreset[]>("save_local_presets", { presets });
  },

  exportCsvLog: (csvContent: string, prefix: string): Promise<string> => {
    assertTauri();
    return invoke<string>("export_csv_log", { csvContent, prefix });
  },

  setThemeMode: (mode: ThemeMode): Promise<ThemeMode> => {
    if (!isTauriEnv()) return Promise.resolve(mode);
    return invoke<ThemeMode>("set_theme_mode", { mode });
  },

  updateConnectSync: (config: ConnectSyncSettings): Promise<ConnectSyncSettings> => {
    if (!isTauriEnv()) return Promise.resolve(config);
    return invoke<ConnectSyncSettings>("update_connect_sync", { config });
  },

  updateChartDisplay: (config: ChartDisplaySettings): Promise<ChartDisplaySettings> => {
    if (!isTauriEnv()) return Promise.resolve(config);
    return invoke<ChartDisplaySettings>("update_chart_display", { config });
  },

  saveAndSyncHwGuard: (patch: HwGuardPatch): Promise<ShadowOverrideResult> => {
    assertTauri();
    return invoke<ShadowOverrideResult>("save_and_sync_hw_guard", { patch });
  },

  overrideDeviceWithShadow: (
    options?: ShadowOverrideOptions
  ): Promise<ShadowOverrideResult> => {
    assertTauri();
    return invoke<ShadowOverrideResult>("override_device_with_shadow", {
      options: options ?? { include_hw_guard: true, include_setpoints: true },
    });
  },

  getMcpStatus: (): Promise<McpServerStatus> => {
    assertTauri();
    return invoke<McpServerStatus>("get_mcp_status");
  },

  updateMcpSettings: (settings: McpSettings): Promise<McpServerStatus> => {
    assertTauri();
    return invoke<McpServerStatus>("update_mcp_settings", { settings });
  },

  getMcpLogs: (): Promise<McpLogEntry[]> => {
    assertTauri();
    return invoke<McpLogEntry[]>("get_mcp_logs");
  },

  clearMcpLogs: (): Promise<void> => {
    assertTauri();
    return invoke<void>("clear_mcp_logs");
  },

  toggleMiniHud: (): Promise<boolean> => {
    assertTauri();
    return invoke<boolean>("toggle_mini_hud");
  },

  isMiniHudOpen: (): Promise<boolean> => {
    if (!isTauriEnv()) return Promise.resolve(false);
    return invoke<boolean>("is_mini_hud_open");
  },

  toggleFullscreen: async (): Promise<boolean> => {
    if (isTauriEnv()) {
      return invoke<boolean>("toggle_fullscreen");
    }
    if (!document.fullscreenElement) {
      await document.documentElement.requestFullscreen();
      return true;
    } else {
      await document.exitFullscreen();
      return false;
    }
  },

  isFullscreen: (): Promise<boolean> => {
    if (isTauriEnv()) {
      return invoke<boolean>("is_fullscreen");
    }
    return Promise.resolve(Boolean(document.fullscreenElement));
  },

  startWindowDrag: async (): Promise<void> => {
    if (!isTauriEnv()) return;
    await getCurrentWindow().startDragging();
  },

  hideMiniHud: async (): Promise<void> => {
    if (!isTauriEnv()) return;
    await invoke<void>("hide_mini_hud");
  },

  onMiniHudState: (cb: (open: boolean) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<boolean>("mini-hud-state", (e) => cb(e.payload));
  },

  onTelemetry: (cb: (p: TelemetryPacket) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<TelemetryPacket>("telemetry-update", (e) => cb(e.payload));
  },

  onConnectionState: (cb: (s: ConnectionStatus) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<ConnectionStatus>("connection-state", (e) => cb(e.payload));
  },

  onShadowState: (cb: (s: ShadowSettings) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<ShadowSettings>("shadow-state", (e) => cb(e.payload));
  },

  onInjectionState: (cb: (s: InjectionStatus) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<InjectionStatus>("injection-state", (e) => cb(e.payload));
  },

  onAlertEvent: (cb: (a: AlertEvent) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<AlertEvent>("alert-event", (e) => cb(e.payload));
  },

  onHexLog: (cb: (h: HexLogEntry) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<HexLogEntry>("hex-log", (e) => cb(e.payload));
  },

  onSafetyState: (cb: (s: SafetyGuardConfig) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<SafetyGuardConfig>("safety-state", (e) => cb(e.payload));
  },

  onPresetsState: (cb: (p: LocalPreset[]) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<LocalPreset[]>("presets-state", (e) => cb(e.payload));
  },

  onMcpState: (cb: (s: McpServerStatus) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<McpServerStatus>("mcp-state", (e) => cb(e.payload));
  },

  onMcpLog: (cb: (l: McpLogEntry) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<McpLogEntry>("mcp-log", (e) => cb(e.payload));
  },

  onUiAction: (cb: (a: UiActionEvent) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<UiActionEvent>("ui-action", (e) => cb(e.payload));
  },

  onThemeState: (cb: (mode: ThemeMode) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<ThemeMode>("theme-state", (e) => cb(e.payload));
  },

  onConnectSyncState: (cb: (cfg: ConnectSyncSettings) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<ConnectSyncSettings>("connect-sync-state", (e) => cb(e.payload));
  },

  onChartDisplayState: (cb: (cfg: ChartDisplaySettings) => void): Promise<UnlistenFn> => {
    if (!isTauriEnv()) return Promise.resolve(() => {});
    return listen<ChartDisplaySettings>("chart-display-state", (e) => cb(e.payload));
  },
};
