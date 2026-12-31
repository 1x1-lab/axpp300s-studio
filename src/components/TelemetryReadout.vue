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
  <section class="space-y-2">
    <!-- SpaceX 极简四联遥测数显（纯桌面四列） -->
    <div class="grid grid-cols-4 gap-2.5">
      <!-- VOUT -->
      <div
        class="rounded-lg border border-zinc-200 bg-white px-4 py-3 dark:border-zinc-800/90 dark:bg-[#111318]"
      >
        <div class="flex items-center justify-between">
          <span class="text-[10px] font-semibold tracking-[0.12em] text-zinc-500 uppercase">
            VOUT · 输出电压
          </span>
          <span class="font-mono-num text-[11px] text-zinc-400 dark:text-zinc-500">
            SET {{ ctrl.shadow.vset_mv !== null ? (ctrl.shadow.vset_mv / 1000).toFixed(2) + "V" : "--" }}
          </span>
        </div>
        <div class="mt-1.5 flex items-baseline justify-between">
          <span
            class="font-mono-num text-3xl font-semibold tracking-tight"
            :class="tel.outputOn ? 'text-zinc-950 dark:text-zinc-50' : 'text-zinc-400 dark:text-zinc-600'"
          >
            {{ tel.voltageV.toFixed(3) }}
          </span>
          <span class="font-mono-num text-xs font-medium text-zinc-400 dark:text-zinc-500">V</span>
        </div>
      </div>

      <!-- IOUT -->
      <div
        class="rounded-lg border px-4 py-3 transition"
        :class="
          tel.outputOn && tel.mode === 'CC'
            ? 'border-red-300 bg-white dark:border-red-500/50 dark:bg-[#111318]'
            : 'border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]'
        "
      >
        <div class="flex items-center justify-between">
          <span class="text-[10px] font-semibold tracking-[0.12em] text-zinc-500 uppercase">
            IOUT · 输出电流
          </span>
          <span class="font-mono-num text-[11px] text-zinc-400 dark:text-zinc-500">
            SET {{ ctrl.shadow.iset_ma !== null ? (ctrl.shadow.iset_ma / 1000).toFixed(2) + "A" : "--" }}
          </span>
        </div>
        <div class="mt-1.5 flex items-baseline justify-between">
          <span
            class="font-mono-num text-3xl font-semibold tracking-tight"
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
          <span class="font-mono-num text-xs font-medium text-zinc-400 dark:text-zinc-500">A</span>
        </div>
      </div>

      <!-- POUT -->
      <div
        class="rounded-lg border border-zinc-200 bg-white px-4 py-3 dark:border-zinc-800/90 dark:bg-[#111318]"
      >
        <div class="flex items-center justify-between">
          <span class="text-[10px] font-semibold tracking-[0.12em] text-zinc-500 uppercase">
            POUT · 发热功率
          </span>
          <span class="font-mono-num text-[11px] text-zinc-400 dark:text-zinc-500">
            T+ {{ formattedDuration }}
          </span>
        </div>
        <div class="mt-1.5 flex items-baseline justify-between">
          <span
            class="font-mono-num text-3xl font-semibold tracking-tight"
            :class="tel.outputOn ? 'text-zinc-950 dark:text-zinc-50' : 'text-zinc-400 dark:text-zinc-600'"
          >
            {{ tel.powerW.toFixed(2) }}
          </span>
          <span class="font-mono-num text-xs font-medium text-zinc-400 dark:text-zinc-500">W</span>
        </div>
      </div>

      <!-- R_eq -->
      <div class="rounded-lg border px-4 py-3 transition" :class="rCardClass">
        <div class="flex items-center justify-between">
          <span class="flex items-center gap-1 text-[10px] font-semibold tracking-[0.12em] text-zinc-500 uppercase">
            R_EQ · 等效阻抗
            <HelpTip :text="tel.shortDiagnosis.hint" />
          </span>
          <span class="truncate pl-2 text-[11px] font-medium" :class="rColorClass">
            {{ tel.shortDiagnosis.label.split(" ")[0] }}
          </span>
        </div>
        <div class="mt-1.5 flex items-baseline justify-between">
          <span
            class="font-mono-num text-3xl font-semibold tracking-tight"
            :class="rColorClass"
          >
            {{ formattedR }}
          </span>
          <span class="font-mono-num text-xs font-medium text-zinc-400 dark:text-zinc-500">
            {{ tel.resistanceOhm !== null && tel.outputOn ? "Ω" : "" }}
          </span>
        </div>
      </div>
    </div>

    <!-- 次级健康与极值遥测条（左右均衡分布） -->
    <div
      class="flex flex-wrap items-center justify-between gap-x-4 gap-y-1.5 rounded-lg border border-zinc-200 bg-white px-3.5 py-1.5 text-xs dark:border-zinc-800/90 dark:bg-[#111318]"
    >
      <!-- 左侧：电源本体健康与累计能量 -->
      <div class="flex flex-wrap items-center gap-4">
        <div class="flex items-center gap-1.5">
          <Zap class="h-3.5 w-3.5" :class="vinLow ? 'text-red-500' : 'text-zinc-400'" />
          <span class="text-[10px] font-semibold tracking-wider text-zinc-400 uppercase">VIN</span>
          <span
            class="font-mono-num font-semibold"
            :class="vinLow ? 'text-red-600 dark:text-red-400' : 'text-zinc-800 dark:text-zinc-200'"
          >
            {{ tel.inputVoltageV.toFixed(2) }} V
          </span>
        </div>

        <div class="h-3 w-px bg-zinc-200 dark:bg-zinc-800" />

        <div class="flex items-center gap-1.5">
          <Thermometer class="h-3.5 w-3.5" :class="tempHigh ? 'text-amber-500' : 'text-zinc-400'" />
          <span class="text-[10px] font-semibold tracking-wider text-zinc-400 uppercase">TEMP</span>
          <span
            class="font-mono-num font-semibold"
            :class="tempHigh ? 'text-amber-600 dark:text-amber-400' : 'text-zinc-800 dark:text-zinc-200'"
          >
            {{ tel.tempC.toFixed(1) }} ℃
          </span>
        </div>

        <div class="h-3 w-px bg-zinc-200 dark:bg-zinc-800" />

        <div class="flex items-center gap-1.5">
          <span class="text-[10px] font-semibold tracking-wider text-zinc-400 uppercase">ENERGY</span>
          <span class="font-mono-num font-semibold text-zinc-800 dark:text-zinc-200">
            {{ (tel.latest?.mah_acc ?? 0).toFixed(2) }} mAh
          </span>
          <span class="text-zinc-300 dark:text-zinc-700">·</span>
          <span class="font-mono-num font-semibold text-zinc-800 dark:text-zinc-200">
            {{ (tel.latest?.mwh_acc ?? 0).toFixed(2) }} mWh
          </span>
        </div>
      </div>

      <!-- 右侧：本次调试极值捕获（抓上电冲击与瞬时短路） -->
      <div class="flex flex-wrap items-center gap-4">
        <div class="flex items-center gap-1.5">
          <span class="text-[10px] font-semibold tracking-wider text-zinc-400 uppercase">PEAK I</span>
          <span class="font-mono-num font-semibold text-blue-600 dark:text-sky-400">
            {{ tel.peakCurrentA.toFixed(3) }} A
          </span>
        </div>

        <div class="h-3 w-px bg-zinc-200 dark:bg-zinc-800" />

        <div class="flex items-center gap-1.5">
          <span class="text-[10px] font-semibold tracking-wider text-zinc-400 uppercase">PEAK P</span>
          <span class="font-mono-num font-semibold text-zinc-800 dark:text-zinc-200">
            {{ tel.peakPowerW.toFixed(2) }} W
          </span>
        </div>

        <div class="h-3 w-px bg-zinc-200 dark:bg-zinc-800" />

        <div class="flex items-center gap-1.5">
          <span class="text-[10px] font-semibold tracking-wider text-zinc-400 uppercase">MIN R</span>
          <span
            class="font-mono-num font-semibold"
            :class="
              tel.minResistanceOhm !== null && tel.minResistanceOhm < 1
                ? 'text-red-600 dark:text-red-400'
                : tel.minResistanceOhm !== null && tel.minResistanceOhm < 15
                  ? 'text-amber-600 dark:text-amber-400'
                  : 'text-zinc-800 dark:text-zinc-200'
            "
          >
            {{
              tel.minResistanceOhm === null
                ? "---"
                : tel.minResistanceOhm >= 100
                  ? `${tel.minResistanceOhm.toFixed(1)} Ω`
                  : `${tel.minResistanceOhm.toFixed(2)} Ω`
            }}
          </span>
        </div>

        <button
          title="清零电量累计与极值统计"
          class="flex items-center gap-1 rounded border border-zinc-200 bg-zinc-50 px-1.5 py-0.5 text-[10px] font-medium text-zinc-500 transition hover:border-zinc-400 hover:text-zinc-900 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400 dark:hover:border-zinc-600 dark:hover:text-zinc-100"
          @click="tel.resetEnergy()"
        >
          <RotateCcw class="h-2.5 w-2.5" />
          <span>清零</span>
        </button>
      </div>
    </div>
  </section>
</template>
