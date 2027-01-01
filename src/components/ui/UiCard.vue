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

const cardClass = computed(() => cn("ui-card", attrs.class as ClassValue));
</script>

<template>
  <div
    v-bind="restAttrs"
    :data-tone="props.tone"
    :data-padding="props.padding"
    :class="cardClass"
  >
    <slot />
  </div>
</template>
