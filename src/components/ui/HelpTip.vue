<script setup lang="ts">
import { AlertTriangle, CircleHelp } from "lucide-vue-next";
import { ref } from "vue";
import { useFloatingPopup } from "../../composables/useFloatingPopup";

const props = withDefaults(
  defineProps<{
    text: string;
    variant?: "info" | "warn";
  }>(),
  {
    variant: "info",
  }
);

const triggerRef = ref<HTMLSpanElement | null>(null);
const tipRef = ref<HTMLDivElement | null>(null);
const visible = ref(false);

const { floatingStyles } = useFloatingPopup(
  () => triggerRef.value,
  tipRef,
  () => visible.value,
  {
    placement: "bottom-start",
    offsetPx: 8,
    padding: 10,
  }
);
</script>

<template>
  <span
    ref="triggerRef"
    class="inline-flex cursor-help items-center align-middle"
    @mouseenter="visible = true"
    @mouseleave="visible = false"
  >
    <AlertTriangle
      v-if="props.variant === 'warn'"
      class="h-3.5 w-3.5 text-amber-600 transition hover:text-amber-500 dark:text-amber-400"
    />
    <CircleHelp
      v-else
      class="h-3.5 w-3.5 text-zinc-400 transition hover:text-zinc-900 dark:text-zinc-500 dark:hover:text-zinc-200"
    />

    <Teleport to="body">
      <Transition name="tip-fade">
        <div
          v-if="visible"
          ref="tipRef"
          :style="floatingStyles"
          class="ui-popover pointer-events-none fixed z-[60] max-w-[290px] rounded-md px-3 py-2 text-[11px] leading-relaxed shadow-lg backdrop-blur-md"
          :data-tone="props.variant === 'warn' ? 'warn' : undefined"
        >
          {{ props.text }}
        </div>
      </Transition>
    </Teleport>
  </span>
</template>

<style scoped lang="less">
.tip-fade {
  &-enter-active,
  &-leave-active {
    transition: opacity 0.14s ease, transform 0.14s ease;
  }

  &-enter-from,
  &-leave-to {
    opacity: 0;
    transform: translateY(-2px);
  }
}
</style>
