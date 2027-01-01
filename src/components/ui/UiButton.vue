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

const classes = computed(() => cn("ui-btn", attrs.class as ClassValue));
</script>

<template>
  <button
    v-bind="restAttrs"
    :type="props.type"
    :disabled="props.disabled"
    :data-variant="props.variant"
    :data-size="props.size"
    :data-mono="props.mono || undefined"
    :data-block="props.block || undefined"
    :data-pressable="props.pressable || undefined"
    :class="classes"
  >
    <slot />
  </button>
</template>
