<script setup lang="ts">
import { TrendingUp } from "lucide-vue-next";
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
        <label class="text-[11px] text-zinc-500">起始电流</label>
        <UiNumberInput
          :model-value="shortStore.rampStartA"
          :min="0.05"
          :max="props.maxI"
          :decimals="2"
          unit="A"
          width-class="w-[68px]"
          @update:model-value="(v) => (shortStore.rampStartA = Number(v))"
        />
      </div>

      <div class="flex items-center justify-between gap-1">
        <label class="text-[11px] text-zinc-500">最高电流</label>
        <UiNumberInput
          :model-value="shortStore.rampEndA"
          :min="0.05"
          :max="props.maxI"
          :decimals="2"
          unit="A"
          width-class="w-[68px]"
          @update:model-value="(v) => (shortStore.rampEndA = Number(v))"
        />
      </div>

      <div class="flex items-center justify-between gap-1">
        <label class="text-[11px] text-zinc-500">单步增量</label>
        <UiNumberInput
          :model-value="shortStore.rampStepA"
          :min="0.01"
          :max="props.maxI"
          :decimals="2"
          unit="A"
          width-class="w-[68px]"
          @update:model-value="(v) => (shortStore.rampStepA = Number(v))"
        />
      </div>

      <div class="flex items-center justify-between gap-1">
        <label class="text-[11px] text-zinc-500">步进间隔</label>
        <UiNumberInput
          :model-value="shortStore.rampIntervalMs"
          :min="300"
          :max="30000"
          :decimals="0"
          unit="ms"
          width-class="w-[68px]"
          @update:model-value="(v) => (shortStore.rampIntervalMs = Number(v))"
        />
      </div>

      <div class="col-span-2 flex items-center justify-between gap-1.5">
        <label class="text-[11px] text-zinc-500">目标停靠功率（达此自动保持）</label>
        <UiNumberInput
          :model-value="shortStore.rampStopPowerW ?? 0"
          :min="0"
          :max="310"
          :decimals="2"
          unit="W"
          placeholder="1.5"
          width-class="w-[68px]"
          @update:model-value="(v) => (shortStore.rampStopPowerW = Number(v))"
        />
      </div>
    </div>

    <div class="flex items-center justify-between gap-2">
      <span class="truncate font-mono-num text-[11px] text-zinc-400">
        {{ shortStore.injection.running ? shortStore.injection.detail : "STANDBY" }}
      </span>
      <div class="flex shrink-0 gap-1.5">
        <UiButton
          v-if="!shortStore.injection.running"
          variant="primary"
          size="md"
          :disabled="!conn.status.connected"
          @click="shortStore.startRamp()"
        >
          <TrendingUp class="h-3.5 w-3.5" />
          <span>启动缓升</span>
        </UiButton>
        <template v-else>
          <UiButton variant="secondary" size="md" @click="shortStore.stopInjection(false)">
            <span>保持</span>
          </UiButton>
          <UiButton variant="danger" size="md" @click="shortStore.stopInjection(true)">
            <span>停止断电</span>
          </UiButton>
        </template>
      </div>
    </div>
  </div>
</template>
