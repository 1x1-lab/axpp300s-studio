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

const unitLenAttr = computed(() => {
  if (!props.unit) return undefined;
  return props.unit.length >= 2 ? "long" : "short";
});

const inputClass = computed(() => cn("ui-number-input", props.widthClass));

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
      :data-size="props.size"
      :data-tone="props.tone"
      :data-bold="props.bold || undefined"
      :data-error="props.error || undefined"
      :data-unit-len="unitLenAttr"
      :class="inputClass"
      @focus="onFocus"
      @beforeinput="onBeforeInput"
      @input="onInput"
      @blur="onBlur"
      @keydown.enter="emit('enter')"
    />
    <span
      v-if="props.unit"
      class="ui-number-unit"
      :data-long="props.unit.length >= 2 || undefined"
    >
      {{ props.unit }}
    </span>
  </div>
</template>
