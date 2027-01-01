<script setup lang="ts">
import { Play, Square } from "lucide-vue-next";
import { useConnectionStore } from "../../stores/connection";
import { useShortDebugStore } from "../../stores/shortDebug";
import { UiButton, UiNumberInput } from "../ui";

const props = defineProps<{
  maxI: number;
}>();

const conn = useConnectionStore();
const shortStore = useShortDebugStore();
</script>

<template>
  <div class="space-y-2">
    <div
      class="grid grid-cols-2 gap-x-2 gap-y-1.5 rounded-md border border-zinc-200 bg-zinc-50/60 p-2 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
    >
      <div class="flex items-center justify-between gap-1">
        <label class="text-[11px] text-zinc-500">脉冲电流</label>
        <UiNumberInput
          :model-value="shortStore.injectCurrentA"
          :min="0.05"
          :max="props.maxI"
          :decimals="2"
          unit="A"
          width-class="w-[68px]"
          @update:model-value="(v) => (shortStore.injectCurrentA = Number(v))"
        />
      </div>

      <div class="flex items-center justify-between gap-1">
        <label class="text-[11px] text-zinc-500">循环轮数</label>
        <UiNumberInput
          :model-value="shortStore.pulseMaxCycles"
          :min="0"
          :max="500"
          :decimals="0"
          unit="轮"
          width-class="w-[68px]"
          title="0 表示持续脉冲直到手动停止"
          @update:model-value="(v) => (shortStore.pulseMaxCycles = Number(v))"
        />
      </div>

      <div class="flex items-center justify-between gap-1">
        <label class="text-[11px] text-zinc-500">导通时长</label>
        <UiNumberInput
          :model-value="shortStore.pulseOnMs"
          :min="200"
          :max="15000"
          :decimals="0"
          unit="ms"
          width-class="w-[68px]"
          @update:model-value="(v) => (shortStore.pulseOnMs = Number(v))"
        />
      </div>

      <div class="flex items-center justify-between gap-1">
        <label class="text-[11px] text-zinc-500">休止冷却</label>
        <UiNumberInput
          :model-value="shortStore.pulseOffMs"
          :min="200"
          :max="30000"
          :decimals="0"
          unit="ms"
          width-class="w-[68px]"
          @update:model-value="(v) => (shortStore.pulseOffMs = Number(v))"
        />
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

      <UiButton
        v-if="!shortStore.injection.running"
        variant="primary"
        size="md"
        :disabled="!conn.status.connected"
        @click="shortStore.startPulse()"
      >
        <Play class="h-3.5 w-3.5" />
        <span>启动脉冲</span>
      </UiButton>
      <UiButton v-else variant="danger" size="md" @click="shortStore.stopInjection(true)">
        <Square class="h-3.5 w-3.5" />
        <span>停止断电</span>
      </UiButton>
    </div>
  </div>
</template>
