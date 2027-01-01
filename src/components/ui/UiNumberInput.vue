<script setup lang="ts">
import { computed } from "vue";
import { cn } from "../../utils/cn";
import {
  formatFinalNumber,
  formatFinalString,
  guardBeforeInput,
  guardInputNumber,
  guardInputString,
  rememberValidValue,
} from "../../utils/numberInput";

const props = withDefaults(
  defineProps<{
    modelValue: string | number;
    min?: number;
    max?: number;
    decimals?: number;
    unit?: string;
    /** guarded: 输入期实时拦超限并失焦补齐；free: 允许自由键入，由外部表单做校验 */
    mode?: "guarded" | "free";
    size?: "xs" | "sm";
    widthClass?: string;
    tone?: "default" | "muted";
    bold?: boolean;
    error?: boolean;
    placeholder?: string;
    title?: string;
    disabled?: boolean;
  }>(),
  {
    min: 0,
    max: 99999,
    decimals: 2,
    unit: "",
    mode: "guarded",
    size: "sm",
    widthClass: "w-[76px]",
    tone: "default",
    bold: false,
    error: false,
    placeholder: undefined,
    title: undefined,
    disabled: false,
  }
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string | number): void;
  (e: "enter"): void;
  (e: "dirty"): void;
}>();

const isNumberModel = computed(() => typeof props.modelValue === "number");
const inputMode = computed(() => (props.decimals > 0 ? "decimal" : "numeric"));

const unitPaddingClass = computed(() => {
  if (!props.unit) return "px-1.5";
  if (props.unit.length >= 2) return "pr-5 pl-1";
  return "pr-5 pl-1.5";
});

const inputClass = computed(() =>
  cn(
    "rounded border text-right font-mono-num focus:outline-none disabled:opacity-45",
    props.size === "xs" ? "h-6 text-[11px]" : "h-7 text-xs",
    unitPaddingClass.value,
    props.bold && "font-semibold",
    props.error
      ? "border-red-500 bg-white text-zinc-950 dark:bg-[#14171f] dark:text-zinc-50"
      : props.tone === "muted"
        ? "border-zinc-200 bg-zinc-50/70 text-zinc-800 focus:border-zinc-900 focus:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:focus:border-zinc-400"
        : "border-zinc-300 bg-white text-zinc-950 focus:border-zinc-900 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-50 dark:focus:border-zinc-300",
    props.widthClass
  )
);

const unitClass = computed(() =>
  cn(
    "pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400",
    props.unit.length >= 2 && "right-1 text-[9.5px]"
  )
);

function onFocus(e: Event) {
  if (props.mode === "guarded") rememberValidValue(e);
}

function onBeforeInput(e: Event) {
  if (props.mode === "guarded") {
    guardBeforeInput(e, props.max, props.decimals);
  }
}

function onInput(e: Event) {
  const el = e.target as HTMLInputElement;
  if (props.mode === "free") {
    emit("update:modelValue", el.value);
    emit("dirty");
    return;
  }
  if (isNumberModel.value) {
    const v = guardInputNumber(e, props.max, props.decimals);
    if (v !== null) {
      emit("update:modelValue", v);
      emit("dirty");
    }
  } else {
    const v = guardInputString(e, props.max, props.decimals);
    emit("update:modelValue", v);
    emit("dirty");
  }
}

function onBlur(e: Event) {
  if (props.mode !== "guarded") return;
  if (isNumberModel.value) {
    const v = formatFinalNumber(e, props.min, props.max, props.decimals);
    emit("update:modelValue", v);
  } else {
    const el = e.target as HTMLInputElement;
    const formatted = formatFinalString(el.value, props.min, props.max, props.decimals);
    el.value = formatted;
    emit("update:modelValue", formatted);
  }
}
</script>

<template>
  <div class="relative inline-flex shrink-0 items-center">
    <input
      :value="props.modelValue"
      type="text"
      :inputmode="inputMode"
      autocomplete="off"
      :placeholder="props.placeholder"
      :title="props.title"
      :disabled="props.disabled"
      :class="inputClass"
      @focus="onFocus"
      @beforeinput="onBeforeInput"
      @input="onInput"
      @blur="onBlur"
      @keydown.enter="emit('enter')"
    />
    <span v-if="props.unit" :class="unitClass">
      {{ props.unit }}
    </span>
  </div>
</template>
