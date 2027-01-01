<script setup lang="ts">
import { Power, ShieldAlert, Volume2, VolumeX, X } from "lucide-vue-next";
import { computed } from "vue";
import { tauriApi } from "../services/tauriApi";
import { useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import { useTelemetryStore } from "../stores/telemetry";

const conn = useConnectionStore();
const tel = useTelemetryStore();
const ctrl = useControlStore();

const formattedR = computed(() => {
  if (!tel.outputOn) return "---";
  if (tel.resistanceOhm === null) return "OPEN";
  return tel.resistanceOhm >= 100
    ? `${tel.resistanceOhm.toFixed(1)}Ω`
    : `${tel.resistanceOhm.toFixed(2)}Ω`;
});

const rColor = computed(() => {
  const lvl = tel.shortDiagnosis.level;
  if (lvl === "dead_short") return "text-red-600 dark:text-red-400";
  if (lvl === "partial_short") return "text-amber-600 dark:text-amber-400";
  if (lvl === "normal" || lvl === "open") return "text-emerald-600 dark:text-emerald-400";
  return "text-zinc-400 dark:text-zinc-600";
});

function handleDrag(e: MouseEvent) {
  if ((e.target as HTMLElement).closest("button")) return;
  void tauriApi.startWindowDrag();
}
</script>

<template>
  <div
    class="flex h-screen w-screen flex-col justify-between overflow-hidden rounded-lg border bg-[#f8f9fb] p-2.5 text-zinc-900 dark:bg-[#090a0d] dark:text-zinc-100"
    :class="
      tel.shortClearedFlash
        ? 'border-emerald-500 dark:border-emerald-400'
        : tel.outputOn && tel.mode === 'CC'
          ? 'border-red-500'
          : 'border-zinc-200 dark:border-zinc-800'
    "
  >
    <!-- 可拖拽顶部条 -->
    <div
      class="flex cursor-move items-center justify-between border-b border-zinc-200/90 pb-1.5 dark:border-zinc-800/90"
      @mousedown="handleDrag"
    >
      <div class="flex items-center gap-2">
        <div class="h-3 w-0.5 rounded-full bg-zinc-900 dark:bg-zinc-100" />
        <span class="font-mono-num text-[10px] font-bold tracking-[0.14em] text-zinc-900 dark:text-zinc-200">
          AX·PP300S HUD
        </span>
        <span
          class="rounded px-1.5 py-0.5 font-mono-num text-[9px] font-semibold tracking-wider"
          :class="
            !conn.status.connected
              ? 'bg-zinc-200/80 text-zinc-500 dark:bg-zinc-900 dark:text-zinc-500'
              : !tel.outputOn
                ? 'bg-zinc-200 text-zinc-700 dark:bg-zinc-800 dark:text-zinc-300'
                : tel.mode === 'CC'
                  ? 'bg-red-50 text-red-600 ring-1 ring-inset ring-red-200 dark:bg-red-500/20 dark:text-red-400 dark:ring-0'
                  : 'bg-emerald-50 text-emerald-700 ring-1 ring-inset ring-emerald-200 dark:bg-emerald-500/15 dark:text-emerald-400 dark:ring-0'
          "
        >
          {{ !conn.status.connected ? "OFFLINE" : !tel.outputOn ? "STANDBY" : tel.mode }}
        </span>
      </div>

      <div class="flex items-center gap-1">
        <button
          :title="tel.muted ? '取消静音' : '静音提示音'"
          class="inline-flex h-5.5 w-5.5 items-center justify-center rounded text-zinc-500 transition hover:bg-zinc-200/75 hover:text-zinc-900 dark:text-zinc-500 dark:hover:bg-zinc-800 dark:hover:text-zinc-200"
          @click="tel.toggleMute()"
        >
          <VolumeX v-if="tel.muted" class="h-3.5 w-3.5" />
          <Volume2 v-else class="h-3.5 w-3.5" />
        </button>
        <button
          title="隐藏悬浮窗"
          class="inline-flex h-5.5 w-5.5 items-center justify-center rounded text-zinc-500 transition hover:bg-red-50 hover:text-red-600 dark:text-zinc-500 dark:hover:bg-zinc-800 dark:hover:text-red-400"
          @click="tauriApi.hideMiniHud()"
        >
          <X class="h-3.5 w-3.5" />
        </button>
      </div>
    </div>

    <!-- 三联等宽遥测读数 -->
    <div class="grid grid-cols-3 gap-2 py-1">
      <div
        class="rounded-md border border-zinc-200/90 bg-white px-2 py-1.5 text-center shadow-[0_1px_1px_rgba(0,0,0,0.02)] dark:border-zinc-800/80 dark:bg-[#111318] dark:shadow-none"
      >
        <div class="text-[9px] font-semibold tracking-[0.12em] text-zinc-400 dark:text-zinc-500">VOUT</div>
        <div class="font-mono-num text-xl font-semibold text-zinc-950 dark:text-zinc-50">
          {{ tel.voltageV.toFixed(2) }}<span class="ml-0.5 text-[11px] text-zinc-400 dark:text-zinc-500">V</span>
        </div>
      </div>

      <div
        class="rounded-md border border-zinc-200/90 bg-white px-2 py-1.5 text-center shadow-[0_1px_1px_rgba(0,0,0,0.02)] dark:border-zinc-800/80 dark:bg-[#111318] dark:shadow-none"
      >
        <div class="text-[9px] font-semibold tracking-[0.12em] text-zinc-400 dark:text-zinc-500">IOUT</div>
        <div
          class="font-mono-num text-xl font-semibold"
          :class="tel.outputOn && tel.mode === 'CC' ? 'text-red-600 dark:text-red-400' : 'text-blue-600 dark:text-sky-400'"
        >
          {{ tel.currentA.toFixed(2) }}<span class="ml-0.5 text-[11px] text-zinc-400 dark:text-zinc-500">A</span>
        </div>
      </div>

      <div
        class="rounded-md border border-zinc-200/90 bg-white px-2 py-1.5 text-center shadow-[0_1px_1px_rgba(0,0,0,0.02)] dark:border-zinc-800/80 dark:bg-[#111318] dark:shadow-none"
      >
        <div class="text-[9px] font-semibold tracking-[0.12em] text-zinc-400 dark:text-zinc-500">R_EQ</div>
        <div class="font-mono-num text-xl font-semibold" :class="rColor">
          {{ formattedR }}
        </div>
      </div>
    </div>

    <!-- 快捷开关与急停 -->
    <div class="flex items-center justify-between gap-2 pt-0.5">
      <button
        :disabled="!conn.status.connected"
        class="inline-flex h-7 flex-1 items-center justify-center gap-1.5 rounded-md text-xs font-semibold transition active:scale-[0.98] disabled:opacity-35"
        :class="
          tel.outputOn
            ? 'bg-emerald-600 text-white enabled:hover:bg-emerald-700 dark:bg-emerald-500 dark:text-zinc-950 dark:enabled:hover:bg-emerald-400'
            : 'border border-emerald-600/45 bg-emerald-50 text-emerald-700 enabled:hover:bg-emerald-600 enabled:hover:text-white dark:border-emerald-500/45 dark:bg-emerald-500/10 dark:text-emerald-400 dark:enabled:hover:bg-emerald-500 dark:enabled:hover:text-zinc-950'
        "
        @click="ctrl.setOutput(!tel.outputOn)"
      >
        <Power class="h-3.5 w-3.5 shrink-0" />
        <span>{{ tel.outputOn ? "输出 ON" : "打开 ON" }}</span>
      </button>

      <button
        :disabled="!conn.status.connected"
        class="inline-flex h-7 flex-1 items-center justify-center gap-1.5 rounded-md bg-red-600 text-xs font-semibold text-white transition active:scale-[0.98] enabled:hover:bg-red-700 disabled:opacity-35 dark:bg-red-600 dark:enabled:hover:bg-red-500"
        @click="ctrl.emergencyStop()"
      >
        <ShieldAlert class="h-3.5 w-3.5 shrink-0" />
        <span>急停 OFF</span>
      </button>
    </div>
  </div>
</template>
