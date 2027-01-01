use crate::storage::save_csv_export;

use super::analysis::{
    analyze_telemetry_slice, build_short_diagnosis, filter_telemetry_window, format_telemetry_csv,
};
use super::types::{
    AlertEvent, CommDiagnostics, HexLogEntry, ShortDiagnosis, TelemetryAnalysis, TelemetryPacket,
    MAX_ALERT_HISTORY, MAX_HEX_ALL_LOGS,
};
use super::DeviceManager;

impl DeviceManager {
    pub fn diagnostics(&self) -> CommDiagnostics {
        self.shared.lock().unwrap().diagnostics.clone()
    }

    pub fn alerts(&self, limit: usize, kind_filter: Option<&str>) -> Vec<AlertEvent> {
        let s = self.shared.lock().unwrap();
        let cap = limit.clamp(1, MAX_ALERT_HISTORY);
        s.alert_history
            .iter()
            .rev()
            .filter(|a| match kind_filter {
                Some(k) if !k.is_empty() => a.kind.as_str() == k,
                _ => true,
            })
            .take(cap)
            .cloned()
            .collect()
    }

    pub fn alerts_since(&self, since_ms: u64) -> Vec<AlertEvent> {
        let s = self.shared.lock().unwrap();
        s.alert_history
            .iter()
            .filter(|a| a.timestamp_ms >= since_ms)
            .cloned()
            .collect()
    }

    pub fn hex_logs(&self, limit: usize, include_telemetry_polls: bool) -> Vec<HexLogEntry> {
        let s = self.shared.lock().unwrap();
        let buf = if include_telemetry_polls {
            &s.hex_all_logs
        } else {
            &s.hex_control_logs
        };
        let cap = limit.clamp(1, MAX_HEX_ALL_LOGS);
        buf.iter().rev().take(cap).cloned().collect()
    }

    pub fn telemetry_history(
        &self,
        window_sec: Option<f64>,
        limit: usize,
    ) -> (Vec<TelemetryPacket>, usize) {
        let s = self.shared.lock().unwrap();
        let total = s.telemetry_history.len();
        if total == 0 {
            return (Vec::new(), 0);
        }
        let filtered = filter_telemetry_window(&s.telemetry_history, window_sec);
        let cap = limit.clamp(1, 500);
        if filtered.len() <= cap {
            return (filtered, total);
        }
        // 均匀降采样，始终保留首尾点以准确反映起始与最新状态
        let mut out = Vec::with_capacity(cap);
        let last_idx = filtered.len() - 1;
        for i in 0..cap {
            let idx = (i * last_idx) / (cap - 1);
            out.push(filtered[idx].clone());
        }
        (out, total)
    }

    pub fn analyze_telemetry(&self, window_sec: Option<f64>) -> TelemetryAnalysis {
        let (samples, total_buffered, safety, vset_mv, iset_ma) = {
            let s = self.shared.lock().unwrap();
            let filtered = filter_telemetry_window(&s.telemetry_history, window_sec);
            (
                filtered,
                s.telemetry_history.len(),
                s.safety.clone(),
                s.config.shadow.vset_mv,
                s.config.shadow.iset_ma,
            )
        };
        analyze_telemetry_slice(
            &samples,
            total_buffered,
            window_sec.unwrap_or(0.0),
            &safety,
            vset_mv,
            iset_ma,
        )
    }

    pub fn analyze_telemetry_since(&self, since_ms: u64) -> TelemetryAnalysis {
        let (samples, total_buffered, safety, vset_mv, iset_ma) = {
            let s = self.shared.lock().unwrap();
            let filtered: Vec<TelemetryPacket> = s
                .telemetry_history
                .iter()
                .filter(|p| p.timestamp_ms >= since_ms)
                .cloned()
                .collect();
            (
                filtered,
                s.telemetry_history.len(),
                s.safety.clone(),
                s.config.shadow.vset_mv,
                s.config.shadow.iset_ma,
            )
        };
        let duration = if samples.len() >= 2 {
            (samples
                .last()
                .unwrap()
                .timestamp_ms
                .saturating_sub(samples[0].timestamp_ms)) as f64
                / 1000.0
        } else {
            0.0
        };
        analyze_telemetry_slice(
            &samples,
            total_buffered,
            duration,
            &safety,
            vset_mv,
            iset_ma,
        )
    }

    pub fn diagnose_short_circuit(&self) -> ShortDiagnosis {
        let s = self.shared.lock().unwrap();
        build_short_diagnosis(
            &s.connection,
            s.latest_telemetry.as_ref(),
            &s.safety,
            &s.config.shadow,
            &s.diagnostics,
        )
    }

    pub fn export_telemetry_csv(
        &self,
        window_sec: Option<f64>,
        prefix: &str,
    ) -> Result<(String, usize), String> {
        let samples = {
            let s = self.shared.lock().unwrap();
            filter_telemetry_window(&s.telemetry_history, window_sec)
        };
        if samples.is_empty() {
            return Err("暂无可导出的遥测历史数据（请先连接设备并采样）".to_string());
        }
        let csv = format_telemetry_csv(&samples);
        let path = save_csv_export(&self.app, &csv, prefix)?;
        Ok((path, samples.len()))
    }
}
