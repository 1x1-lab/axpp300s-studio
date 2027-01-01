<script setup lang="ts">
import type { ClassValue } from "clsx";
import { computed, useAttrs } from "vue";
import { cn } from "../../utils/cn";

defineOptions({ inheritAttrs: false });

export type UiButtonVariant =
  | "primary"
  | "secondary"
  | "subtle"
  | "ghost"
  | "danger"
  | "success"
  | "success-outline"
  | "amber-active"
  | "active-dark";

export type UiButtonSize = "xs" | "sm" | "md" | "lg" | "icon-xs" | "icon-sm" | "icon-md";

const props = withDefaults(
  defineProps<{
    variant?: UiButtonVariant;
    size?: UiButtonSize;
    type?: "button" | "submit" | "reset";
    disabled?: boolean;
    mono?: boolean;
    block?: boolean;
    pressable?: boolean;
  }>(),
  {
    variant: "secondary",
    size: "sm",
    type: "button",
    disabled: false,
    mono: false,
    block: false,
    pressable: false,
  }
);

const attrs = useAttrs();

const restAttrs = computed(() => {
  const { class: _class, ...rest } = attrs;
  return rest;
});

const VARIANT_CLASS: Record<UiButtonVariant, string> = {
  primary:
    "bg-zinc-900 font-semibold text-white enabled:hover:bg-zinc-700 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white",
  secondary:
    "border border-zinc-300 bg-white font-medium text-zinc-700 enabled:hover:border-zinc-900 enabled:hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#1c202a] dark:enabled:hover:text-zinc-100",
  subtle:
    "border border-zinc-200 bg-white font-medium text-zinc-700 enabled:hover:border-zinc-400 enabled:hover:bg-zinc-50 enabled:hover:text-zinc-950 dark:border-zinc-700/90 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-500 dark:enabled:hover:bg-[#1c202a] dark:enabled:hover:text-zinc-100",
  ghost:
    "font-medium text-zinc-500 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-900 dark:text-zinc-400 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100",
  danger:
    "bg-red-600 font-semibold text-white enabled:hover:bg-red-700 dark:bg-red-600 dark:enabled:hover:bg-red-500",
  success:
    "bg-emerald-600 font-semibold text-white enabled:hover:bg-emerald-700 dark:bg-emerald-500 dark:text-zinc-950 dark:enabled:hover:bg-emerald-400",
  "success-outline":
    "border border-emerald-600/45 bg-emerald-50 font-semibold text-emerald-700 enabled:hover:bg-emerald-600 enabled:hover:text-white dark:border-emerald-500/45 dark:bg-emerald-500/10 dark:text-emerald-400 dark:enabled:hover:bg-emerald-500 dark:enabled:hover:text-zinc-950",
  "amber-active":
    "border border-zinc-900 bg-zinc-900 font-medium text-white enabled:hover:bg-zinc-700 dark:border-amber-500/50 dark:bg-amber-500/15 dark:text-amber-300 dark:enabled:hover:border-amber-400/75 dark:enabled:hover:bg-amber-500/25",
  "active-dark":
    "border border-zinc-900 bg-zinc-900 font-medium text-white enabled:hover:bg-zinc-800 dark:border-zinc-400/80 dark:bg-[#232a38] dark:text-white dark:enabled:hover:bg-[#2b3344]",
};

const SIZE_CLASS: Record<UiButtonSize, string> = {
  xs: "h-6 gap-1 rounded px-2 text-[11px]",
  sm: "h-7 gap-1.5 rounded-md px-2.5 text-[11px]",
  md: "h-8 gap-1.5 rounded-md px-3 text-xs",
  lg: "h-9 gap-1.5 rounded-md px-3.5 text-xs",
  "icon-xs": "h-6 w-6 rounded",
  "icon-sm": "h-7 w-7 rounded-md",
  "icon-md": "h-8 w-8 rounded-md",
};

const classes = computed(() =>
  cn(
    "inline-flex shrink-0 items-center justify-center leading-none transition disabled:cursor-not-allowed disabled:opacity-35",
    VARIANT_CLASS[props.variant],
    SIZE_CLASS[props.size],
    props.mono && "font-mono-num",
    props.block && "w-full",
    props.pressable && "active:scale-95",
    attrs.class as ClassValue
  )
);
</script>

<template>
  <button v-bind="restAttrs" :type="props.type" :disabled="props.disabled" :class="classes">
    <slot />
  </button>
</template>
