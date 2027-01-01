<script setup lang="ts">
import { Check, ChevronDown } from "lucide-vue-next";
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue";

export interface UiSelectOption {
  value: string | number;
  label: string;
  sublabel?: string;
  badge?: string;
}

const props = withDefaults(
  defineProps<{
    modelValue: string | number;
    options: UiSelectOption[];
    placeholder?: string;
    emptyText?: string;
    disabled?: boolean;
    mono?: boolean;
    triggerClass?: string;
    menuMinWidth?: number;
    title?: string;
  }>(),
  {
    placeholder: "请选择",
    emptyText: "暂无可选项",
    disabled: false,
    mono: false,
    triggerClass: "h-8 w-full",
    menuMinWidth: 0,
    title: undefined,
  }
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string | number): void;
  (e: "change", value: string | number): void;
}>();

const triggerRef = ref<HTMLButtonElement | null>(null);
const menuRef = ref<HTMLDivElement | null>(null);
const open = ref(false);
const menuStyle = ref<Record<string, string>>({});

const selectedOption = computed(
  () => props.options.find((o) => o.value === props.modelValue) ?? null
);

async function updatePosition() {
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  const minW = Math.max(rect.width, props.menuMinWidth || 0);
  const pad = 8;

  let left = rect.left;
  if (left + minW > window.innerWidth - pad) {
    left = Math.max(pad, window.innerWidth - minW - pad);
  }

  await nextTick();
  const menuHeight = menuRef.value?.offsetHeight ?? Math.min(240, props.options.length * 32 + 12);
  const spaceBelow = window.innerHeight - rect.bottom - pad;
  const flipUp = spaceBelow < menuHeight && rect.top > spaceBelow;

  menuStyle.value = {
    left: `${Math.round(left)}px`,
    top: flipUp
      ? `${Math.max(pad, Math.round(rect.top - menuHeight - 4))}px`
      : `${Math.round(rect.bottom + 4)}px`,
    minWidth: `${Math.round(minW)}px`,
    maxWidth: `${Math.min(360, window.innerWidth - pad * 2)}px`,
  };
}

async function toggleOpen() {
  if (props.disabled) return;
  open.value = !open.value;
  if (open.value) {
    await updatePosition();
  }
}

function selectOption(opt: UiSelectOption) {
  emit("update:modelValue", opt.value);
  emit("change", opt.value);
  open.value = false;
}

function handleKeydown(e: KeyboardEvent) {
  if (props.disabled) return;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    if (!open.value) {
      void toggleOpen();
      return;
    }
    if (props.options.length === 0) return;
    const idx = props.options.findIndex((o) => o.value === props.modelValue);
    const delta = e.key === "ArrowDown" ? 1 : -1;
    const nextIdx = idx < 0 ? 0 : (idx + delta + props.options.length) % props.options.length;
    selectOption(props.options[nextIdx]);
  } else if (e.key === "Enter" || e.key === " ") {
    e.preventDefault();
    void toggleOpen();
  }
}

function handleOutsidePointer(e: PointerEvent) {
  if (!open.value) return;
  const target = e.target as Node | null;
  if (!target) return;
  if (triggerRef.value?.contains(target) || menuRef.value?.contains(target)) {
    return;
  }
  open.value = false;
}

function handleViewportChange(e: Event) {
  if (!open.value) return;
  if (e.type === "scroll" && menuRef.value && e.target instanceof Node && menuRef.value.contains(e.target)) {
    return;
  }
  open.value = false;
}

onMounted(() => {
  window.addEventListener("pointerdown", handleOutsidePointer, true);
  window.addEventListener("resize", handleViewportChange);
  window.addEventListener("scroll", handleViewportChange, true);
});

onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", handleOutsidePointer, true);
  window.removeEventListener("resize", handleViewportChange);
  window.removeEventListener("scroll", handleViewportChange, true);
});
</script>

<template>
  <button
    ref="triggerRef"
    type="button"
    role="combobox"
    :aria-expanded="open"
    :disabled="props.disabled"
    :title="props.title ?? (selectedOption ? `${selectedOption.label}${selectedOption.sublabel ? ' · ' + selectedOption.sublabel : ''}` : props.placeholder)"
    class="inline-flex items-center justify-between gap-1.5 rounded-md border px-2 text-xs transition focus:outline-none disabled:cursor-not-allowed disabled:opacity-45"
    :class="[
      props.triggerClass,
      open
        ? 'border-zinc-900 bg-white text-zinc-950 dark:border-zinc-400 dark:bg-[#14171f] dark:text-zinc-100'
        : 'border-zinc-300 bg-white text-zinc-800 enabled:hover:border-zinc-400 enabled:hover:bg-zinc-50 dark:border-zinc-700/80 dark:bg-[#13161d] dark:text-zinc-200 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-[#1c202a]',
    ]"
    @click="toggleOpen"
    @keydown="handleKeydown"
  >
    <span class="no-nudge flex min-w-0 flex-1 items-center gap-1.5 overflow-hidden text-left">
      <template v-if="selectedOption">
        <span
          class="shrink-0 truncate font-medium"
          :class="props.mono ? 'font-mono-num mono-opt' : 'cjk-opt'"
        >
          {{ selectedOption.label }}
        </span>
        <span
          v-if="selectedOption.badge"
          class="mono-opt shrink-0 rounded bg-emerald-50 px-1 py-0.5 font-mono-num text-[9px] leading-none font-semibold text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-400"
        >
          {{ selectedOption.badge }}
        </span>
        <span
          v-if="selectedOption.sublabel"
          class="min-w-0 truncate text-[11px] text-zinc-400 dark:text-zinc-500"
        >
          {{ selectedOption.sublabel }}
        </span>
      </template>
      <span v-else class="cjk-opt truncate text-zinc-400 dark:text-zinc-500">
        {{ props.placeholder }}
      </span>
    </span>
    <ChevronDown
      class="h-3.5 w-3.5 shrink-0 text-zinc-400 transition-transform duration-150"
      :class="{ 'rotate-180 text-zinc-700 dark:text-zinc-200': open }"
    />
  </button>

  <Teleport to="body">
    <Transition name="ui-select-pop">
      <div
        v-if="open"
        ref="menuRef"
        role="listbox"
        :style="menuStyle"
        class="fixed z-[70] max-h-60 overflow-y-auto rounded-lg border border-zinc-200 bg-white p-1 shadow-xl dark:border-zinc-700/90 dark:bg-[#14171f]"
      >
        <div
          v-if="props.options.length === 0"
          class="px-2.5 py-2 text-center text-[11px] text-zinc-400 dark:text-zinc-500"
        >
          {{ props.emptyText }}
        </div>

        <button
          v-for="opt in props.options"
          :key="String(opt.value)"
          type="button"
          role="option"
          :aria-selected="opt.value === props.modelValue"
          class="flex w-full items-center justify-between gap-2 rounded-md px-2 py-1.5 text-left text-xs transition"
          :class="
            opt.value === props.modelValue
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
              : 'text-zinc-700 hover:bg-zinc-100 dark:text-zinc-200 dark:hover:bg-zinc-800/80'
          "
          @click="selectOption(opt)"
        >
          <div class="flex min-w-0 items-center gap-1.5">
            <span
              class="truncate font-medium"
              :class="props.mono ? 'font-mono-num mono-opt' : 'cjk-opt'"
            >
              {{ opt.label }}
            </span>
            <span
              v-if="opt.badge"
              class="shrink-0 rounded px-1 py-0.5 font-mono-num text-[9.5px] font-semibold"
              :class="
                opt.value === props.modelValue
                  ? 'bg-white/20 text-white dark:bg-emerald-500/20 dark:text-emerald-300'
                  : 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-400'
              "
            >
              {{ opt.badge }}
            </span>
            <span
              v-if="opt.sublabel"
              class="truncate text-[11px]"
              :class="
                opt.value === props.modelValue
                  ? 'text-zinc-300 dark:text-zinc-400'
                  : 'text-zinc-400 dark:text-zinc-500'
              "
            >
              {{ opt.sublabel }}
            </span>
          </div>
          <Check
            v-if="opt.value === props.modelValue"
            class="h-3.5 w-3.5 shrink-0"
          />
        </button>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.ui-select-pop-enter-active {
  transition:
    opacity 0.15s cubic-bezier(0.22, 1, 0.36, 1),
    transform 0.16s cubic-bezier(0.22, 1, 0.36, 1);
  transform-origin: top center;
}
.ui-select-pop-leave-active {
  transition: opacity 0.1s ease-in, transform 0.1s ease-in;
  transform-origin: top center;
}
.ui-select-pop-enter-from,
.ui-select-pop-leave-to {
  opacity: 0;
  transform: translateY(-4px) scale(0.985);
}
</style>
