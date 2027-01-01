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
  unit: string;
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

const dirty = reactive<Record<GuardKey, boolean>>({
  ovp: false,
  ocp: false,
  opp: false,
  otp: false,
  delay: false,
  rev: false,
});

watch(
  () => ctrl.shadow,
  (s) => {
    if (!dirty.ovp && s.ovp_mv !== null) draft.ovp = (s.ovp_mv / 1000).toFixed(2);
    if (!dirty.ocp && s.ocp_ma !== null) draft.ocp = (s.ocp_ma / 1000).toFixed(2);
    if (!dirty.opp && s.opp_watts !== null) draft.opp = String(s.opp_watts);
    if (!dirty.otp && s.otp_c !== null) draft.otp = String(s.otp_c);
    if (!dirty.delay && s.delay_s !== null) draft.delay = String(s.delay_s);
    if (!dirty.rev && s.rev_s !== null) draft.rev = String(s.rev_s);
  },
  { deep: true, immediate: true }
);

const GUARD_FIELDS: GuardField[] = [
  { key: "ovp", label: "OVP", unit: "V", title: "过压保护 OVP (V)", min: 0, max: 30.5, decimals: 2, apply: (v) => ctrl.setOvpV(v) },
  { key: "ocp", label: "OCP", unit: "A", title: "过流保护 OCP (A)", min: 0, max: 10.5, decimals: 2, apply: (v) => ctrl.setOcpA(v) },
  { key: "opp", label: "OPP", unit: "W", title: "过功率保护 OPP (W)", min: 10, max: 310, decimals: 0, apply: (v) => ctrl.setOppW(v) },
  { key: "otp", label: "OTP", unit: "℃", title: "过温保护 OTP (℃)", min: 60, max: 100, decimals: 0, apply: (v) => ctrl.setOtpC(v) },
  { key: "delay", label: "DELAY", unit: "s", title: "延时输出 DELAY (s)", min: 0, max: 9999, decimals: 0, apply: (v) => ctrl.setDelayS(v) },
  { key: "rev", label: "REV", unit: "s", title: "翻转周期 REV (s)", min: 0, max: 9999, decimals: 0, apply: (v) => ctrl.setRevS(v) },
];

async function submitField(f: GuardField) {
  const formatted = formatFinalString(draft[f.key], f.min, f.max, f.decimals);
  draft[f.key] = formatted;
  try {
    await f.apply(Number(formatted));
    dirty[f.key] = false;
  } catch {
    // 错误已提示
  }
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
            class="flex min-w-0 items-center justify-between gap-1"
          >
            <label class="shrink-0 font-mono-num text-[10px] font-medium text-zinc-500 dark:text-zinc-400">
              {{ f.label }}
            </label>
            <div class="inline-flex h-6 shrink-0 items-stretch">
              <UiNumberInput
                :model-value="draft[f.key]"
                :min="f.min"
                :max="f.max"
                :decimals="f.decimals"
                :unit="f.unit"
                size="xs"
                bold
                :width-class="
                  dirty[f.key]
                    ? 'w-[66px] rounded-none rounded-l border-r-0 border-blue-600 pl-1 focus:border-blue-600 dark:border-sky-400 dark:focus:border-sky-400'
                    : 'w-[66px] rounded-none rounded-l border-r-0 pl-1'
                "
                :title="f.title"
                @update:model-value="(v) => (draft[f.key] = String(v))"
                @dirty="dirty[f.key] = true"
                @enter="conn.status.connected && submitField(f)"
              />
              <button
                type="button"
                :disabled="!conn.status.connected"
                :title="`设定 ${f.title} (Enter)`"
                class="inline-flex h-6 shrink-0 items-center justify-center rounded-r border px-2 text-[10.5px] font-semibold whitespace-nowrap transition-colors disabled:cursor-not-allowed disabled:opacity-35"
                :class="
                  dirty[f.key]
                    ? 'border-blue-600 bg-blue-600 text-white enabled:hover:border-blue-700 enabled:hover:bg-blue-700 dark:border-sky-400 dark:bg-sky-400 dark:text-zinc-950 dark:enabled:hover:border-sky-300 dark:enabled:hover:bg-sky-300'
                    : 'border-zinc-900 bg-zinc-900 text-white enabled:hover:border-zinc-700 enabled:hover:bg-zinc-700 dark:border-zinc-200 dark:bg-zinc-200 dark:text-zinc-950 dark:enabled:hover:border-white dark:enabled:hover:bg-white'
                "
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
