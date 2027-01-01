export type RegulationMode = "CV" | "CC";
export type CutoffTimeUnit = "seconds" | "minutes" | "hours";
export type InjectionMode = "idle" | "pulse" | "ramp";
export type ThemeMode = "system" | "light" | "dark";
export type AlertKind =
  | "entered_cc"
  | "short_cleared"
  | "safety_timeout"
  | "over_temp"
  | "vin_drop"
  | "ack_timeout"
  | "disconnected"
  | "info";

export interface PortInfo {
  port_name: string;
  description: string;
  vid: number | null;
  pid: number | null;
  is_ch340: boolean;
}

export interface ConnectionStatus {
  connected: boolean;
  is_mock: boolean;
  port_name: string | null;
  baud_rate: number;
  poll_hz: number;
}

export interface TelemetryPacket {
  timestamp_ms: number;
  voltage_mv: number;
  current_ma: number;
  power_10mw: number;
  input_voltage_10mv: number;
  temp_01c: number;
  mode: RegulationMode;
  output_on: boolean;
  resistance_ohm: number | null;
  mah_acc: number;
  mwh_acc: number;
  continuous_on_sec: number;
}

export interface LocalPreset {
  id: string;
  name: string;
  tag: string;
  voltage_mv: number;
  current_ma: number;
  ovp_mv: number;
  ocp_ma: number;
}

export interface HwPresetGroup {
  group: number;
  voltage_mv: number;
  current_ma: number;
  ovp_mv: number;
  ocp_ma: number;
  cutoff_current_ma: number;
  cutoff_time_value: number;
  cutoff_time_unit: CutoffTimeUnit;
}

export interface ShadowSettings {
  vset_mv: number | null;
  iset_ma: number | null;
  ovp_mv: number | null;
  ocp_ma: number | null;
  opp_watts: number | null;
  otp_c: number | null;
  delay_s: number | null;
  rev_s: number | null;
  active_hw_group: number;
  hw_groups: HwPresetGroup[];
}

export interface SafetyGuardConfig {
  ceiling_lock_enabled: boolean;
  max_voltage_mv: number;
  max_current_ma: number;
  max_continuous_on_sec: number;
  auto_off_on_short_cleared: boolean;
  cleared_resistance_ohm: number;
  temp_warn_c: number;
  vin_low_warn_v: number;
}

export interface InjectionStatus {
  mode: InjectionMode;
  running: boolean;
  phase_on: boolean;
  current_cycle: number;
  max_cycles: number;
  current_step_ma: number;
  target_ma: number;
  detail: string;
}

export interface AlertEvent {
  timestamp_ms: number;
  kind: AlertKind;
  title: string;
  message: string;
}

export interface HexLogEntry {
  timestamp_ms: number;
  direction: "TX" | "RX" | "SYS";
  hex: string;
  summary: string;
  ok: boolean;
}

export interface PulseConfig {
  on_ms: number;
  off_ms: number;
  max_cycles: number;
  voltage_mv: number;
  current_ma: number;
}

export interface RampConfig {
  voltage_mv: number;
  start_ma: number;
  end_ma: number;
  step_ma: number;
  interval_ms: number;
  stop_at_power_mw: number | null;
}

export type MockLoadProfile =
  | { kind: "open_circuit" }
  | { kind: "normal_board"; resistance_ohm: number }
  | { kind: "dead_short"; resistance_ohm: number }
  | { kind: "intermittent_short"; short_ohm: number; normal_ohm: number };

export interface MockScenarioUpdate {
  profile?: MockLoadProfile;
  trigger_short_cleared?: boolean;
  input_voltage_v?: number;
}

export type ChartAuxChannel = "r" | "p" | "t";
export type ChartYScaleMode = "zero" | "tight";
export type ChartTrackLayout = "split" | "overlay";
export type ChartWindowSec = 0 | 30 | 120 | 600;

export interface ChartDisplaySettings {
  window_sec: ChartWindowSec;
  track_layout: ChartTrackLayout;
  y_scale_mode: ChartYScaleMode;
  show_aux_track: boolean;
  aux_channel: ChartAuxChannel;
  show_v: boolean;
  show_i: boolean;
}

export interface ConnectSyncSettings {
  sync_on_connect: boolean;
  confirm_before_sync: boolean;
}

export interface ShadowOverrideResult {
  saved: string[];
  applied: string[];
  failed: string[];
}

export interface HwGuardPatch {
  ovp_mv: number | null;
  ocp_ma: number | null;
  opp_watts: number | null;
  otp_c: number | null;
  delay_s: number | null;
  rev_s: number | null;
  push_to_device: boolean;
}

export interface ShadowOverrideOptions {
  include_hw_guard: boolean;
  include_setpoints: boolean;
}

export interface AppSnapshot {
  connection: ConnectionStatus;
  latest_telemetry: TelemetryPacket | null;
  shadow: ShadowSettings;
  presets: LocalPreset[];
  safety: SafetyGuardConfig;
  injection: InjectionStatus;
  theme_mode: ThemeMode;
  connect_sync: ConnectSyncSettings;
  chart_display?: ChartDisplaySettings | null;
}

export interface McpSettings {
  enabled: boolean;
  port: number;
  allow_control: boolean;
  allow_raw_hex: boolean;
}

export interface McpServerStatus {
  enabled: boolean;
  running: boolean;
  port: number;
  allow_control: boolean;
  allow_raw_hex: boolean;
  endpoint_url: string;
  sse_url: string;
  health_url: string;
  executable_path: string;
  active_sse_clients: number;
  total_requests: number;
  last_error: string | null;
}

export interface McpLogEntry {
  id: number;
  timestamp_ms: number;
  method: string;
  tool_name: string | null;
  summary: string;
  ok: boolean;
  duration_ms: number;
  error: string | null;
}

export interface UiActionEvent {
  tab: "dashboard" | "short" | "hw_presets" | "settings" | null;
  drawer_open: boolean | null;
  drawer_tab: "hex" | "events" | "sim" | "mcp" | null;
  toast_message: string | null;
  toast_type: "ok" | "warn" | "error" | null;
}
