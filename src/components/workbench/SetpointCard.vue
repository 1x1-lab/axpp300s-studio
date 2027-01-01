<script setup lang="ts">
import { Lock } from "lucide-vue-next";
import { computed } from "vue";
import { UiNumberInput } from "../ui";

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
        ? 'border-line-strong bg-surface-muted'
        : 'border-line-subtle bg-surface-subtle'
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

      <div class="inline-flex h-7 shrink-0 items-stretch">
        <UiNumberInput
          :model-value="props.modelValue"
          :min="0"
          :max="props.maxAllowed"
          :decimals="2"
          :unit="props.unit"
          bold
          :width-class="
            props.dirty
              ? 'action-input-field is-dirty w-[74px] rounded-l-md text-[13px]'
              : 'action-input-field w-[74px] rounded-l-md text-[13px]'
          "
          :title="`设定${props.label}范围 0.00 ~ ${props.maxAllowed.toFixed(2)} ${props.unit}`"
          @update:model-value="(v) => emit('update:modelValue', String(v))"
          @dirty="emit('dirty')"
          @enter="emit('submit')"
        />
        <button
          type="button"
          :disabled="!props.connected"
          :data-dirty="props.dirty || undefined"
          :title="`应用${props.label}设定值 (Enter)`"
          class="action-input-btn inline-flex h-7 shrink-0 items-center justify-center rounded-r-md px-2.5 text-[11px] font-semibold whitespace-nowrap disabled:cursor-not-allowed disabled:opacity-35"
          @click="emit('submit')"
        >
          <span>应用</span>
        </button>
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
        class="nudge-btn inline-flex h-6 items-center justify-center rounded font-mono-num text-[10.5px] font-medium"
        @click="emit('nudge', d)"
      >
        <span>{{ d > 0 ? `+${d}` : d }}</span>
      </button>
    </div>
  </div>
</template>
