<script setup lang="ts">
import { Activity, Settings, ShieldCheck, TrendingUp, Zap } from "lucide-vue-next";
import { computed, ref } from "vue";
import { useShortDebugStore } from "../../stores/shortDebug";
import { useTelemetryStore } from "../../stores/telemetry";
import { HelpTip, UiCard, UiNumberInput, UiSegmented, type UiSegmentedOption } from "../ui";
import ShortPulsePane from "./ShortPulsePane.vue";
import ShortRampPane from "./ShortRampPane.vue";
import ShortStepPane from "./ShortStepPane.vue";

const emit = defineEmits<{
  (e: "open-settings"): void;
}>();

const tel = useTelemetryStore();
const shortStore = useShortDebugStore();

const modeTab = ref<"step" | "pulse" | "ramp">("step");

const MODE_OPTIONS: UiSegmentedOption[] = [
  { value: "step", label: "阶梯", icon: Zap },
  { value: "pulse", label: "脉冲", icon: Activity },
  { value: "ramp", label: "缓升", icon: TrendingUp },
];

const maxV = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_voltage_mv / 1000 : 30.0
);
const maxI = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_current_ma / 1000 : 10.1
);

const timeoutProgressPct = computed(() => {
  if (!shortStore.safety.ceiling_lock_enabled || shortStore.safety.max_continuous_on_sec <= 0) {
    return 0;
  }
  const sec = tel.latest?.continuous_on_sec ?? 0;
  return Math.min(100, (sec / shortStore.safety.max_continuous_on_sec) * 100);
});

const modeHelpText = computed(() =>
  modeTab.value === "pulse"
    ? "脉冲烧机：由 Rust 后端精准周期通断，让故障元件在热成像仪下周期性闪亮，同时防止大面积铜皮热扩散或烧断细走线。"
    : modeTab.value === "ramp"
      ? "自动缓升：从低电流温和抬高限流，一旦热点发热达到目标停靠功率（如 1.5W）即自动保持，便于热成像安全定位。"
      : "阶梯加流：手动点击安全电流挡位逐步抬流，边观察热成像或松香烟边查短路；开启/关闭输出直接用右上角常驻按钮。"
);
</script>

<template>
  <!-- 顶部精简安全护栏状态条 -->
  <button
    type="button"
    class="flex w-full items-center justify-between gap-2 rounded-lg border px-3 py-2 text-left text-xs transition"
    :class="
      shortStore.safety.ceiling_lock_enabled
        ? 'border-amber-300 bg-amber-50/70 text-amber-900 hover:border-amber-400 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-300 dark:hover:border-amber-400/70 dark:hover:bg-amber-500/15'
        : 'border-zinc-200 bg-white text-zinc-600 hover:border-zinc-400 dark:border-zinc-800 dark:bg-[#111318] dark:text-zinc-400 dark:hover:border-zinc-600'
    "
    @click="emit('open-settings')"
  >
    <div class="flex min-w-0 items-center gap-2">
      <ShieldCheck
        class="h-3.5 w-3.5 shrink-0"
        :class="shortStore.safety.ceiling_lock_enabled ? 'text-amber-500' : 'text-zinc-400'"
      />
      <span class="truncate font-mono-num text-[11px] font-medium">
        <template v-if="shortStore.safety.ceiling_lock_enabled">
          上限锁 ≤{{ maxV.toFixed(2) }}V / ≤{{ maxI.toFixed(1) }}A
        </template>
        <template v-else>
          护栏未锁 · 30V / 10.1A
        </template>
      </span>
    </div>
    <span class="inline-flex shrink-0 items-center gap-1 text-[11px] font-medium opacity-80">
      <Settings class="h-3 w-3" />
      <span>保护设置</span>
    </span>
  </button>

  <!-- 实时短路阻抗诊断卡 -->
  <UiCard padding="sm" class="flex flex-col gap-1.5">
    <div class="flex items-center justify-between gap-2">
      <span class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
        实时短路诊断
      </span>
      <span
        class="rounded px-2 py-0.5 font-mono-num text-[11px] font-semibold"
        :class="
          tel.shortDiagnosis.level === 'dead_short'
            ? 'bg-red-50 text-red-700 dark:bg-red-500/15 dark:text-red-400'
            : tel.shortDiagnosis.level === 'partial_short'
              ? 'bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-400'
              : tel.shortDiagnosis.level === 'normal'
                ? 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-400'
                : 'bg-zinc-100 text-zinc-600 dark:bg-zinc-800 dark:text-zinc-400'
        "
      >
        {{ tel.shortDiagnosis.label }}
      </span>
    </div>
    <p class="text-[11px] leading-relaxed text-zinc-500 dark:text-zinc-400">
      {{ tel.shortDiagnosis.hint }}
    </p>
    <div
      v-if="shortStore.safety.ceiling_lock_enabled && shortStore.safety.max_continuous_on_sec > 0"
      class="space-y-1 pt-0.5"
    >
      <div class="flex justify-between font-mono-num text-[10px] text-zinc-500">
        <span>超时断电计时</span>
        <span>
          {{ Math.floor(tel.latest?.continuous_on_sec ?? 0) }}s /
          {{ shortStore.safety.max_continuous_on_sec }}s
        </span>
      </div>
      <div class="h-1 w-full overflow-hidden rounded-full bg-zinc-200 dark:bg-zinc-800">
        <div
          class="h-full transition-all duration-300"
          :class="timeoutProgressPct > 75 ? 'bg-red-500' : 'bg-zinc-900 dark:bg-zinc-200'"
          :style="{ width: `${timeoutProgressPct}%` }"
        />
      </div>
    </div>
  </UiCard>

  <!-- 核心功能卡：烧机故障注入（阶梯 / 脉冲 / 缓升） -->
  <UiCard padding="sm" class="flex flex-col gap-2">
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-1.5">
        <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          烧机故障注入
        </h3>
        <HelpTip :text="modeHelpText" />
      </div>

      <UiSegmented
        :model-value="modeTab"
        :options="MODE_OPTIONS"
        size="md"
        @update:model-value="(v) => (modeTab = v as 'step' | 'pulse' | 'ramp')"
      />
    </div>

    <!-- 公共注入电压基准框 -->
    <div
      class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/60 px-2.5 py-2 dark:border-zinc-800 dark:bg-[#0d0f14]"
    >
      <div class="flex items-center gap-1.5">
        <span class="whitespace-nowrap text-xs font-semibold text-zinc-900 dark:text-zinc-100">
          注入电压
        </span>
        <HelpTip :text="`建议不超过待测电源轨额定耐压，查死短路常用 1.0V 起步。当前上限 ${maxV.toFixed(2)}V / ${maxI.toFixed(2)}A。`" />
      </div>

      <UiNumberInput
        :model-value="shortStore.injectVoltageV"
        :min="0.1"
        :max="maxV"
        :decimals="2"
        unit="V"
        bold
        width-class="w-[76px] text-[13px]"
        @update:model-value="(v) => (shortStore.injectVoltageV = Number(v))"
      />
    </div>

    <!-- Tab A/B/C: 手动阶梯 / 脉冲烧机 / 自动安全缓升 -->
    <Transition name="panel-fade" mode="out-in">
      <ShortStepPane v-if="modeTab === 'step'" key="step" :max-i="maxI" />
      <ShortPulsePane v-else-if="modeTab === 'pulse'" key="pulse" :max-i="maxI" />
      <ShortRampPane v-else key="ramp" :max-i="maxI" />
    </Transition>
  </UiCard>
</template>
