use std::fs;
use std::path::PathBuf;

use chrono::Local;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::protocol::CutoffTimeUnit;

pub const DEFAULT_MCP_PORT: u16 = 19300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ConnectSyncSettings {
    pub sync_on_connect: bool,
    pub confirm_before_sync: bool,
}

impl Default for ConnectSyncSettings {
    fn default() -> Self {
        Self {
            sync_on_connect: true,
            confirm_before_sync: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct ChartDisplaySettings {
    pub window_sec: u32,
    pub track_layout: String,
    pub y_scale_mode: String,
    pub show_aux_track: bool,
    pub aux_channel: String,
    pub show_v: bool,
    pub show_i: bool,
}

impl Default for ChartDisplaySettings {
    fn default() -> Self {
        Self {
            window_sec: 120,
            track_layout: "split".into(),
            y_scale_mode: "zero".into(),
            show_aux_track: true,
            aux_channel: "r".into(),
            show_v: true,
            show_i: true,
        }
    }
}

impl ChartDisplaySettings {
    pub fn sanitized(mut self) -> Self {
        if !matches!(self.window_sec, 0 | 30 | 120 | 600) {
            self.window_sec = 120;
        }
        if self.track_layout != "split" && self.track_layout != "overlay" {
            self.track_layout = "split".into();
        }
        if self.y_scale_mode != "zero" && self.y_scale_mode != "tight" {
            self.y_scale_mode = "zero".into();
        }
        if !matches!(self.aux_channel.as_str(), "r" | "p" | "t") {
            self.aux_channel = "r".into();
        }
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct McpSettings {
    pub enabled: bool,
    pub port: u16,
    pub allow_control: bool,
    pub allow_raw_hex: bool,
}

impl Default for McpSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            port: DEFAULT_MCP_PORT,
            allow_control: true,
            allow_raw_hex: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SafetyGuardConfig {
    pub ceiling_lock_enabled: bool,
    pub max_voltage_mv: u16,
    pub max_current_ma: u16,
    pub max_continuous_on_sec: u32,
    pub auto_off_on_short_cleared: bool,
    pub cleared_resistance_ohm: f64,
    pub temp_warn_c: f64,
    pub vin_low_warn_v: f64,
}

impl Default for SafetyGuardConfig {
    fn default() -> Self {
        Self {
            ceiling_lock_enabled: false,
            max_voltage_mv: 3300,
            max_current_ma: 3000,
            max_continuous_on_sec: 60,
            auto_off_on_short_cleared: true,
            cleared_resistance_ohm: 20.0,
            temp_warn_c: 65.0,
            vin_low_warn_v: 10.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalPreset {
    pub id: String,
    pub name: String,
    pub tag: String,
    pub voltage_mv: u16,
    pub current_ma: u16,
    pub ovp_mv: u16,
    pub ocp_ma: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HwPresetGroup {
    pub group: u8,
    pub voltage_mv: u16,
    pub current_ma: u16,
    pub ovp_mv: u16,
    pub ocp_ma: u16,
    pub cutoff_current_ma: u16,
    pub cutoff_time_value: u8,
    pub cutoff_time_unit: CutoffTimeUnit,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShadowSettings {
    pub vset_mv: Option<u16>,
    pub iset_ma: Option<u16>,
    pub ovp_mv: Option<u16>,
    pub ocp_ma: Option<u16>,
    pub opp_watts: Option<u16>,
    pub otp_c: Option<u16>,
    pub delay_s: Option<u16>,
    pub rev_s: Option<u16>,
    pub active_hw_group: u8,
    pub hw_groups: Vec<HwPresetGroup>,
}

impl Default for ShadowSettings {
    fn default() -> Self {
        let hw_groups = (0u8..5)
            .map(|g| {
                let (v, i, ovp, ocp) = match g {
                    0 => (3300, 300, 3600, 500),
                    1 => (5000, 500, 5500, 1000),
                    2 => (12000, 1000, 13000, 1500),
                    3 => (4200, 1000, 4350, 1200),
                    _ => (1800, 200, 2000, 400),
                };
                HwPresetGroup {
                    group: g,
                    voltage_mv: v,
                    current_ma: i,
                    ovp_mv: ovp,
                    ocp_ma: ocp,
                    cutoff_current_ma: if g == 3 { 100 } else { 0 },
                    cutoff_time_value: 0,
                    cutoff_time_unit: CutoffTimeUnit::Minutes,
                }
            })
            .collect();

        Self {
            vset_mv: None,
            iset_ma: None,
            ovp_mv: None,
            ocp_ma: None,
            opp_watts: None,
            otp_c: None,
            delay_s: None,
            rev_s: None,
            active_hw_group: 0,
            hw_groups,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PersistedConfig {
    pub presets: Vec<LocalPreset>,
    pub shadow: ShadowSettings,
    pub last_port: Option<String>,
    pub last_baud: u32,
    pub poll_hz: u8,
    pub safety: SafetyGuardConfig,
    pub mcp: McpSettings,
    pub theme_mode: ThemeMode,
    pub connect_sync: ConnectSyncSettings,
    pub chart_display: Option<ChartDisplaySettings>,
}

impl Default for PersistedConfig {
    fn default() -> Self {
        Self {
            presets: default_embedded_presets(),
            shadow: ShadowSettings::default(),
            last_port: None,
            last_baud: 115200,
            poll_hz: 10,
            safety: SafetyGuardConfig::default(),
            mcp: McpSettings::default(),
            theme_mode: ThemeMode::System,
            connect_sync: ConnectSyncSettings::default(),
            chart_display: None,
        }
    }
}

pub fn default_embedded_presets() -> Vec<LocalPreset> {
    vec![
        LocalPreset {
            id: "core-1v2".into(),
            name: "1.2V Core 试探".into(),
            tag: "限流".into(),
            voltage_mv: 1200,
            current_ma: 100,
            ovp_mv: 1350,
            ocp_ma: 250,
        },
        LocalPreset {
            id: "io-1v8".into(),
            name: "1.8V IO 试探".into(),
            tag: "限流".into(),
            voltage_mv: 1800,
            current_ma: 100,
            ovp_mv: 2000,
            ocp_ma: 250,
        },
        LocalPreset {
            id: "mcu-3v3".into(),
            name: "3.3V MCU 上电".into(),
            tag: "常用".into(),
            voltage_mv: 3300,
            current_ma: 150,
            ovp_mv: 3600,
            ocp_ma: 350,
        },
        LocalPreset {
            id: "usb-5v".into(),
            name: "5.0V USB 试探".into(),
            tag: "常用".into(),
            voltage_mv: 5000,
            current_ma: 300,
            ovp_mv: 5500,
            ocp_ma: 600,
        },
        LocalPreset {
            id: "rail-12v".into(),
            name: "12V 电源轨试探".into(),
            tag: "常用".into(),
            voltage_mv: 12000,
            current_ma: 300,
            ovp_mv: 13000,
            ocp_ma: 600,
        },
        LocalPreset {
            id: "short-1v-1a".into(),
            name: "1.0V/1A 烧机入门".into(),
            tag: "烧机".into(),
            voltage_mv: 1000,
            current_ma: 1000,
            ovp_mv: 1200,
            ocp_ma: 3000,
        },
    ]
}

fn config_path(app: &AppHandle) -> Option<PathBuf> {
    let dir = app.path().app_data_dir().ok()?;
    let _ = fs::create_dir_all(&dir);
    Some(dir.join("axpp300s_config.json"))
}

pub fn load_config(app: &AppHandle) -> PersistedConfig {
    let Some(path) = config_path(app) else {
        return PersistedConfig::default();
    };
    fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str::<PersistedConfig>(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(app: &AppHandle, cfg: &PersistedConfig) -> Result<(), String> {
    let path = config_path(app).ok_or_else(|| "无法解析应用本地数据目录".to_string())?;
    let json = serde_json::to_string_pretty(cfg).map_err(|e| format!("序列化配置失败: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("写入本地配置失败: {e}"))
}

pub fn save_csv_export(app: &AppHandle, csv_content: &str, prefix: &str) -> Result<String, String> {
    let base_dir = app
        .path()
        .document_dir()
        .or_else(|_| app.path().app_data_dir())
        .map_err(|e| format!("无法获取导出目录: {e}"))?;
    let export_dir = base_dir.join("AX_PP300S_Logs");
    fs::create_dir_all(&export_dir).map_err(|e| format!("创建导出目录失败: {e}"))?;

    let stamp = Local::now().format("%Y%m%d_%H%M%S");
    let safe_prefix: String = prefix
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
        .collect();
    let filename = format!("{safe_prefix}_{stamp}.csv");
    let full_path = export_dir.join(filename);
    // 写入 UTF-8 BOM 方便 Excel 直接双击打开不乱码
    let mut with_bom = String::with_capacity(csv_content.len() + 3);
    with_bom.push('\u{FEFF}');
    with_bom.push_str(csv_content);
    fs::write(&full_path, with_bom).map_err(|e| format!("写入 CSV 文件失败: {e}"))?;
    Ok(full_path.to_string_lossy().to_string())
}
