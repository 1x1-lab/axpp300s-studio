<script setup lang="ts">
import { ChevronDown, Shield } from "lucide-vue-next";
import { reactive, ref, watch } from "vue";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { formatFinalString } from "../../utils/numberInput";
import { HelpTip, UiNumberInput } from "../ui";

const conn = useConnectionStore();
const ctrl = useControlStore();

const showAdvanced = ref(false);

type GuardKey = "ovp" | "ocp" | "opp" | "otp" | "delay" | "rev";

interface GuardField {
  key: GuardKey;
  label: string;
  title: string;
  min: number;
  max: number;
  decimals: number;
  apply: (val: number) => Promise<void>;
}

const draft = reactive<Record<GuardKey, string>>({
  ovp: "3.60",
  ocp: "0.60",
  opp: "150",
  otp: "80",
  delay: "0",
  rev: "0",
});

watch(
  () => ctrl.shadow,
  (s) => {
    if (s.ovp_mv !== null) draft.ovp = (s.ovp_mv / 1000).toFixed(2);
    if (s.ocp_ma !== null) draft.ocp = (s.ocp_ma / 1000).toFixed(2);
    if (s.opp_watts !== null) draft.opp = String(s.opp_watts);
    if (s.otp_c !== null) draft.otp = String(s.otp_c);
    if (s.delay_s !== null) draft.delay = String(s.delay_s);
    if (s.rev_s !== null) draft.rev = String(s.rev_s);
  },
  { deep: true, immediate: true }
);

const GUARD_FIELDS: GuardField[] = [
  { key: "ovp", label: "OVP", title: "过压保护 OVP (V)", min: 0, max: 30.5, decimals: 2, apply: (v) => ctrl.setOvpV(v) },
  { key: "ocp", label: "OCP", title: "过流保护 OCP (A)", min: 0, max: 10.5, decimals: 2, apply: (v) => ctrl.setOcpA(v) },
  { key: "opp", label: "OPP", title: "过功率保护 OPP (W)", min: 10, max: 310, decimals: 0, apply: (v) => ctrl.setOppW(v) },
  { key: "otp", label: "OTP", title: "过温保护 OTP (℃)", min: 60, max: 100, decimals: 0, apply: (v) => ctrl.setOtpC(v) },
  { key: "delay", label: "DELAY", title: "延时输出 DELAY (s)", min: 0, max: 9999, decimals: 0, apply: (v) => ctrl.setDelayS(v) },
  { key: "rev", label: "REV", title: "翻转周期 REV (s)", min: 0, max: 9999, decimals: 0, apply: (v) => ctrl.setRevS(v) },
];

function submitField(f: GuardField) {
  const formatted = formatFinalString(draft[f.key], f.min, f.max, f.decimals);
  draft[f.key] = formatted;
  void f.apply(Number(formatted));
}
</script>

<template>
  <div class="overflow-hidden rounded-md border border-zinc-200 dark:border-zinc-800">
    <button
      type="button"
      class="flex h-8 w-full items-center justify-between px-2.5 text-xs font-medium text-zinc-700 transition hover:bg-zinc-50 dark:text-zinc-300 dark:hover:bg-zinc-800/40"
      @click="showAdvanced = !showAdvanced"
    >
      <span class="flex items-center gap-1.5">
        <Shield class="h-3.5 w-3.5 text-zinc-400" />
        <span>硬件保护与定时</span>
        <span @click.stop>
          <HelpTip
            text="包含过压保护 OVP、过流保护 OCP、过功率保护 OPP、过温保护 OTP，以及硬件延时输出 DELAY 与开关状态翻转周期 REV。"
          />
        </span>
      </span>
      <ChevronDown
        class="h-3.5 w-3.5 text-zinc-400 transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)]"
        :class="{ 'rotate-180': showAdvanced }"
      />
    </button>

    <div class="collapse-wrap" :class="{ 'is-open': showAdvanced }">
      <div class="collapse-inner">
        <div
          class="grid grid-cols-2 gap-x-2 gap-y-1.5 border-t border-zinc-200 p-2 text-xs dark:border-zinc-800"
        >
          <div
            v-for="f in GUARD_FIELDS"
            :key="f.key"
            class="flex items-center justify-between gap-1"
          >
            <label class="font-mono-num text-[10.5px] text-zinc-500">{{ f.label }}</label>
            <div class="flex items-center gap-1">
              <UiNumberInput
                :model-value="draft[f.key]"
                :min="f.min"
                :max="f.max"
                :decimals="f.decimals"
                size="xs"
                width-class="w-[56px]"
                :title="f.title"
                @update:model-value="(v) => (draft[f.key] = String(v))"
                @enter="conn.status.connected && submitField(f)"
              />
              <button
                type="button"
                :disabled="!conn.status.connected"
                class="inline-flex h-6 items-center justify-center rounded border border-zinc-300 bg-white px-1.5 text-[10.5px] font-medium text-zinc-700 enabled:hover:border-zinc-900 enabled:hover:bg-zinc-900 enabled:hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#283040] dark:enabled:hover:text-white"
                @click="submitField(f)"
              >
                <span>设</span>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
