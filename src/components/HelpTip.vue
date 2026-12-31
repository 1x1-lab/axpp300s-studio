<script setup lang="ts">
import { AlertTriangle, CircleHelp } from "lucide-vue-next";
import { nextTick, ref } from "vue";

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
const posStyle = ref({ top: "0px", left: "0px" });

async function show() {
  visible.value = true;
  await nextTick();
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  const tipWidth = tipRef.value?.offsetWidth ?? 260;
  const tipHeight = tipRef.value?.offsetHeight ?? 60;
  const pad = 10;

  let left = rect.left - 8;
  if (left + tipWidth > window.innerWidth - pad) {
    left = window.innerWidth - tipWidth - pad;
  }
  if (left < pad) left = pad;

  let top = rect.bottom + 8;
  if (top + tipHeight > window.innerHeight - pad) {
    top = Math.max(pad, rect.top - tipHeight - 8);
  }

  posStyle.value = {
    top: `${Math.round(top)}px`,
    left: `${Math.round(left)}px`,
  };
}

function hide() {
  visible.value = false;
}
</script>

<template>
  <span
    ref="triggerRef"
    class="inline-flex cursor-help items-center align-middle"
    @mouseenter="show"
    @mouseleave="hide"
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
          :style="posStyle"
          class="pointer-events-none fixed z-[60] max-w-[290px] rounded-md border px-3 py-2 text-[11px] leading-relaxed shadow-lg backdrop-blur-md"
          :class="
            props.variant === 'warn'
              ? 'border-amber-300 bg-white/95 text-amber-900 dark:border-amber-500/50 dark:bg-[#14171f]/95 dark:text-amber-200'
              : 'border-zinc-200 bg-white/95 text-zinc-700 dark:border-zinc-700 dark:bg-[#14171f]/95 dark:text-zinc-200'
          "
        >
          {{ props.text }}
        </div>
      </Transition>
    </Teleport>
  </span>
</template>

<style scoped>
.tip-fade-enter-active,
.tip-fade-leave-active {
  transition: opacity 0.14s ease, transform 0.14s ease;
}
.tip-fade-enter-from,
.tip-fade-leave-to {
  opacity: 0;
  transform: translateY(-2px);
}
</style>
