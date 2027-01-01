<script setup lang="ts">
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Flame, SlidersHorizontal } from "lucide-vue-next";
import { ref } from "vue";
import RealtimeChart from "./components/chart/RealtimeChart.vue";
import HexMonitorDrawer from "./components/drawer/HexMonitorDrawer.vue";
import ConfigOverrideModal from "./components/layout/ConfigOverrideModal.vue";
import FloatingAlertOverlay from "./components/layout/FloatingAlertOverlay.vue";
import MainNavBar from "./components/layout/MainNavBar.vue";
import MiniHudView from "./components/layout/MiniHudView.vue";
import TopSafetyBar from "./components/layout/TopSafetyBar.vue";
import SettingsView, { type SettingsSection } from "./components/settings/SettingsView.vue";
import ControlPanel from "./components/workbench/ControlPanel.vue";
import HardwarePresetsView from "./components/workbench/HardwarePresetsView.vue";
import PresetBar from "./components/workbench/PresetBar.vue";
import ShortDebugView from "./components/workbench/ShortDebugView.vue";
import TelemetryReadout from "./components/workbench/TelemetryReadout.vue";
import { type ConsoleMode, type MainTab, useAppLifecycle } from "./composables/useAppLifecycle";
import { isTauriEnv } from "./services/tauriApi";
import { useShortDebugStore } from "./stores/shortDebug";
import { useThemeStore } from "./stores/theme";

const isMiniHud =
  new URLSearchParams(window.location.search).get("window") === "mini-hud" ||
  window.location.hash.includes("mini-hud") ||
  (isTauriEnv() && getCurrentWindow().label === "mini-hud");

const shortStore = useShortDebugStore();
const themeStore = useThemeStore();

const activeTab = ref<MainTab>("workbench");
const consoleMode = ref<ConsoleMode>("control");
const settingsSection = ref<SettingsSection>("safety");

const { isFullscreen, toggleFullscreen } = useAppLifecycle({
  isMiniHud,
  activeTab,
  consoleMode,
});

function openSettings(section?: SettingsSection) {
  if (section) settingsSection.value = section;
  activeTab.value = "settings";
}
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
      @cycle-theme="themeStore.cycleMode()"
      @toggle-fullscreen="toggleFullscreen"
      @open-settings="openSettings('mcp')"
    />

    <MainNavBar
      :active-tab="activeTab"
      @update:active-tab="(t) => (activeTab = t)"
      @open-safety-settings="openSettings('safety')"
    />

    <!-- 主内容固定视口区：底部预留空间给收起态抽屉把手，展开抽屉时覆盖在上方不挤压页面 -->
    <main class="flex min-h-0 flex-1 flex-col overflow-hidden px-3 pt-2.5 pb-9">
      <div class="mx-auto flex min-h-0 w-full max-w-[1600px] flex-1 flex-col">
        <Transition name="view-fade" mode="out-in">
          <!-- 主控工作台 -->
          <div
            v-if="activeTab === 'workbench'"
            key="workbench"
            class="flex min-h-0 flex-1 gap-2.5 overflow-hidden"
          >
            <!-- 左侧 312px 控制栏 -->
            <div class="flex w-[312px] shrink-0 min-h-0 flex-col gap-2 overflow-hidden">
              <!-- 模式切换分段器（常规供电 / 短路烧机） -->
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
                    type="button"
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
                    type="button"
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

          <!-- Tab 3: 全局设置 -->
          <div v-else key="settings" class="min-h-0 flex-1 overflow-hidden">
            <SettingsView v-model:section="settingsSection" />
          </div>
        </Transition>
      </div>
    </main>

    <HexMonitorDrawer @open-settings="(sec) => openSettings(sec)" />
    <ConfigOverrideModal />
    <FloatingAlertOverlay />
  </div>
</template>
