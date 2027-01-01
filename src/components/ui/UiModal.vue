<script setup lang="ts">
import { X } from "lucide-vue-next";

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    subtitle?: string;
    maxWidthClass?: string;
    closable?: boolean;
  }>(),
  {
    subtitle: undefined,
    maxWidthClass: "max-w-[480px]",
    closable: true,
  }
);

const emit = defineEmits<{
  (e: "close"): void;
}>();

function handleClose() {
  if (!props.closable) return;
  emit("close");
}
</script>

<template>
  <Teleport to="body">
    <Transition name="modal-pop">
      <div
        v-if="props.open"
        class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
        @click.self="handleClose"
      >
        <div
          class="modal-panel flex max-h-[86vh] w-full flex-col overflow-hidden rounded-xl border border-zinc-200/90 bg-white bg-clip-padding shadow-2xl dark:border-zinc-700/90 dark:bg-[#111318]"
          :class="props.maxWidthClass"
        >
          <!-- 标题栏 -->
          <div
            class="flex shrink-0 items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800"
          >
            <div class="flex items-center gap-2">
              <slot name="icon" />
              <div>
                <h3 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
                  {{ props.title }}
                </h3>
                <p v-if="props.subtitle" class="font-mono-num text-[11px] text-zinc-500">
                  {{ props.subtitle }}
                </p>
              </div>
            </div>
            <button
              type="button"
              :disabled="!props.closable"
              class="rounded-md p-1 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-900 disabled:opacity-40 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
              @click="handleClose"
            >
              <X class="h-4 w-4" />
            </button>
          </div>

          <!-- 内容区 -->
          <div class="min-h-0 flex-1 overflow-y-auto p-4 text-xs">
            <slot />
          </div>

          <!-- 底部操作栏 -->
          <div
            v-if="$slots.footer"
            class="flex shrink-0 items-center justify-end gap-2 border-t border-zinc-200 bg-zinc-50/70 px-4 py-3 dark:border-zinc-800 dark:bg-[#0d0f14]"
          >
            <slot name="footer" />
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
