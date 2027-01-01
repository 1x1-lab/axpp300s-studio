import { type UnlistenFn } from "@tauri-apps/api/event";
import { useEventListener } from "@vueuse/core";
import { onBeforeUnmount, onMounted, ref, watch, type Ref } from "vue";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import { useChartDisplayStore } from "../stores/chartDisplay";
import { useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import { useHexLogStore } from "../stores/hexLog";
import { useMcpStore } from "../stores/mcp";
import { useShortDebugStore } from "../stores/shortDebug";
import { useTelemetryStore } from "../stores/telemetry";
import { useThemeStore } from "../stores/theme";

export type MainTab = "workbench" | "hw_presets" | "settings";
export type ConsoleMode = "control" | "short";

export interface AppLifecycleOptions {
  isMiniHud: boolean;
  activeTab: Ref<MainTab>;
  consoleMode: Ref<ConsoleMode>;
}

/**
 * 统一托管应用级生命周期：Tauri 后端事件订阅、初始快照同步、
 * 全屏切换以及全局快捷键 (F11 / Esc 急停)。
 */
export function useAppLifecycle(options: AppLifecycleOptions) {
  const conn = useConnectionStore();
  const tel = useTelemetryStore();
  const ctrl = useControlStore();
  const shortStore = useShortDebugStore();
  const hexLog = useHexLogStore();
  const mcpStore = useMcpStore();
  const themeStore = useThemeStore();
  const chartDisplay = useChartDisplayStore();

  const isFullscreen = ref(false);
  const initialized = ref(false);
  const unlisteners: UnlistenFn[] = [];

  watch(
    () => conn.status.connected,
    (now, prev) => {
      if (options.isMiniHud || !initialized.value) return;
      if (!prev && now) {
        void ctrl.handleDeviceConnected();
      } else if (prev && !now) {
        ctrl.overrideModalOpen = false;
      }
    }
  );

  async function toggleFullscreen() {
    try {
      isFullscreen.value = await tauriApi.toggleFullscreen();
    } catch (e) {
      ctrl.notify(String(e), "error");
    }
  }

  useEventListener(window, "keydown", (e: KeyboardEvent) => {
    if (e.key === "F11") {
      e.preventDefault();
      void toggleFullscreen();
      return;
    }
    if (e.key === "Escape" && conn.status.connected) {
      e.preventDefault();
      void ctrl.emergencyStop();
    }
  });

  useEventListener(document, "fullscreenchange", () => {
    if (!isTauriEnv()) {
      isFullscreen.value = Boolean(document.fullscreenElement);
    }
  });

  onMounted(async () => {
    if (!isTauriEnv()) return;

    unlisteners.push(
      await tauriApi.onTelemetry((pkt) => tel.pushTelemetry(pkt)),
      await tauriApi.onConnectionState((st) => conn.applyStatus(st)),
      await tauriApi.onShadowState((sh) => ctrl.applyShadow(sh)),
      await tauriApi.onInjectionState((inj) => shortStore.applyInjection(inj)),
      await tauriApi.onAlertEvent((al) => tel.pushAlert(al)),
      await tauriApi.onHexLog((entry) => hexLog.push(entry)),
      await tauriApi.onSafetyState((cfg) => shortStore.applySafety(cfg)),
      await tauriApi.onPresetsState((list) => ctrl.applyPresets(list)),
      await tauriApi.onMcpState((st) => mcpStore.applyStatus(st)),
      await tauriApi.onMcpLog((entry) => mcpStore.pushLog(entry)),
      await tauriApi.onThemeState((mode) => themeStore.applyModeLocally(mode)),
      await tauriApi.onConnectSyncState((cfg) => ctrl.applyConnectSync(cfg)),
      await tauriApi.onChartDisplayState((cfg) => chartDisplay.applySettingsLocally(cfg)),
      await tauriApi.onUiAction((act) => {
        if (act.tab === "dashboard") {
          options.activeTab.value = "workbench";
          options.consoleMode.value = "control";
        } else if (act.tab === "short") {
          options.activeTab.value = "workbench";
          options.consoleMode.value = "short";
        } else if (act.tab === "hw_presets" || act.tab === "settings") {
          options.activeTab.value = act.tab;
        }
        if (act.drawer_tab && (act.drawer_tab !== "mcp" || mcpStore.status.enabled)) {
          hexLog.activeTab = act.drawer_tab;
        }
        if (act.drawer_open !== null) hexLog.open = act.drawer_open;
        if (act.toast_message) {
          ctrl.notify(act.toast_message, act.toast_type ?? "ok");
        }
      }),
      await tauriApi.onMiniHudState((open) => {
        conn.miniHudOpen = open;
      })
    );

    try {
      const snap = await tauriApi.getAppSnapshot();
      conn.applyStatus(snap.connection);
      if (snap.latest_telemetry) tel.pushTelemetry(snap.latest_telemetry);
      ctrl.applyShadow(snap.shadow);
      ctrl.applyPresets(snap.presets);
      shortStore.applySafety(snap.safety);
      shortStore.applyInjection(snap.injection);
      if (snap.theme_mode) {
        themeStore.applyModeLocally(snap.theme_mode);
      }
      if (snap.connect_sync) {
        ctrl.applyConnectSync(snap.connect_sync);
      }
      chartDisplay.hydrateFromSnapshot(snap.chart_display);
      conn.miniHudOpen = await tauriApi.isMiniHudOpen();
      isFullscreen.value = await tauriApi.isFullscreen();
      if (!options.isMiniHud) {
        await mcpStore.load();
      }
    } catch (e) {
      ctrl.notify(`初始化快照失败: ${String(e)}`, "error");
    } finally {
      initialized.value = true;
    }

    if (!options.isMiniHud) {
      await conn.refreshPorts();
    }
  });

  onBeforeUnmount(() => {
    unlisteners.forEach((fn) => fn());
  });

  return {
    isFullscreen,
    initialized,
    toggleFullscreen,
  };
}
