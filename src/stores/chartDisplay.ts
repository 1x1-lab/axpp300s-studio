import { defineStore } from "pinia";
import { ref, watch } from "vue";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import type {
  ChartAuxChannel,
  ChartDisplaySettings,
  ChartTrackLayout,
  ChartWindowSec,
  ChartYScaleMode,
} from "../types/power";

const STORAGE_KEY = "axpp300s.chart_display";

const DEFAULT_SETTINGS: ChartDisplaySettings = {
  window_sec: 120,
  track_layout: "split",
  y_scale_mode: "zero",
  show_aux_track: true,
  aux_channel: "r",
  show_v: true,
  show_i: true,
};

function sanitizeSettings(raw: unknown): ChartDisplaySettings {
  const obj = raw && typeof raw === "object" ? (raw as Record<string, unknown>) : {};
  const winRaw = obj.window_sec;
  const window_sec: ChartWindowSec =
    winRaw === 0 || winRaw === 30 || winRaw === 120 || winRaw === 600
      ? winRaw
      : DEFAULT_SETTINGS.window_sec;

  const track_layout: ChartTrackLayout =
    obj.track_layout === "split" || obj.track_layout === "overlay"
      ? obj.track_layout
      : DEFAULT_SETTINGS.track_layout;

  const y_scale_mode: ChartYScaleMode =
    obj.y_scale_mode === "zero" || obj.y_scale_mode === "tight"
      ? obj.y_scale_mode
      : DEFAULT_SETTINGS.y_scale_mode;

  const aux_channel: ChartAuxChannel =
    obj.aux_channel === "r" || obj.aux_channel === "p" || obj.aux_channel === "t"
      ? obj.aux_channel
      : DEFAULT_SETTINGS.aux_channel;

  const show_aux_track =
    typeof obj.show_aux_track === "boolean"
      ? obj.show_aux_track
      : DEFAULT_SETTINGS.show_aux_track;

  const show_v = typeof obj.show_v === "boolean" ? obj.show_v : DEFAULT_SETTINGS.show_v;
  const show_i = typeof obj.show_i === "boolean" ? obj.show_i : DEFAULT_SETTINGS.show_i;

  return {
    window_sec,
    track_layout,
    y_scale_mode,
    show_aux_track,
    aux_channel,
    show_v,
    show_i,
  };
}

function readStoredSettings(): ChartDisplaySettings {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { ...DEFAULT_SETTINGS };
    return sanitizeSettings(JSON.parse(raw));
  } catch {
    return { ...DEFAULT_SETTINGS };
  }
}

function writeStoredSettings(cfg: ChartDisplaySettings) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(cfg));
  } catch {
    // ignore storage errors
  }
}

export const useChartDisplayStore = defineStore("chartDisplay", () => {
  const initial = readStoredSettings();

  const windowSec = ref<ChartWindowSec>(initial.window_sec);
  const trackLayout = ref<ChartTrackLayout>(initial.track_layout);
  const yScaleMode = ref<ChartYScaleMode>(initial.y_scale_mode);
  const showAuxTrack = ref<boolean>(initial.show_aux_track);
  const auxChannel = ref<ChartAuxChannel>(initial.aux_channel);
  const showV = ref<boolean>(initial.show_v);
  const showI = ref<boolean>(initial.show_i);

  let lastSyncedJson = JSON.stringify(initial);
  let storageListener: ((e: StorageEvent) => void) | null = null;

  function toSnapshot(): ChartDisplaySettings {
    return sanitizeSettings({
      window_sec: windowSec.value,
      track_layout: trackLayout.value,
      y_scale_mode: yScaleMode.value,
      show_aux_track: showAuxTrack.value,
      aux_channel: auxChannel.value,
      show_v: showV.value,
      show_i: showI.value,
    });
  }

  function applySettingsLocally(raw: unknown) {
    const next = sanitizeSettings(raw);
    const json = JSON.stringify(next);
    lastSyncedJson = json;
    writeStoredSettings(next);

    if (windowSec.value !== next.window_sec) windowSec.value = next.window_sec;
    if (trackLayout.value !== next.track_layout) trackLayout.value = next.track_layout;
    if (yScaleMode.value !== next.y_scale_mode) yScaleMode.value = next.y_scale_mode;
    if (showAuxTrack.value !== next.show_aux_track) showAuxTrack.value = next.show_aux_track;
    if (auxChannel.value !== next.aux_channel) auxChannel.value = next.aux_channel;
    if (showV.value !== next.show_v) showV.value = next.show_v;
    if (showI.value !== next.show_i) showI.value = next.show_i;
  }

  watch([windowSec, trackLayout, yScaleMode, showAuxTrack, auxChannel, showV, showI], () => {
    const current = toSnapshot();
    const json = JSON.stringify(current);
    if (json === lastSyncedJson) return;

    lastSyncedJson = json;
    writeStoredSettings(current);

    if (isTauriEnv()) {
      void tauriApi.updateChartDisplay(current).catch(() => {
        // 即使写入配置文件失败，前端 localStorage 仍已落盘记忆
      });
    }
  });

  function init() {
    if (typeof window === "undefined" || storageListener) return;
    storageListener = (e: StorageEvent) => {
      if (e.key === STORAGE_KEY && e.newValue) {
        try {
          applySettingsLocally(JSON.parse(e.newValue));
        } catch {
          // ignore malformed storage value
        }
      }
    };
    window.addEventListener("storage", storageListener);
  }

  function dispose() {
    if (storageListener) {
      window.removeEventListener("storage", storageListener);
      storageListener = null;
    }
  }

  function hydrateFromSnapshot(backendCfg: ChartDisplaySettings | null | undefined) {
    if (backendCfg) {
      applySettingsLocally(backendCfg);
      return;
    }
    // 首次升级迁移：若后端配置文件尚未落盘但本地 localStorage 已有用户设置，主动回写到后端配置
    try {
      if (localStorage.getItem(STORAGE_KEY) && isTauriEnv()) {
        const current = toSnapshot();
        void tauriApi.updateChartDisplay(current).catch(() => {});
      }
    } catch {
      // ignore storage errors
    }
  }

  return {
    windowSec,
    trackLayout,
    yScaleMode,
    showAuxTrack,
    auxChannel,
    showV,
    showI,
    init,
    dispose,
    applySettingsLocally,
    hydrateFromSnapshot,
  };
});
