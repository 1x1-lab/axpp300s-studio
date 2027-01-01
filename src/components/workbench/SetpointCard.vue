<script setup lang="ts">
import { Lock, Send } from "lucide-vue-next";
import { computed } from "vue";
import { UiButton, UiNumberInput } from "../ui";

const props = defineProps<{
  label: string;
  code: string;
  unit: string;
  modelValue: string;
  dirty: boolean;
  maxAllowed: number;
  ceilingLocked: boolean;
  connected: boolean;
  busy: boolean;
  nudges: number[];
}>();

const emit = defineEmits<{
  (e: "update:modelValue", val: string): void;
  (e: "dirty"): void;
  (e: "submit"): void;
  (e: "nudge", delta: number): void;
}>();

const numericVal = computed(() => {
  const n = Number(props.modelValue);
  return Number.isFinite(n) ? n : 0;
});
</script>

<template>
  <div
    class="rounded-md border px-2.5 py-2 transition"
    :class="
      props.dirty
        ? 'border-zinc-900 bg-zinc-50 dark:border-zinc-300 dark:bg-zinc-900/80'
        : 'border-zinc-200 bg-zinc-50/60 dark:border-zinc-800 dark:bg-[#0d0f14]'
    "
  >
    <div class="flex items-center justify-between gap-2">
      <div class="flex min-w-0 items-center gap-1.5">
        <span class="whitespace-nowrap text-xs font-semibold text-zinc-900 dark:text-zinc-100">
          {{ props.label }}
        </span>
        <span class="font-mono-num text-[10px] font-medium text-zinc-400 dark:text-zinc-500">
          {{ props.code }}
        </span>
        <span
          v-if="props.dirty"
          class="rounded bg-amber-500/15 px-1 py-0.5 font-mono-num text-[9px] font-semibold text-amber-600 dark:text-amber-400"
        >
          ENTER
        </span>
        <span
          v-else-if="props.ceilingLocked"
          class="inline-flex items-center gap-0.5 font-mono-num text-[10px] font-medium text-amber-700 dark:text-amber-400"
          :title="`安全上限已锁 ≤ ${props.maxAllowed.toFixed(2)}${props.unit}`"
        >
          <Lock class="h-2.5 w-2.5" />{{ props.maxAllowed.toFixed(1) }}{{ props.unit }}
        </span>
      </div>

      <div class="flex shrink-0 items-center gap-1.5">
        <UiNumberInput
          :model-value="props.modelValue"
          :min="0"
          :max="props.maxAllowed"
          :decimals="2"
          :unit="props.unit"
          bold
          width-class="w-[76px] text-[13px]"
          :title="`设定${props.label}范围 0.00 ~ ${props.maxAllowed.toFixed(2)} ${props.unit}`"
          @update:model-value="(v) => emit('update:modelValue', String(v))"
          @dirty="emit('dirty')"
          @enter="emit('submit')"
        />
        <UiButton
          variant="primary"
          size="sm"
          pressable
          :disabled="!props.connected"
          class="px-2 font-medium"
          @click="emit('submit')"
        >
          <Send class="h-3 w-3 shrink-0" />
          <span>下发</span>
        </UiButton>
      </div>
    </div>

    <div class="mt-1.5 grid grid-cols-6 gap-1">
      <button
        v-for="d in props.nudges"
        :key="d"
        type="button"
        :disabled="
          props.busy ||
          (d < 0 && numericVal <= 1e-9) ||
          (d > 0 && numericVal >= props.maxAllowed - 1e-9)
        "
        class="inline-flex h-6 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[10.5px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
        @click="emit('nudge', d)"
      >
        <span>{{ d > 0 ? `+${d}` : d }}</span>
      </button>
    </div>
  </div>
</template>
