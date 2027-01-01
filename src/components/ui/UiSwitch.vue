<script setup lang="ts">
const props = withDefaults(
  defineProps<{
    modelValue: boolean;
    disabled?: boolean;
    accent?: "emerald" | "amber";
  }>(),
  {
    disabled: false,
    accent: "emerald",
  }
);

const emit = defineEmits<{
  (e: "update:modelValue", value: boolean): void;
  (e: "toggle", value: boolean): void;
}>();

function handleClick() {
  if (props.disabled) return;
  const next = !props.modelValue;
  emit("update:modelValue", next);
  emit("toggle", next);
}
</script>

<template>
  <button
    type="button"
    role="switch"
    :aria-checked="props.modelValue"
    :disabled="props.disabled"
    class="relative inline-flex h-4 w-7 shrink-0 items-center rounded-full transition-colors disabled:cursor-not-allowed disabled:opacity-40"
    :class="
      props.modelValue
        ? props.accent === 'amber'
          ? 'bg-amber-500'
          : 'bg-emerald-500'
        : 'bg-zinc-300 dark:bg-zinc-700'
    "
    @click="handleClick"
  >
    <span
      class="h-3 w-3 !translate-y-0 rounded-full bg-white shadow-sm transition-transform"
      :class="props.modelValue ? 'translate-x-3.5' : 'translate-x-0.5'"
    />
  </button>
</template>
