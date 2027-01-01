<script setup lang="ts">
import type { Component } from "vue";
import type { ChartChannelKey } from "../chart/chartTypes";

export interface UiSegmentedOption<T extends string | number = string | number> {
  value: T;
  label: string;
  mono?: boolean;
  dotChannel?: ChartChannelKey;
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
</script>

<template>
  <div
    class="ui-segmented"
    :class="props.block ? 'grid' : 'inline-flex'"
    :data-size="props.size"
    :style="props.block ? { gridTemplateColumns: `repeat(${props.options.length}, minmax(0, 1fr))` } : undefined"
  >
    <button
      v-for="opt in props.options"
      :key="String(opt.value)"
      type="button"
      class="ui-segmented-btn"
      :class="opt.mono ? 'font-mono-num' : undefined"
      :data-size="props.size"
      :data-active="(!props.activeDisabled && props.modelValue === opt.value) || undefined"
      :data-danger="opt.activeDanger || undefined"
      @click="emit('update:modelValue', opt.value)"
    >
      <span
        v-if="opt.dotChannel"
        class="channel-dot h-1.5 w-1.5 shrink-0 rounded-full"
        :data-channel="opt.dotChannel"
      />
      <component :is="opt.icon" v-if="opt.icon" class="h-3 w-3 shrink-0" />
      <span :class="opt.mono ? 'mono-opt' : undefined">{{ opt.label }}</span>
    </button>
  </div>
</template>
