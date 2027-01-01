use tauri::Emitter;

use crate::storage::{save_config, LocalPreset, McpSettings};

use super::types::{
    AppSnapshot, ChartDisplaySettings, ConnectSyncSettings, SafetyGuardConfig, ThemeMode,
    WorkerRequest,
};
use super::DeviceManager;

impl DeviceManager {
    pub fn get_mcp_settings(&self) -> McpSettings {
        self.shared.lock().unwrap().config.mcp.clone()
    }

    pub fn save_mcp_settings(&self, settings: McpSettings) -> Result<McpSettings, String> {
        let mut s = self.shared.lock().unwrap();
        s.config.mcp = settings.clone();
        save_config(&self.app, &s.config)?;
        Ok(settings)
    }

    pub fn get_theme_mode(&self) -> ThemeMode {
        self.shared.lock().unwrap().config.theme_mode
    }

    pub fn set_theme_mode(&self, mode: ThemeMode) -> Result<ThemeMode, String> {
        {
            let mut s = self.shared.lock().unwrap();
            s.config.theme_mode = mode;
            save_config(&self.app, &s.config)?;
        }
        let _ = self.app.emit("theme-state", mode);
        Ok(mode)
    }

    pub fn update_connect_sync(
        &self,
        cfg: ConnectSyncSettings,
    ) -> Result<ConnectSyncSettings, String> {
        {
            let mut s = self.shared.lock().unwrap();
            s.config.connect_sync = cfg.clone();
            save_config(&self.app, &s.config)?;
        }
        let _ = self.app.emit("connect-sync-state", &cfg);
        Ok(cfg)
    }

    pub fn update_chart_display(
        &self,
        cfg: ChartDisplaySettings,
    ) -> Result<ChartDisplaySettings, String> {
        let sanitized = cfg.sanitized();
        {
            let mut s = self.shared.lock().unwrap();
            s.config.chart_display = Some(sanitized.clone());
            save_config(&self.app, &s.config)?;
        }
        let _ = self.app.emit("chart-display-state", &sanitized);
        Ok(sanitized)
    }

    pub fn update_safety(&self, cfg: SafetyGuardConfig) -> SafetyGuardConfig {
        {
            let mut s = self.shared.lock().unwrap();
            s.safety = cfg.clone();
            s.config.safety = cfg.clone();
            let _ = save_config(&self.app, &s.config);
        }
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(WorkerRequest::UpdateSafety(cfg.clone()));
        }
        let _ = self.app.emit("safety-state", &cfg);
        cfg
    }

    pub fn set_poll_hz(&self, hz: u8) -> u8 {
        let clamped = hz.clamp(2, 20);
        let status = {
            let mut s = self.shared.lock().unwrap();
            s.connection.poll_hz = clamped;
            s.config.poll_hz = clamped;
            let _ = save_config(&self.app, &s.config);
            s.connection.clone()
        };
        if let Some(tx) = self.tx.lock().unwrap().clone() {
            let _ = tx.send(WorkerRequest::SetPollHz(clamped));
        }
        let _ = self.app.emit("connection-state", &status);
        clamped
    }

    pub fn save_presets(&self, presets: Vec<LocalPreset>) -> Result<Vec<LocalPreset>, String> {
        {
            let mut s = self.shared.lock().unwrap();
            s.config.presets = presets.clone();
            save_config(&self.app, &s.config)?;
        }
        let _ = self.app.emit("presets-state", &presets);
        Ok(presets)
    }

    pub fn snapshot(&self) -> AppSnapshot {
        let s = self.shared.lock().unwrap();
        AppSnapshot {
            connection: s.connection.clone(),
            latest_telemetry: s.latest_telemetry.clone(),
            shadow: s.config.shadow.clone(),
            presets: s.config.presets.clone(),
            safety: s.safety.clone(),
            injection: s.injection.clone(),
            theme_mode: s.config.theme_mode,
            connect_sync: s.config.connect_sync.clone(),
            chart_display: s.config.chart_display.clone().map(|c| c.sanitized()),
        }
    }
}
