<script setup lang="ts">
import { Bot, Info, Palette, PlugZap, ShieldCheck } from "lucide-vue-next";
import { computed, onMounted, ref } from "vue";
import { useSlidingIndicator } from "../../composables/useSlidingIndicator";
import { tauriApi } from "../../services/tauriApi";
import { useConnectionStore } from "../../stores/connection";
import { useMcpStore } from "../../stores/mcp";
import { useShortDebugStore } from "../../stores/shortDebug";
import { useTelemetryStore } from "../../stores/telemetry";
import { useThemeStore } from "../../stores/theme";
import AboutSection from "./AboutSection.vue";
import GeneralSettingsSection from "./GeneralSettingsSection.vue";
import McpSettingsSection from "./McpSettingsSection.vue";
import SafetyAndSyncSection from "./SafetyAndSyncSection.vue";
import type { SettingsSection } from "./safetyHelpers";
import SimDrillSection from "./SimDrillSection.vue";

export type { SettingsSection };

const props = withDefaults(
  defineProps<{
    section?: SettingsSection;
  }>(),
  {
    section: "safety",
  }
);

const emit = defineEmits<{
  (e: "update:section", value: SettingsSection): void;
}>();

const activeSection = computed<SettingsSection>({
  get: () => props.section,
  set: (v) => emit("update:section", v),
});

const conn = useConnectionStore();
const tel = useTelemetryStore();
const shortStore = useShortDebugStore();
const mcp = useMcpStore();
const themeStore = useThemeStore();

const safetySectionDirty = ref(false);
const appVersion = ref(__APP_VERSION__);

onMounted(async () => {
  const info = await tauriApi.getAppInfo();
  appVersion.value = info.version;
});

const maxV = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_voltage_mv / 1000 : 30.0
);
const maxI = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_current_ma / 1000 : 10.1
);

type NavDotTone = "muted" | "ok" | "warn" | "danger";

const navItems = computed(() => [
  {
    id: "safety" as SettingsSection,
    title: "保护与同步",
    subtitle: shortStore.safety.ceiling_lock_enabled
      ? `上限锁 ≤${maxV.value.toFixed(2)}V / ≤${maxI.value.toFixed(1)}A`
      : "未锁定 · 全量程",
    dotTone: (safetySectionDirty.value || shortStore.safety.ceiling_lock_enabled
      ? "warn"
      : "muted") as NavDotTone,
    dotPulse: safetySectionDirty.value,
    dirty: safetySectionDirty.value,
  },
  {
    id: "mcp" as SettingsSection,
    title: "MCP AI 服务",
    subtitle: mcp.status.running
      ? `在线 :${mcp.status.port}${mcp.status.allow_control ? "" : " 只读"}`
      : mcp.status.last_error
        ? "端口绑定异常"
        : "已关闭",
    dotTone: (mcp.status.running
      ? mcp.status.allow_control
        ? "ok"
        : "warn"
      : mcp.status.last_error
        ? "danger"
        : "muted") as NavDotTone,
    dotPulse: false,
    dirty: false,
  },
  {
    id: "general" as SettingsSection,
    title: "外观与常规",
    subtitle: `${themeStore.mode === "system" ? "跟随系统" : themeStore.mode === "dark" ? "深色" : "浅色"} · ${conn.status.poll_hz}Hz · ${tel.muted ? "静音" : "提示音"}`,
    dotTone: "muted" as NavDotTone,
    dotPulse: false,
    dirty: false,
  },
  {
    id: "sim" as SettingsSection,
    title: "模拟电源演练",
    subtitle: conn.status.is_mock ? "仿真电源在线" : "离线未启用",
    dotTone: (conn.status.is_mock ? "ok" : "muted") as NavDotTone,
    dotPulse: false,
    dirty: false,
  },
  {
    id: "about" as SettingsSection,
    title: "关于",
    subtitle: `v${appVersion.value}`,
    dotTone: "muted" as NavDotTone,
    dotPulse: false,
    dirty: false,
  },
]);

const {
  containerRef: sidebarListRef,
  setItemRef: setSidebarBtnRef,
  visible: sidebarPillVisible,
  animated: sidebarPillAnimated,
  indicatorStyle: sidebarPillStyle,
} = useSlidingIndicator({
  axis: "y",
  activeKey: activeSection,
});
</script>

<template>
  <div class="flex h-full min-h-0 gap-3 overflow-hidden">
    <!-- 左侧固定分组导航栏 -->
    <aside
      class="flex w-[196px] shrink-0 flex-col justify-between rounded-lg border border-line-subtle bg-surface-card p-2.5 xl:w-[216px]"
    >
      <div class="space-y-1">
        <div class="px-2 pt-1 pb-2">
          <div class="font-mono-num text-[10px] font-bold tracking-[0.14em] text-zinc-400 uppercase">
            SETTINGS
          </div>
          <div class="mt-0.5 text-xs font-semibold text-zinc-900 dark:text-zinc-100">
            上位机配置中心
          </div>
        </div>

        <div ref="sidebarListRef" class="relative space-y-1">
          <!-- 纵向滑动激活背景 -->
          <div
            v-if="sidebarPillVisible"
            aria-hidden="true"
            data-variant="sidebar"
            class="slide-pill pointer-events-none absolute inset-x-0 top-0 rounded-md"
            :class="
              sidebarPillAnimated
                ? 'transition-[transform,height] duration-220 ease-[cubic-bezier(0.22,1,0.36,1)]'
                : ''
            "
            :style="sidebarPillStyle"
          />

          <button
            v-for="item in navItems"
            :key="item.id"
            :ref="(el) => setSidebarBtnRef(item.id, el)"
            type="button"
            class="relative z-10 flex w-full items-center gap-2.5 rounded-md border border-transparent px-2.5 py-2 text-left transition-colors duration-150"
            :class="
              activeSection === item.id
                ? 'text-white dark:text-zinc-50'
                : 'text-zinc-700 hover:bg-zinc-100/80 dark:text-zinc-300 dark:hover:bg-zinc-800/55'
            "
            @click="activeSection = item.id"
          >
            <ShieldCheck v-if="item.id === 'safety'" class="h-4 w-4 shrink-0" />
            <Bot v-else-if="item.id === 'mcp'" class="h-4 w-4 shrink-0" />
            <Palette v-else-if="item.id === 'general'" class="h-4 w-4 shrink-0" />
            <PlugZap v-else-if="item.id === 'sim'" class="h-4 w-4 shrink-0" />
            <Info v-else class="h-4 w-4 shrink-0" />

            <div class="min-w-0 flex-1">
              <div class="flex items-center justify-between gap-1">
                <span class="truncate text-xs font-semibold">{{ item.title }}</span>
                <span
                  class="status-dot h-1.5 w-1.5 shrink-0 !translate-y-0 rounded-full"
                  :data-tone="item.dotTone"
                  :data-pulse="item.dotPulse || undefined"
                />
              </div>
              <div
                class="mt-0.5 truncate font-mono-num text-[10px]"
                :class="
                  activeSection === item.id
                    ? 'text-zinc-300 dark:text-zinc-400'
                    : 'text-zinc-400 dark:text-zinc-500'
                "
              >
                {{ item.dirty ? "存在未上送草稿" : item.subtitle }}
              </div>
            </div>
          </button>
        </div>
      </div>

      <!-- 底部设备连接状态摘要 -->
      <div
        class="rounded-md border border-line-subtle bg-surface-subtle px-2.5 py-2 text-[11px]"
      >
        <div class="flex items-center justify-between text-[10px] text-zinc-400">
          <span class="font-mono-num tracking-wider uppercase">DEVICE LINK</span>
          <span
            class="font-mono-num font-semibold"
            :class="conn.status.connected ? 'text-emerald-600 dark:text-emerald-400' : 'text-zinc-400'"
          >
            {{ conn.status.connected ? (conn.status.is_mock ? "SIM" : "ONLINE") : "OFFLINE" }}
          </span>
        </div>
        <div class="mt-1 truncate font-mono-num text-[11px] font-medium text-zinc-700 dark:text-zinc-300">
          {{
            conn.status.connected
              ? conn.status.is_mock
                ? "MOCK-PP300S"
                : `${conn.status.port_name} · ${conn.status.baud_rate}`
              : "尚未连接电源"
          }}
        </div>
      </div>
    </aside>

    <!-- 右侧内容面板（KeepAlive 保留未上送草稿） -->
    <section class="min-h-0 flex-1 overflow-y-auto pr-1">
      <Transition name="panel-fade" mode="out-in">
        <KeepAlive>
          <SafetyAndSyncSection
            v-if="activeSection === 'safety'"
            key="safety"
            @dirty-change="(d) => (safetySectionDirty = d)"
          />
          <McpSettingsSection v-else-if="activeSection === 'mcp'" key="mcp" />
          <GeneralSettingsSection v-else-if="activeSection === 'general'" key="general" />
          <SimDrillSection v-else-if="activeSection === 'sim'" key="sim" />
          <AboutSection v-else key="about" />
        </KeepAlive>
      </Transition>
    </section>
  </div>
</template>
