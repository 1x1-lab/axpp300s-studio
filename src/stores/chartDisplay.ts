import { useStorage } from "@vueuse/core";
import { defineStore } from "pinia";
import { computed, watch } from "vue";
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

export const useChartDisplayStore = defineStore("chartDisplay", () => {
  const stored = useStorage<ChartDisplaySettings>(
    STORAGE_KEY,
    { ...DEFAULT_SETTINGS },
    undefined,
    {
      serializer: {
        read: (v) => {
          try {
            return sanitizeSettings(JSON.parse(v));
          } catch {
            return { ...DEFAULT_SETTINGS };
          }
        },
        write: (v) => JSON.stringify(sanitizeSettings(v)),
      },
    }
  );

  let lastSyncedJson = JSON.stringify(stored.value);

  const windowSec = computed<ChartWindowSec>({
    get: () => stored.value.window_sec,
    set: (v) => (stored.value = { ...stored.value, window_sec: v }),
  });
  const trackLayout = computed<ChartTrackLayout>({
    get: () => stored.value.track_layout,
    set: (v) => (stored.value = { ...stored.value, track_layout: v }),
  });
  const yScaleMode = computed<ChartYScaleMode>({
    get: () => stored.value.y_scale_mode,
    set: (v) => (stored.value = { ...stored.value, y_scale_mode: v }),
  });
  const showAuxTrack = computed<boolean>({
    get: () => stored.value.show_aux_track,
    set: (v) => (stored.value = { ...stored.value, show_aux_track: v }),
  });
  const auxChannel = computed<ChartAuxChannel>({
    get: () => stored.value.aux_channel,
    set: (v) => (stored.value = { ...stored.value, aux_channel: v }),
  });
  const showV = computed<boolean>({
    get: () => stored.value.show_v,
    set: (v) => (stored.value = { ...stored.value, show_v: v }),
  });
  const showI = computed<boolean>({
    get: () => stored.value.show_i,
    set: (v) => (stored.value = { ...stored.value, show_i: v }),
  });

  function applySettingsLocally(raw: unknown) {
    const next = sanitizeSettings(raw);
    lastSyncedJson = JSON.stringify(next);
    stored.value = next;
  }

  watch(
    stored,
    (val) => {
      const current = sanitizeSettings(val);
      const json = JSON.stringify(current);
      if (json === lastSyncedJson) return;
      lastSyncedJson = json;
      if (isTauriEnv()) {
        void tauriApi.updateChartDisplay(current).catch(() => {});
      }
    },
    { deep: true }
  );

  function hydrateFromSnapshot(backendCfg: ChartDisplaySettings | null | undefined) {
    if (backendCfg) {
      applySettingsLocally(backendCfg);
      return;
    }
    try {
      if (localStorage.getItem(STORAGE_KEY) && isTauriEnv()) {
        void tauriApi.updateChartDisplay(sanitizeSettings(stored.value)).catch(() => {});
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
    applySettingsLocally,
    hydrateFromSnapshot,
  };
});
