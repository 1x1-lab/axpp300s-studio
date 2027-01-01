<script setup lang="ts">
import { Gauge, ListChecks, Power, Settings, ShieldAlert, ShieldCheck } from "lucide-vue-next";
import { computed } from "vue";
import type { MainTab } from "../../composables/useAppLifecycle";
import { useSlidingIndicator } from "../../composables/useSlidingIndicator";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { useShortDebugStore } from "../../stores/shortDebug";
import { useTelemetryStore } from "../../stores/telemetry";
import { UiButton } from "../ui";

const props = defineProps<{
  activeTab: MainTab;
}>();

const emit = defineEmits<{
  (e: "update:activeTab", tab: MainTab): void;
  (e: "open-safety-settings"): void;
}>();

const conn = useConnectionStore();
const tel = useTelemetryStore();
const ctrl = useControlStore();
const shortStore = useShortDebugStore();

const tabRef = computed(() => props.activeTab);
const {
  containerRef: navContainerRef,
  setItemRef: setNavBtnRef,
  visible: navPillVisible,
  animated: navPillAnimated,
  indicatorStyle: navPillStyle,
} = useSlidingIndicator({
  axis: "x",
  activeKey: tabRef,
  deps: [() => shortStore.injection.running],
});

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

const NAV_ITEMS: Array<{ id: MainTab; label: string }> = [
  { id: "workbench", label: "主控仪表台" },
  { id: "hw_presets", label: "本机预设" },
  { id: "settings", label: "设置" },
];
</script>

<template>
  <!-- 极简任务导航栏 + 右侧固定宽度的状态与主输出控制区（永不换行/移位） -->
  <nav
    class="flex shrink-0 items-center justify-between gap-2 border-b border-zinc-200 bg-white px-4 py-1.5 dark:border-zinc-800/90 dark:bg-[#0d0f14]"
  >
    <div ref="navContainerRef" class="relative flex shrink-0 items-center gap-1">
      <div
        v-if="navPillVisible"
        aria-hidden="true"
        class="pointer-events-none absolute top-0 bottom-0 rounded-md bg-zinc-900 dark:bg-[#232a38] dark:ring-1 dark:ring-inset dark:ring-zinc-500/65"
        :class="
          navPillAnimated
            ? 'transition-[transform,width] duration-220 ease-[cubic-bezier(0.22,1,0.36,1)]'
            : ''
        "
        :style="navPillStyle"
      />

      <button
        v-for="item in NAV_ITEMS"
        :key="item.id"
        :ref="(el) => setNavBtnRef(item.id, el)"
        type="button"
        class="relative z-10 flex items-center gap-1.5 rounded-md px-3 py-1.5 text-xs font-medium transition-colors duration-150"
        :class="
          props.activeTab === item.id
            ? 'text-white dark:text-zinc-50'
            : 'text-zinc-600 hover:bg-zinc-100/80 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800/55 dark:hover:text-zinc-100'
        "
        @click="emit('update:activeTab', item.id)"
      >
        <Gauge v-if="item.id === 'workbench'" class="h-3.5 w-3.5" />
        <ListChecks v-else-if="item.id === 'hw_presets'" class="h-3.5 w-3.5" />
        <Settings v-else class="h-3.5 w-3.5" />
        <span>{{ item.label }}</span>
        <span
          v-if="item.id === 'workbench' && shortStore.injection.running"
          class="h-1.5 w-1.5 rounded-full bg-red-500 animate-ping"
        />
      </button>
    </div>

    <!-- 右侧：固定宽度状态灯 + 天花板锁 + 常驻输出开关 + 急停 -->
    <div class="flex shrink-0 items-center gap-2">
      <button
        v-if="shortStore.safety.ceiling_lock_enabled"
        type="button"
        class="flex h-7 items-center gap-1 rounded-md border border-amber-300 bg-amber-50 px-2 font-mono-num text-[11px] font-semibold text-amber-800 transition hover:border-amber-400 hover:bg-amber-100 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-400 dark:hover:border-amber-400 dark:hover:bg-amber-500/20"
        title="Rust 后端安全上限硬锁已生效（点击前往设置修改或解除）"
        @click="emit('open-safety-settings')"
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

      <UiButton
        :variant="tel.outputOn ? 'success' : 'success-outline'"
        size="sm"
        pressable
        :disabled="!conn.status.connected || ctrl.busy"
        title="打开或关闭电源输出 (0x08)"
        class="w-[96px] text-xs tracking-wide"
        @click="ctrl.setOutput(!tel.outputOn)"
      >
        <Power class="h-3.5 w-3.5 shrink-0" />
        <span>{{ tel.outputOn ? "输出 ON" : "打开输出" }}</span>
      </UiButton>

      <UiButton
        variant="danger"
        size="sm"
        pressable
        title="紧急关闭输出并中止烧机任务 (快捷键 Esc)"
        :disabled="!conn.status.connected"
        class="text-xs tracking-wide"
        @click="ctrl.emergencyStop()"
      >
        <ShieldAlert class="h-3.5 w-3.5 shrink-0" />
        <span>急停</span>
        <kbd class="my-[5px] inline-flex self-stretch items-center justify-center rounded bg-black/25 px-1.5 font-mono-num text-[9.5px] leading-none font-semibold tracking-wide">
          <span class="leading-none">ESC</span>
        </kbd>
      </UiButton>
    </div>
  </nav>
</template>
