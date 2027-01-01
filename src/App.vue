<script setup lang="ts">
import { type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Flame, Gauge, ListChecks, Power, Settings, ShieldAlert, ShieldCheck, SlidersHorizontal } from "lucide-vue-next";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import ConfigOverrideModal from "./components/ConfigOverrideModal.vue";
import ControlPanel from "./components/ControlPanel.vue";
import FloatingAlertOverlay from "./components/FloatingAlertOverlay.vue";
import HardwarePresetsView from "./components/HardwarePresetsView.vue";
import HexMonitorDrawer from "./components/HexMonitorDrawer.vue";
import MiniHudView from "./components/MiniHudView.vue";
import PresetBar from "./components/PresetBar.vue";
import RealtimeChart from "./components/RealtimeChart.vue";
import SettingsView, { type SettingsSection } from "./components/SettingsView.vue";
import ShortDebugView from "./components/ShortDebugView.vue";
import TelemetryReadout from "./components/TelemetryReadout.vue";
import TopSafetyBar from "./components/TopSafetyBar.vue";
import { isTauriEnv, tauriApi } from "./services/tauriApi";
import { useChartDisplayStore } from "./stores/chartDisplay";
import { useConnectionStore } from "./stores/connection";
import { useControlStore } from "./stores/control";
import { useHexLogStore } from "./stores/hexLog";
import { useMcpStore } from "./stores/mcp";
import { useShortDebugStore } from "./stores/shortDebug";
import { useTelemetryStore } from "./stores/telemetry";
import { useThemeStore } from "./stores/theme";

const isMiniHud =
  new URLSearchParams(window.location.search).get("window") === "mini-hud" ||
  window.location.hash.includes("mini-hud") ||
  (isTauriEnv() && getCurrentWindow().label === "mini-hud");

const conn = useConnectionStore();
const tel = useTelemetryStore();
const ctrl = useControlStore();
const shortStore = useShortDebugStore();
const hexLog = useHexLogStore();
const mcpStore = useMcpStore();
const themeStore = useThemeStore();
const chartDisplay = useChartDisplayStore();

const activeTab = ref<"workbench" | "hw_presets" | "settings">("workbench");
const consoleMode = ref<"control" | "short">("control");
const settingsSection = ref<SettingsSection>("safety");
const isFullscreen = ref(false);
const initialized = ref(false);
const unlisteners: UnlistenFn[] = [];

// 顶部任务页签滑动指示器
const navContainerRef = ref<HTMLDivElement | null>(null);
const navBtnRefs = ref<Record<string, HTMLButtonElement | null>>({});
const navPillStyle = ref({ left: 0, width: 0, visible: false });
const navPillAnimated = ref(false);
let navResizeObserver: ResizeObserver | null = null;

function setNavBtnRef(tab: string, el: unknown) {
  navBtnRefs.value[tab] = el instanceof HTMLButtonElement ? el : null;
}

function updateNavPill(animate = true) {
  const btn = navBtnRefs.value[activeTab.value];
  if (!btn) return;
  navPillAnimated.value = animate && navPillStyle.value.visible;
  navPillStyle.value = {
    left: btn.offsetLeft,
    width: btn.offsetWidth,
    visible: true,
  };
}

watch(activeTab, async () => {
  await nextTick();
  updateNavPill(true);
});

watch(
  () => shortStore.injection.running,
  async () => {
    await nextTick();
    updateNavPill(true);
  }
);

function openSettings(section?: SettingsSection) {
  if (section) settingsSection.value = section;
  activeTab.value = "settings";
}

// 仅在主工作台监听「未连接 → 已连接」上升沿，避免调整采样率或悬浮窗重复触发配置覆盖
watch(
  () => conn.status.connected,
  (now, prev) => {
    if (isMiniHud || !initialized.value) return;
    if (!prev && now) {
      void ctrl.handleDeviceConnected();
    } else if (prev && !now) {
      ctrl.overrideModalOpen = false;
    }
  }
);

const statusBadge = computed(() => {
  if (!conn.status.connected) {
    return {
      text: "OFFLINE",
      cls: "border-zinc-200 bg-zinc-50 text-zinc-500 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-400",
      dot: "bg-zinc-400 dark:bg-zinc-600",
    };
  }
  if (!tel.outputOn) {
    return {
      text: conn.status.is_mock ? "SIM · IDLE" : "STANDBY",
      cls: "border-zinc-300 bg-zinc-100 text-zinc-700 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300",
      dot: "bg-zinc-500 dark:bg-zinc-400",
    };
  }
  if (tel.mode === "CC") {
    return {
      text: "CC · LIMIT",
      cls: "border-red-300 bg-red-50 text-red-700 dark:border-red-500/50 dark:bg-red-500/15 dark:text-red-400",
      dot: "bg-red-500 animate-pulse",
    };
  }
  return {
    text: "CV · OK",
    cls: "border-emerald-300 bg-emerald-50 text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-500/10 dark:text-emerald-400",
    dot: "bg-emerald-500",
  };
});

function cycleTheme() {
  void themeStore.cycleMode();
}

async function toggleFullscreen() {
  try {
    isFullscreen.value = await tauriApi.toggleFullscreen();
  } catch (e) {
    ctrl.notify(String(e), "error");
  }
}

function handleFullscreenChange() {
  if (!isTauriEnv()) {
    isFullscreen.value = Boolean(document.fullscreenElement);
  }
}

function handleGlobalKeydown(e: KeyboardEvent) {
  if (e.key === "F11") {
    e.preventDefault();
    void toggleFullscreen();
    return;
  }
  if (e.key === "Escape" && conn.status.connected) {
    e.preventDefault();
    void ctrl.emergencyStop();
  }
}

onMounted(async () => {
  themeStore.init();
  chartDisplay.init();
  window.addEventListener("keydown", handleGlobalKeydown);
  document.addEventListener("fullscreenchange", handleFullscreenChange);

  await nextTick();
  updateNavPill(false);
  if (navContainerRef.value) {
    navResizeObserver = new ResizeObserver(() => updateNavPill(false));
    navResizeObserver.observe(navContainerRef.value);
  }

  if (isTauriEnv()) {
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
          activeTab.value = "workbench";
          consoleMode.value = "control";
        } else if (act.tab === "short") {
          activeTab.value = "workbench";
          consoleMode.value = "short";
        } else if (act.tab === "hw_presets" || act.tab === "settings") {
          activeTab.value = act.tab;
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
      if (!isMiniHud) {
        await mcpStore.load();
      }
    } catch (e) {
      ctrl.notify(`初始化快照失败: ${String(e)}`, "error");
    } finally {
      initialized.value = true;
    }

    if (!isMiniHud) {
      await conn.refreshPorts();
    }
  }
});

onBeforeUnmount(() => {
  themeStore.dispose();
  chartDisplay.dispose();
  navResizeObserver?.disconnect();
  window.removeEventListener("keydown", handleGlobalKeydown);
  document.removeEventListener("fullscreenchange", handleFullscreenChange);
  unlisteners.forEach((fn) => fn());
});
</script>

<template>
  <!-- 置顶迷你悬浮窗模式 -->
  <MiniHudView v-if="isMiniHud" />

  <!-- 主工作台模式 -->
  <div
    v-else
    class="flex h-screen w-screen flex-col overflow-hidden bg-[#f4f5f7] text-zinc-950 dark:bg-[#090a0d] dark:text-zinc-100"
  >
    <TopSafetyBar
      :theme-mode="themeStore.mode"
      :theme-label="themeStore.label"
      :is-fullscreen="isFullscreen"
      :in-settings="activeTab === 'settings'"
      @cycle-theme="cycleTheme"
      @toggle-fullscreen="toggleFullscreen"
      @open-settings="openSettings('mcp')"
    />

    <!-- 极简任务导航栏 + 右侧固定宽度的状态与主输出控制区（永不换行/移位） -->
    <nav
      class="flex shrink-0 items-center justify-between gap-2 border-b border-zinc-200 bg-white px-4 py-1.5 dark:border-zinc-800/90 dark:bg-[#0d0f14]"
    >
      <div ref="navContainerRef" class="relative flex shrink-0 items-center gap-1">
        <!-- 丝滑滑动激活胶囊 -->
        <div
          v-if="navPillStyle.visible"
          aria-hidden="true"
          class="pointer-events-none absolute top-0 bottom-0 rounded-md bg-zinc-900 dark:bg-[#232a38] dark:ring-1 dark:ring-inset dark:ring-zinc-500/65"
          :class="
            navPillAnimated
              ? 'transition-[transform,width] duration-220 ease-[cubic-bezier(0.22,1,0.36,1)]'
              : ''
          "
          :style="{
            width: `${navPillStyle.width}px`,
            transform: `translateX(${navPillStyle.left}px)`,
          }"
        />

        <button
          :ref="(el) => setNavBtnRef('workbench', el)"
          class="relative z-10 flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors duration-150"
          :class="
            activeTab === 'workbench'
              ? 'text-white dark:text-zinc-50'
              : 'text-zinc-600 hover:bg-zinc-100/80 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800/55 dark:hover:text-zinc-100'
          "
          @click="activeTab = 'workbench'"
        >
          <Gauge class="h-3.5 w-3.5" />
          <span>主控仪表台</span>
          <span
            v-if="shortStore.injection.running"
            class="h-1.5 w-1.5 rounded-full bg-red-500 animate-ping"
          />
        </button>

        <button
          :ref="(el) => setNavBtnRef('hw_presets', el)"
          class="relative z-10 flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors duration-150"
          :class="
            activeTab === 'hw_presets'
              ? 'text-white dark:text-zinc-50'
              : 'text-zinc-600 hover:bg-zinc-100/80 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800/55 dark:hover:text-zinc-100'
          "
          @click="activeTab = 'hw_presets'"
        >
          <ListChecks class="h-3.5 w-3.5" />
          <span>本机预设</span>
        </button>

        <button
          :ref="(el) => setNavBtnRef('settings', el)"
          class="relative z-10 flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors duration-150"
          :class="
            activeTab === 'settings'
              ? 'text-white dark:text-zinc-50'
              : 'text-zinc-600 hover:bg-zinc-100/80 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800/55 dark:hover:text-zinc-100'
          "
          @click="activeTab = 'settings'"
        >
          <Settings class="h-3.5 w-3.5" />
          <span>设置</span>
        </button>
      </div>

      <!-- 右侧：固定宽度状态灯 + 天花板锁 + 常驻输出开关 + 急停 -->
      <div class="flex shrink-0 items-center gap-2">
        <button
          v-if="shortStore.safety.ceiling_lock_enabled"
          class="flex h-7 items-center gap-1 rounded-md border border-amber-300 bg-amber-50 px-2 font-mono-num text-[11px] font-semibold text-amber-800 transition hover:border-amber-400 hover:bg-amber-100 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-400 dark:hover:border-amber-400 dark:hover:bg-amber-500/20"
          title="Rust 后端安全上限硬锁已生效（点击前往设置修改或解除）"
          @click="openSettings('safety')"
        >
          <ShieldCheck class="h-3.5 w-3.5" />
          <span>
            ≤{{ (shortStore.safety.max_voltage_mv / 1000).toFixed(2) }}V / ≤{{
              (shortStore.safety.max_current_ma / 1000).toFixed(1)
            }}A
          </span>
        </button>

        <div
          class="flex h-7 w-[112px] items-center justify-center gap-1.5 rounded-md border font-mono-num text-[11px] leading-none font-semibold tracking-wider"
          :class="statusBadge.cls"
        >
          <span class="h-1.5 w-1.5 shrink-0 rounded-full" :class="statusBadge.dot" />
          <span class="translate-y-[0.5px] leading-none">{{ statusBadge.text }}</span>
        </div>

        <button
          :disabled="!conn.status.connected || ctrl.busy"
          title="打开或关闭电源输出 (0x08)"
          class="inline-flex h-7 w-[96px] items-center justify-center gap-1.5 rounded-md text-xs leading-none font-semibold tracking-wide transition active:scale-95 disabled:opacity-35"
          :class="
            tel.outputOn
              ? 'bg-emerald-600 text-white hover:bg-emerald-700 dark:bg-emerald-500 dark:text-zinc-950 dark:hover:bg-emerald-400'
              : 'border border-emerald-600/45 bg-emerald-50 text-emerald-700 hover:bg-emerald-600 hover:text-white dark:border-emerald-500/45 dark:bg-emerald-500/10 dark:text-emerald-400 dark:hover:bg-emerald-500 dark:hover:text-zinc-950'
          "
          @click="ctrl.setOutput(!tel.outputOn)"
        >
          <Power class="h-3.5 w-3.5 shrink-0" />
          <span>{{ tel.outputOn ? "输出 ON" : "打开输出" }}</span>
        </button>

        <button
          title="紧急关闭输出并中止烧机任务 (快捷键 Esc)"
          :disabled="!conn.status.connected"
          class="inline-flex h-7 items-center justify-center gap-1.5 rounded-md bg-red-600 px-2.5 text-xs leading-none font-semibold tracking-wide text-white transition hover:bg-red-700 active:scale-95 disabled:opacity-35"
          @click="ctrl.emergencyStop()"
        >
          <ShieldAlert class="h-3.5 w-3.5 shrink-0" />
          <span>急停</span>
          <kbd class="my-[5px] inline-flex self-stretch items-center justify-center rounded bg-black/25 px-1.5 font-mono-num text-[9.5px] leading-none font-semibold tracking-wide">
            <span class="leading-none">ESC</span>
          </kbd>
        </button>
      </div>
    </nav>

    <!-- 主内容固定视口区：底部预留空间给收起态抽屉把手，展开抽屉时覆盖在上方不挤压页面 -->
    <main class="flex min-h-0 flex-1 flex-col overflow-hidden px-3 pt-2.5 pb-9">
      <div class="mx-auto flex min-h-0 w-full max-w-[1600px] flex-1 flex-col">
        <Transition name="view-fade" mode="out-in">
          <!-- 主控工作台（左侧 312px 顶部直达「常规供电 / 短路烧机」控制栏，右侧四联数显与实时遥测曲线左右严密对齐） -->
          <div
            v-if="activeTab === 'workbench'"
            key="workbench"
            class="flex min-h-0 flex-1 gap-2.5 overflow-hidden"
          >
            <!-- 左侧控制栏（整体上移对齐顶部，释放更多竖向控制空间） -->
            <div class="flex w-[312px] shrink-0 min-h-0 flex-col gap-2 overflow-hidden">
              <!-- 左侧控制台模式切换分段器（固定在顶部，随时在常规供电与短路烧机间无缝切换） -->
              <div class="shrink-0 pr-1">
                <div
                  class="relative grid h-8 grid-cols-2 rounded-lg border border-zinc-200 bg-zinc-100/90 p-0.5 dark:border-zinc-800 dark:bg-[#0d0f14]"
                >
                  <div
                    aria-hidden="true"
                    class="pointer-events-none absolute top-0.5 bottom-0.5 left-0.5 w-[calc(50%-2px)] rounded-md bg-zinc-900 shadow-xs transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)] dark:bg-[#232a38] dark:ring-1 dark:ring-inset dark:ring-zinc-500/65"
                    :class="consoleMode === 'short' ? 'translate-x-full' : 'translate-x-0'"
                  />
                  <button
                    class="relative z-10 inline-flex items-center justify-center gap-1.5 rounded-md text-xs font-medium transition-colors duration-150"
                    :class="
                      consoleMode === 'control'
                        ? 'text-white dark:text-zinc-50'
                        : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                    "
                    @click="consoleMode = 'control'"
                  >
                    <SlidersHorizontal class="h-3.5 w-3.5 shrink-0" />
                    <span>常规供电</span>
                  </button>
                  <button
                    class="relative z-10 inline-flex items-center justify-center gap-1.5 rounded-md text-xs font-medium transition-colors duration-150"
                    :class="
                      consoleMode === 'short'
                        ? 'text-white dark:text-zinc-50'
                        : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                    "
                    @click="consoleMode = 'short'"
                  >
                    <Flame class="h-3.5 w-3.5 shrink-0" />
                    <span>短路烧机</span>
                    <span
                      v-if="shortStore.injection.running"
                      class="h-1.5 w-1.5 shrink-0 rounded-full bg-red-500 animate-ping"
                    />
                  </button>
                </div>
              </div>

              <!-- 左侧可滚动控制面板内容区 -->
              <div class="min-h-0 flex-1 overflow-y-auto pr-1">
                <Transition name="rail-swap" mode="out-in">
                  <div
                    v-if="consoleMode === 'control'"
                    key="rail-control"
                    class="flex flex-col gap-2.5"
                  >
                    <ControlPanel />
                    <PresetBar />
                  </div>
                  <div v-else key="rail-short" class="flex flex-col gap-2.5">
                    <ShortDebugView @open-settings="openSettings('safety')" />
                  </div>
                </Transition>
              </div>
            </div>

            <!-- 右侧遥测主区（上方四联数显卡与下方实时遥测曲线共享列宽、严格对齐） -->
            <div class="flex min-h-0 min-w-0 flex-1 flex-col gap-2.5 overflow-hidden">
              <TelemetryReadout class="shrink-0" />

              <div class="min-h-0 min-w-0 flex-1 overflow-hidden">
                <RealtimeChart :dark-mode="themeStore.isDark" />
              </div>
            </div>
          </div>

          <!-- Tab 2: 本机预设 -->
          <div
            v-else-if="activeTab === 'hw_presets'"
            key="hw_presets"
            class="min-h-0 flex-1 overflow-y-auto"
          >
            <HardwarePresetsView />
          </div>

          <!-- Tab 3: 全局设置（左侧分类导航 + 右侧聚焦内容区） -->
          <div v-else key="settings" class="min-h-0 flex-1 overflow-hidden">
            <SettingsView v-model:section="settingsSection" />
          </div>
        </Transition>
      </div>
    </main>

    <!-- 底部可折叠串口 Hex / 事件 / 仿真 / MCP 审计日志抽屉 -->
    <HexMonitorDrawer @open-settings="(sec) => openSettings(sec)" />

    <!-- 连接后软件配置覆盖到电源确认弹窗 -->
    <ConfigOverrideModal />

    <!-- 全局右上角悬浮故障/状态告警弹窗（不占用任何页面布局） -->
    <FloatingAlertOverlay />
  </div>
</template>
