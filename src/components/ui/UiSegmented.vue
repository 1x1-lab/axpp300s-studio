<script setup lang="ts">
import type { Component } from "vue";

export interface UiSegmentedOption<T extends string | number = string | number> {
  value: T;
  label: string;
  mono?: boolean;
  dotClass?: string;
  icon?: Component;
  activeDanger?: boolean;
}

const props = withDefaults(
  defineProps<{
    modelValue: string | number;
    options: UiSegmentedOption[];
    size?: "xs" | "sm" | "md";
    block?: boolean;
    activeDisabled?: boolean;
  }>(),
  {
    size: "sm",
    block: false,
    activeDisabled: false,
  }
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string | number): void;
}>();

const containerSizeClass = {
  xs: "rounded border p-0.5 text-[10px]",
  sm: "h-7 gap-0.5 rounded-md border px-1 text-[11px]",
  md: "gap-1 rounded-md border p-0.5 text-[11px]",
};

const btnSizeClass = {
  xs: "h-4 rounded px-1.5",
  sm: "h-5 rounded px-1.5",
  md: "h-6 rounded px-2",
};
</script>

<template>
  <div
    class="items-center border-zinc-200 bg-zinc-100 dark:border-zinc-800 dark:bg-[#0d0f14]"
    :class="[
      props.block ? 'grid' : 'inline-flex',
      containerSizeClass[props.size],
    ]"
    :style="props.block ? { gridTemplateColumns: `repeat(${props.options.length}, minmax(0, 1fr))` } : undefined"
  >
    <button
      v-for="opt in props.options"
      :key="String(opt.value)"
      type="button"
      class="inline-flex items-center justify-center gap-1 font-medium transition"
      :class="[
        btnSizeClass[props.size],
        opt.mono ? 'font-mono-num' : '',
        !props.activeDisabled && props.modelValue === opt.value
          ? opt.activeDanger
            ? 'bg-red-600 text-white'
            : 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
          : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100',
      ]"
      @click="emit('update:modelValue', opt.value)"
    >
      <span v-if="opt.dotClass" class="h-1.5 w-1.5 shrink-0 rounded-full" :class="opt.dotClass" />
      <component :is="opt.icon" v-if="opt.icon" class="h-3 w-3 shrink-0" />
      <span :class="opt.mono ? 'mono-opt' : undefined">{{ opt.label }}</span>
    </button>
  </div>
</template>
