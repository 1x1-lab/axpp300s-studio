<script setup lang="ts">
import type { ClassValue } from "clsx";
import { computed, useAttrs } from "vue";
import { cn } from "../../utils/cn";

defineOptions({ inheritAttrs: false });

const props = withDefaults(
  defineProps<{
    tone?: "default" | "amber" | "red" | "emerald";
    padding?: "none" | "sm" | "md";
  }>(),
  {
    tone: "default",
    padding: "md",
  }
);

const attrs = useAttrs();

const restAttrs = computed(() => {
  const { class: _class, ...rest } = attrs;
  return rest;
});

const TONE_CLASS = {
  default: "border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]",
  amber: "border-amber-400/80 bg-white dark:border-amber-500/50 dark:bg-[#111318]",
  red: "border-red-300 bg-white dark:border-red-500/50 dark:bg-[#111318]",
  emerald: "border-emerald-500 bg-white ring-1 ring-emerald-500/40 dark:border-emerald-400 dark:bg-[#111318]",
};

const PAD_CLASS = {
  none: "",
  sm: "p-2.5",
  md: "p-4",
};

const cardClass = computed(() =>
  cn(
    "rounded-lg border transition",
    TONE_CLASS[props.tone],
    PAD_CLASS[props.padding],
    attrs.class as ClassValue
  )
);
</script>

<template>
  <div v-bind="restAttrs" :class="cardClass">
    <slot />
  </div>
</template>
