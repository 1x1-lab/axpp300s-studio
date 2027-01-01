<script setup lang="ts">
import { CheckCircle2 } from "lucide-vue-next";
import { MOCK_LOAD_SCENARIOS } from "../../constants/mockScenarios";
import { useShortDebugStore } from "../../stores/shortDebug";
import { useTelemetryStore } from "../../stores/telemetry";

const tel = useTelemetryStore();
const shortStore = useShortDebugStore();
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="flex flex-1 flex-col justify-center gap-3">
      <div class="flex items-center justify-between">
        <span class="text-xs font-medium text-zinc-600 dark:text-zinc-400">
          实时切换仿真板卡负载阻抗，任意页签下均可演练短路限流与解除检测：
        </span>
        <span class="font-mono-num text-xs text-zinc-500">
          当前 R_EQ: {{ tel.resistanceOhm !== null ? `${tel.resistanceOhm.toFixed(2)} Ω` : "OPEN" }}
        </span>
      </div>

      <div class="grid grid-cols-5 gap-2">
        <button
          v-for="sc in MOCK_LOAD_SCENARIOS"
          :key="sc.id"
          type="button"
          class="h-10 rounded-md border border-zinc-300 bg-white text-xs font-medium text-zinc-800 transition dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-200"
          :class="sc.drawerHoverClass"
          @click="shortStore.setMockProfile(sc.profile)"
        >
          <span>{{ sc.drawerLabel }}</span>
        </button>

        <button
          type="button"
          class="inline-flex h-10 items-center justify-center gap-1.5 rounded-md bg-emerald-600 text-xs font-semibold text-white hover:bg-emerald-700"
          @click="shortStore.triggerMockShortCleared()"
        >
          <CheckCircle2 class="h-4 w-4" />
          <span>模拟吹掉短路电容</span>
        </button>
      </div>
    </div>
  </div>
</template>
