<script setup lang="ts">
import { useConnectionStore } from "../../stores/connection";
import { useShortDebugStore } from "../../stores/shortDebug";

const props = defineProps<{
  maxI: number;
}>();

const conn = useConnectionStore();
const shortStore = useShortDebugStore();

const STEP_CURRENTS = [0.1, 0.2, 0.5, 1.0, 1.5, 2.0, 3.0, 5.0];
const NUDGE_DELTAS = [-0.5, -0.1, 0.1, 0.5];
</script>

<template>
  <div class="space-y-2">
    <div class="grid grid-cols-4 gap-1.5">
      <button
        v-for="a in STEP_CURRENTS"
        :key="a"
        type="button"
        :disabled="!conn.status.connected || a > props.maxI"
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
        v-for="d in NUDGE_DELTAS.slice(0, 2)"
        :key="d"
        type="button"
        :disabled="!conn.status.connected || shortStore.injectCurrentA <= 0.05 + 1e-9"
        class="inline-flex h-7 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[11px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
        @click="shortStore.applyStepCurrent(shortStore.injectCurrentA + d)"
      >
        <span>{{ d }}</span>
      </button>

      <div class="text-center font-mono-num text-xs font-semibold text-zinc-900 dark:text-zinc-100">
        {{ shortStore.injectCurrentA.toFixed(2) }}A
      </div>

      <button
        v-for="d in NUDGE_DELTAS.slice(2)"
        :key="d"
        type="button"
        :disabled="!conn.status.connected || shortStore.injectCurrentA >= props.maxI - 1e-9"
        class="inline-flex h-7 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[11px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
        @click="shortStore.applyStepCurrent(shortStore.injectCurrentA + d)"
      >
        <span>+{{ d }}</span>
      </button>
    </div>
  </div>
</template>
