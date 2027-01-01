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
        :data-active="Math.abs(shortStore.injectCurrentA - a) < 0.01 || undefined"
        class="pill-chip inline-flex h-7 items-center justify-center rounded-md font-mono-num text-xs font-semibold active:scale-95 disabled:opacity-30"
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
        class="nudge-btn inline-flex h-7 items-center justify-center rounded font-mono-num text-[11px] font-medium"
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
        class="nudge-btn inline-flex h-7 items-center justify-center rounded font-mono-num text-[11px] font-medium"
        @click="shortStore.applyStepCurrent(shortStore.injectCurrentA + d)"
      >
        <span>+{{ d }}</span>
      </button>
    </div>
  </div>
</template>
