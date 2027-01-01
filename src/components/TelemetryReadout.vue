<script setup lang="ts">
import { RotateCcw, Thermometer, Zap } from "lucide-vue-next";
import { computed } from "vue";
import { useControlStore } from "../stores/control";
import { useShortDebugStore } from "../stores/shortDebug";
import { useTelemetryStore } from "../stores/telemetry";
import HelpTip from "./HelpTip.vue";

const tel = useTelemetryStore();
const ctrl = useControlStore();
const shortStore = useShortDebugStore();

const formattedR = computed(() => {
  if (!tel.outputOn) return "---";
  if (tel.resistanceOhm === null) return "OPEN";
  if (tel.resistanceOhm >= 100) return tel.resistanceOhm.toFixed(1);
  return tel.resistanceOhm.toFixed(2);
});

const formattedMinR = computed(() => {
  if (tel.minResistanceOhm === null) return "---";
  if (tel.minResistanceOhm >= 100) return `${tel.minResistanceOhm.toFixed(1)}Ω`;
  return `${tel.minResistanceOhm.toFixed(2)}Ω`;
});

const rColorClass = computed(() => {
  const lvl = tel.shortDiagnosis.level;
  if (lvl === "dead_short") return "text-red-600 dark:text-red-400";
  if (lvl === "partial_short") return "text-amber-600 dark:text-amber-400";
  if (lvl === "normal" || lvl === "open") return "text-emerald-600 dark:text-emerald-400";
  return "text-zinc-400 dark:text-zinc-600";
});

const rCardClass = computed(() => {
  const lvl = tel.shortDiagnosis.level;
  if (lvl === "dead_short") {
    return "border-red-300 bg-white dark:border-red-500/50 dark:bg-[#111318]";
  }
  if (lvl === "partial_short") {
    return "border-amber-300 bg-white dark:border-amber-500/45 dark:bg-[#111318]";
  }
  if (tel.shortClearedFlash) {
    return "border-emerald-500 bg-white ring-1 ring-emerald-500/40 dark:border-emerald-400 dark:bg-[#111318]";
  }
  return "border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]";
});

const formattedDuration = computed(() => {
  const sec = Math.floor(tel.latest?.continuous_on_sec ?? 0);
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
});

const vinLow = computed(
  () => tel.inputVoltageV > 0.5 && tel.inputVoltageV < shortStore.safety.vin_low_warn_v
);
const tempHigh = computed(() => tel.tempC >= shortStore.safety.temp_warn_c);
</script>

<template>
  <!-- SpaceX 极简四联遥测数显（与下方实时遥测曲线左右严密对齐，紧凑防换行） -->
  <section class="grid grid-cols-4 gap-2">
    <!-- VOUT + VIN / TEMP -->
    <div
      class="min-w-0 rounded-lg border border-zinc-200 bg-white px-3 py-2 dark:border-zinc-800/90 dark:bg-[#111318]"
    >
      <div class="flex items-center justify-between gap-1.5">
        <span class="truncate text-[10px] font-semibold tracking-[0.1em] text-zinc-500 uppercase">
          VOUT · 输出电压
        </span>
        <span class="shrink-0 whitespace-nowrap font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
          SET {{ ctrl.shadow.vset_mv !== null ? (ctrl.shadow.vset_mv / 1000).toFixed(2) + "V" : "--" }}
        </span>
      </div>

      <div class="mt-1 flex items-baseline justify-between gap-1">
        <span
          class="truncate font-mono-num text-[26px] leading-none font-semibold tracking-tight"
          :class="tel.outputOn ? 'text-zinc-950 dark:text-zinc-50' : 'text-zinc-400 dark:text-zinc-600'"
        >
          {{ tel.voltageV.toFixed(3) }}
        </span>
        <span class="shrink-0 font-mono-num text-xs font-medium text-zinc-400 dark:text-zinc-500">V</span>
      </div>

      <div
        class="mt-1.5 flex items-center justify-between gap-1.5 border-t border-zinc-100 pt-1 font-mono-num text-[10px] dark:border-zinc-800/70"
      >
        <div class="flex min-w-0 items-center gap-1 whitespace-nowrap" title="电源输入电压 VIN">
          <Zap class="h-3 w-3 shrink-0" :class="vinLow ? 'text-red-500' : 'text-zinc-400'" />
          <span class="text-[9.5px] font-semibold tracking-wider text-zinc-400">VIN</span>
          <span
            class="truncate font-semibold"
            :class="vinLow ? 'text-red-600 dark:text-red-400' : 'text-zinc-700 dark:text-zinc-300'"
          >
            {{ tel.inputVoltageV.toFixed(2) }}V
          </span>
        </div>

        <div class="flex shrink-0 items-center gap-1 whitespace-nowrap" title="电源机身温度">
          <Thermometer class="h-3 w-3 shrink-0" :class="tempHigh ? 'text-amber-500' : 'text-zinc-400'" />
          <span
            class="font-semibold"
            :class="tempHigh ? 'text-amber-600 dark:text-amber-400' : 'text-zinc-700 dark:text-zinc-300'"
          >
            {{ tel.tempC.toFixed(1) }}℃
          </span>
        </div>
      </div>
    </div>

    <!-- IOUT + PEAK I / mAh -->
    <div
      class="min-w-0 rounded-lg border px-3 py-2 transition"
      :class="
        tel.outputOn && tel.mode === 'CC'
          ? 'border-red-300 bg-white dark:border-red-500/50 dark:bg-[#111318]'
          : 'border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]'
      "
    >
      <div class="flex items-center justify-between gap-1.5">
        <span class="truncate text-[10px] font-semibold tracking-[0.1em] text-zinc-500 uppercase">
          IOUT · 输出电流
        </span>
        <span class="shrink-0 whitespace-nowrap font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
          SET {{ ctrl.shadow.iset_ma !== null ? (ctrl.shadow.iset_ma / 1000).toFixed(2) + "A" : "--" }}
        </span>
      </div>

      <div class="mt-1 flex items-baseline justify-between gap-1">
        <span
          class="truncate font-mono-num text-[26px] leading-none font-semibold tracking-tight"
          :class="
            !tel.outputOn
              ? 'text-zinc-400 dark:text-zinc-600'
              : tel.mode === 'CC'
                ? 'text-red-600 dark:text-red-400'
                : 'text-blue-600 dark:text-sky-400'
          "
        >
          {{ tel.currentA.toFixed(3) }}
        </span>
        <span class="shrink-0 font-mono-num text-xs font-medium text-zinc-400 dark:text-zinc-500">A</span>
      </div>

      <div
        class="mt-1.5 flex items-center justify-between gap-1.5 border-t border-zinc-100 pt-1 font-mono-num text-[10px] dark:border-zinc-800/70"
      >
        <div class="flex min-w-0 items-center gap-1 whitespace-nowrap" title="本次调试峰值电流">
          <span class="text-[9.5px] font-semibold tracking-wider text-zinc-400">PEAK</span>
          <span class="truncate font-semibold text-blue-600 dark:text-sky-400">
            {{ tel.peakCurrentA.toFixed(3) }}A
          </span>
        </div>

        <span class="shrink-0 whitespace-nowrap font-medium text-zinc-600 dark:text-zinc-400" title="累计输出电量">
          {{ (tel.latest?.mah_acc ?? 0).toFixed(2) }} mAh
        </span>
      </div>
    </div>

    <!-- POUT + PEAK P / mWh -->
    <div
      class="min-w-0 rounded-lg border border-zinc-200 bg-white px-3 py-2 dark:border-zinc-800/90 dark:bg-[#111318]"
    >
      <div class="flex items-center justify-between gap-1.5">
        <span class="truncate text-[10px] font-semibold tracking-[0.1em] text-zinc-500 uppercase">
          POUT · 发热功率
        </span>
        <span class="shrink-0 whitespace-nowrap font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
          T+ {{ formattedDuration }}
        </span>
      </div>

      <div class="mt-1 flex items-baseline justify-between gap-1">
        <span
          class="truncate font-mono-num text-[26px] leading-none font-semibold tracking-tight"
          :class="tel.outputOn ? 'text-zinc-950 dark:text-zinc-50' : 'text-zinc-400 dark:text-zinc-600'"
        >
          {{ tel.powerW.toFixed(2) }}
        </span>
        <span class="shrink-0 font-mono-num text-xs font-medium text-zinc-400 dark:text-zinc-500">W</span>
      </div>

      <div
        class="mt-1.5 flex items-center justify-between gap-1.5 border-t border-zinc-100 pt-1 font-mono-num text-[10px] dark:border-zinc-800/70"
      >
        <div class="flex min-w-0 items-center gap-1 whitespace-nowrap" title="本次调试峰值功率">
          <span class="text-[9.5px] font-semibold tracking-wider text-zinc-400">PEAK</span>
          <span class="truncate font-semibold text-zinc-700 dark:text-zinc-300">
            {{ tel.peakPowerW.toFixed(2) }}W
          </span>
        </div>

        <span class="shrink-0 whitespace-nowrap font-medium text-zinc-600 dark:text-zinc-400" title="累计输出能量">
          {{ (tel.latest?.mwh_acc ?? 0).toFixed(2) }} mWh
        </span>
      </div>
    </div>

    <!-- R_EQ + MIN R / 清零 -->
    <div class="min-w-0 rounded-lg border px-3 py-2 transition" :class="rCardClass">
      <div class="flex items-center justify-between gap-1.5">
        <span class="flex min-w-0 items-center gap-1 text-[10px] font-semibold tracking-[0.1em] text-zinc-500 uppercase">
          <span class="truncate">R_EQ · 等效阻抗</span>
          <HelpTip :text="tel.shortDiagnosis.hint" class="shrink-0" />
        </span>
        <span class="shrink-0 whitespace-nowrap pl-0.5 text-[10px] font-medium" :class="rColorClass">
          {{ tel.shortDiagnosis.label.split(" ")[0] }}
        </span>
      </div>

      <div class="mt-1 flex items-baseline justify-between gap-1">
        <span
          class="truncate font-mono-num text-[26px] leading-none font-semibold tracking-tight"
          :class="rColorClass"
        >
          {{ formattedR }}
        </span>
        <span class="shrink-0 font-mono-num text-xs font-medium text-zinc-400 dark:text-zinc-500">
          {{ tel.resistanceOhm !== null && tel.outputOn ? "Ω" : "" }}
        </span>
      </div>

      <div
        class="mt-1.5 flex items-center justify-between gap-1.5 border-t border-zinc-100 pt-1 font-mono-num text-[10px] dark:border-zinc-800/70"
      >
        <div class="flex min-w-0 items-center gap-1 whitespace-nowrap" title="本次调试捕获最低阻抗">
          <span class="text-[9.5px] font-semibold tracking-wider text-zinc-400">MIN</span>
          <span
            class="truncate font-semibold"
            :class="
              tel.minResistanceOhm !== null && tel.minResistanceOhm < 1
                ? 'text-red-600 dark:text-red-400'
                : tel.minResistanceOhm !== null && tel.minResistanceOhm < 15
                  ? 'text-amber-600 dark:text-amber-400'
                  : 'text-zinc-700 dark:text-zinc-300'
            "
          >
            {{ formattedMinR }}
          </span>
        </div>

        <button
          title="清零累计电量 (mAh/mWh) 与极值 (PEAK I / PEAK P / MIN R)"
          class="inline-flex h-4 shrink-0 items-center gap-1 whitespace-nowrap rounded px-1 font-sans text-[10px] font-medium text-zinc-500 transition hover:bg-zinc-100 hover:text-zinc-900 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
          @click="tel.resetEnergy()"
        >
          <RotateCcw class="h-2.5 w-2.5 shrink-0" />
          <span>清零</span>
        </button>
      </div>
    </div>
  </section>
</template>
