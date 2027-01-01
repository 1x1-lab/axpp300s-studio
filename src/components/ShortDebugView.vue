<script setup lang="ts">
import {
  Activity,
  Play,
  Settings,
  ShieldCheck,
  Square,
  TrendingUp,
  Zap,
} from "lucide-vue-next";
import { computed, ref } from "vue";
import { useConnectionStore } from "../stores/connection";
import { useShortDebugStore } from "../stores/shortDebug";
import { useTelemetryStore } from "../stores/telemetry";
import {
  formatFinalNumber,
  guardBeforeInput,
  guardInputNumber,
  rememberValidValue,
} from "../utils/numberInput";
import HelpTip from "./HelpTip.vue";

const emit = defineEmits<{
  (e: "open-settings"): void;
}>();

const conn = useConnectionStore();
const tel = useTelemetryStore();
const shortStore = useShortDebugStore();

const modeTab = ref<"step" | "pulse" | "ramp">("step");
const stepCurrents = [0.1, 0.2, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0];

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

function applyGuarded(e: Event, max: number, decimals: number, setter: (v: number) => void) {
  const v = guardInputNumber(e, max, decimals);
  if (v !== null) setter(v);
}
</script>

<template>
  <!-- 顶部精简安全护栏状态条（点击直达「设置」调整上限与保护策略） -->
  <button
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
  <div
    class="flex flex-col gap-1.5 rounded-lg border border-zinc-200 bg-white p-2.5 dark:border-zinc-800/90 dark:bg-[#111318]"
  >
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
  </div>

  <!-- 核心功能卡：烧机故障注入（阶梯 / 脉冲 / 缓升） -->
  <div
    class="flex flex-col gap-2 rounded-lg border border-zinc-200 bg-white p-2.5 dark:border-zinc-800/90 dark:bg-[#111318]"
  >
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-1.5">
        <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          烧机故障注入
        </h3>
        <HelpTip
          :text="
            modeTab === 'pulse'
              ? '脉冲烧机：由 Rust 后端精准周期通断，让故障元件在热成像仪下周期性闪亮，同时防止大面积铜皮热扩散或烧断细走线。'
              : modeTab === 'ramp'
                ? '自动缓升：从低电流温和抬高限流，一旦热点发热达到目标停靠功率（如 1.5W）即自动保持，便于热成像安全定位。'
                : '阶梯加流：手动点击安全电流挡位逐步抬流，边观察热成像或松香烟边查短路；开启/关闭输出直接用右上角常驻按钮。'
          "
        />
      </div>

      <div
        class="flex rounded-md border border-zinc-200 bg-zinc-100 p-0.5 text-[11px] dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <button
          class="inline-flex h-6 items-center gap-1 rounded px-2 font-medium transition"
          :class="
            modeTab === 'step'
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
              : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
          "
          @click="modeTab = 'step'"
        >
          <Zap class="h-3 w-3" />
          <span>阶梯</span>
        </button>
        <button
          class="inline-flex h-6 items-center gap-1 rounded px-2 font-medium transition"
          :class="
            modeTab === 'pulse'
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
              : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
          "
          @click="modeTab = 'pulse'"
        >
          <Activity class="h-3 w-3" />
          <span>脉冲</span>
        </button>
        <button
          class="inline-flex h-6 items-center gap-1 rounded px-2 font-medium transition"
          :class="
            modeTab === 'ramp'
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
              : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
          "
          @click="modeTab = 'ramp'"
        >
          <TrendingUp class="h-3 w-3" />
          <span>缓升</span>
        </button>
      </div>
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

      <div class="relative flex items-center">
        <input
          :value="shortStore.injectVoltageV"
          type="text"
          inputmode="decimal"
          autocomplete="off"
          class="h-7 w-[76px] rounded-md border border-zinc-300 bg-white pr-5 pl-1.5 text-right font-mono-num text-[13px] font-semibold text-zinc-950 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-50 dark:focus:border-zinc-300"
          @focus="rememberValidValue"
          @beforeinput="guardBeforeInput($event, maxV, 2)"
          @input="applyGuarded($event, maxV, 2, (v) => (shortStore.injectVoltageV = v))"
          @blur="shortStore.injectVoltageV = formatFinalNumber($event, 0.1, maxV, 2)"
        />
        <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] font-medium text-zinc-400">
          V
        </span>
      </div>
    </div>

    <!-- Tab A/B/C: 手动阶梯 / 脉冲烧机 / 自动安全缓升 -->
    <Transition name="panel-fade" mode="out-in">
    <div v-if="modeTab === 'step'" key="step" class="space-y-2">
      <div class="grid grid-cols-4 gap-1.5">
        <button
          v-for="a in stepCurrents"
          :key="a"
          :disabled="!conn.status.connected || a > maxI"
          class="inline-flex h-7 items-center justify-center rounded-md border font-mono-num text-xs font-semibold transition active:scale-95 disabled:opacity-30"
          :class="
            Math.abs(shortStore.injectCurrentA - a) < 0.01
              ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#232a38] dark:text-zinc-50'
              : 'border-zinc-200 bg-zinc-50 text-zinc-700 enabled:hover:border-zinc-400 enabled:hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-[#171b24]'
          "
          @click="shortStore.applyStepCurrent(a)"
        >
          <span>{{ a.toFixed(1) }}A</span>
        </button>
      </div>

      <div class="grid grid-cols-5 items-center gap-1">
        <button
          :disabled="!conn.status.connected || shortStore.injectCurrentA <= 0.05 + 1e-9"
          class="inline-flex h-7 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[11px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
          @click="shortStore.applyStepCurrent(shortStore.injectCurrentA - 0.5)"
        >
          <span>-0.5</span>
        </button>
        <button
          :disabled="!conn.status.connected || shortStore.injectCurrentA <= 0.05 + 1e-9"
          class="inline-flex h-7 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[11px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
          @click="shortStore.applyStepCurrent(shortStore.injectCurrentA - 0.1)"
        >
          <span>-0.1</span>
        </button>
        <div class="text-center font-mono-num text-xs font-semibold text-zinc-900 dark:text-zinc-100">
          {{ shortStore.injectCurrentA.toFixed(2) }}A
        </div>
        <button
          :disabled="!conn.status.connected || shortStore.injectCurrentA >= maxI - 1e-9"
          class="inline-flex h-7 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[11px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
          @click="shortStore.applyStepCurrent(shortStore.injectCurrentA + 0.1)"
        >
          <span>+0.1</span>
        </button>
        <button
          :disabled="!conn.status.connected || shortStore.injectCurrentA >= maxI - 1e-9"
          class="inline-flex h-7 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[11px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
          @click="shortStore.applyStepCurrent(shortStore.injectCurrentA + 0.5)"
        >
          <span>+0.5</span>
        </button>
      </div>
    </div>

    <!-- Tab B: 脉冲烧机 -->
    <div v-else-if="modeTab === 'pulse'" key="pulse" class="space-y-2">
      <div
        class="grid grid-cols-2 gap-x-2 gap-y-1.5 rounded-md border border-zinc-200 bg-zinc-50/60 p-2 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div class="flex items-center justify-between gap-1">
          <label class="text-[11px] text-zinc-500">脉冲电流</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.injectCurrentA"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-4 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, maxI, 2)"
              @input="applyGuarded($event, maxI, 2, (v) => (shortStore.injectCurrentA = v))"
              @blur="shortStore.injectCurrentA = formatFinalNumber($event, 0.05, maxI, 2)"
            />
            <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="text-[11px] text-zinc-500">循环轮数</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.pulseMaxCycles"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              title="0 表示持续脉冲直到手动停止"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 500, 0)"
              @input="applyGuarded($event, 500, 0, (v) => (shortStore.pulseMaxCycles = v))"
              @blur="shortStore.pulseMaxCycles = formatFinalNumber($event, 0, 500, 0)"
            />
            <span class="pointer-events-none absolute right-1.5 text-[10px] text-zinc-400">轮</span>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="text-[11px] text-zinc-500">导通时长</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.pulseOnMs"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-5 pl-1 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 15000, 0)"
              @input="applyGuarded($event, 15000, 0, (v) => (shortStore.pulseOnMs = v))"
              @blur="shortStore.pulseOnMs = formatFinalNumber($event, 200, 15000, 0)"
            />
            <span class="pointer-events-none absolute right-1 font-mono-num text-[9.5px] text-zinc-400">ms</span>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="text-[11px] text-zinc-500">休止冷却</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.pulseOffMs"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-5 pl-1 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 30000, 0)"
              @input="applyGuarded($event, 30000, 0, (v) => (shortStore.pulseOffMs = v))"
              @blur="shortStore.pulseOffMs = formatFinalNumber($event, 200, 30000, 0)"
            />
            <span class="pointer-events-none absolute right-1 font-mono-num text-[9.5px] text-zinc-400">ms</span>
          </div>
        </div>
      </div>

      <div class="flex items-center justify-between gap-2">
        <span
          v-if="shortStore.injection.running && shortStore.injection.mode === 'pulse'"
          class="inline-flex items-center gap-1.5 rounded border px-2 py-1 text-[11px] font-medium"
          :class="
            shortStore.injection.phase_on
              ? 'border-red-300 bg-red-50 text-red-700 dark:border-red-500/40 dark:bg-red-500/15 dark:text-red-400'
              : 'border-zinc-300 bg-zinc-100 text-zinc-700 dark:border-zinc-700 dark:bg-zinc-900 dark:text-zinc-300'
          "
        >
          <span
            class="h-1.5 w-1.5 rounded-full"
            :class="shortStore.injection.phase_on ? 'bg-red-500 animate-ping' : 'bg-zinc-400'"
          />
          <span>{{ shortStore.injection.detail }}</span>
        </span>
        <span v-else class="font-mono-num text-[11px] text-zinc-400">STANDBY · 0轮=持续</span>

        <button
          v-if="!shortStore.injection.running"
          :disabled="!conn.status.connected"
          class="inline-flex h-8 items-center justify-center gap-1.5 rounded-md bg-zinc-900 px-3.5 text-xs font-medium text-white enabled:hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
          @click="shortStore.startPulse()"
        >
          <Play class="h-3.5 w-3.5" />
          <span>启动脉冲</span>
        </button>
        <button
          v-else
          class="inline-flex h-8 items-center justify-center gap-1.5 rounded-md bg-red-600 px-3.5 text-xs font-medium text-white hover:bg-red-700"
          @click="shortStore.stopInjection(true)"
        >
          <Square class="h-3.5 w-3.5" />
          <span>停止断电</span>
        </button>
      </div>
    </div>

    <!-- Tab C: 自动安全缓升 -->
    <div v-else key="ramp" class="space-y-2">
      <div
        class="grid grid-cols-2 gap-x-2 gap-y-1.5 rounded-md border border-zinc-200 bg-zinc-50/60 p-2 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div class="flex items-center justify-between gap-1">
          <label class="text-[11px] text-zinc-500">起始电流</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.rampStartA"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-4 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, maxI, 2)"
              @input="applyGuarded($event, maxI, 2, (v) => (shortStore.rampStartA = v))"
              @blur="shortStore.rampStartA = formatFinalNumber($event, 0.05, maxI, 2)"
            />
            <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="text-[11px] text-zinc-500">最高电流</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.rampEndA"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-4 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, maxI, 2)"
              @input="applyGuarded($event, maxI, 2, (v) => (shortStore.rampEndA = v))"
              @blur="shortStore.rampEndA = formatFinalNumber($event, 0.05, maxI, 2)"
            />
            <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="text-[11px] text-zinc-500">单步增量</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.rampStepA"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-4 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, maxI, 2)"
              @input="applyGuarded($event, maxI, 2, (v) => (shortStore.rampStepA = v))"
              @blur="shortStore.rampStepA = formatFinalNumber($event, 0.01, maxI, 2)"
            />
            <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="text-[11px] text-zinc-500">步进间隔</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.rampIntervalMs"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-5 pl-1 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 30000, 0)"
              @input="applyGuarded($event, 30000, 0, (v) => (shortStore.rampIntervalMs = v))"
              @blur="shortStore.rampIntervalMs = formatFinalNumber($event, 300, 30000, 0)"
            />
            <span class="pointer-events-none absolute right-1 font-mono-num text-[9.5px] text-zinc-400">ms</span>
          </div>
        </div>

        <div class="col-span-2 flex items-center justify-between gap-1.5">
          <label class="text-[11px] text-zinc-500">目标停靠功率（达此自动保持）</label>
          <div class="relative flex items-center">
            <input
              :value="shortStore.rampStopPowerW ?? 0"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              placeholder="1.5"
              class="h-7 w-[68px] rounded border border-zinc-300 bg-white pr-4 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 310, 2)"
              @input="applyGuarded($event, 310, 2, (v) => (shortStore.rampStopPowerW = v))"
              @blur="shortStore.rampStopPowerW = formatFinalNumber($event, 0, 310, 2)"
            />
            <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">W</span>
          </div>
        </div>
      </div>

      <div class="flex items-center justify-between gap-2">
        <span class="truncate font-mono-num text-[11px] text-zinc-400">
          {{ shortStore.injection.running ? shortStore.injection.detail : "STANDBY" }}
        </span>
        <div class="flex shrink-0 gap-1.5">
          <button
            v-if="!shortStore.injection.running"
            :disabled="!conn.status.connected"
            class="inline-flex h-8 items-center justify-center gap-1.5 rounded-md bg-zinc-900 px-3.5 text-xs font-medium text-white enabled:hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
            @click="shortStore.startRamp()"
          >
            <TrendingUp class="h-3.5 w-3.5" />
            <span>启动缓升</span>
          </button>
          <template v-else>
            <button
              class="inline-flex h-8 items-center rounded-md border border-zinc-300 bg-white px-2.5 text-xs text-zinc-700 hover:bg-zinc-100 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-200 dark:hover:bg-zinc-800"
              @click="shortStore.stopInjection(false)"
            >
              <span>保持</span>
            </button>
            <button
              class="inline-flex h-8 items-center rounded-md bg-red-600 px-2.5 text-xs font-medium text-white hover:bg-red-700"
              @click="shortStore.stopInjection(true)"
            >
              <span>停止断电</span>
            </button>
          </template>
        </div>
      </div>
    </div>
    </Transition>
  </div>
</template>
