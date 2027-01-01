<script setup lang="ts">
import {
  ChevronDown,
  Lock,
  Send,
  Shield,
} from "lucide-vue-next";
import { computed, ref, watch } from "vue";
import { useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import { useShortDebugStore } from "../stores/shortDebug";
import {
  formatFinalString,
  guardBeforeInput,
  guardInputString,
  rememberValidValue,
} from "../utils/numberInput";
import HelpTip from "./HelpTip.vue";

const conn = useConnectionStore();
const ctrl = useControlStore();
const shortStore = useShortDebugStore();

const draftV = ref("3.30");
const draftI = ref("0.30");
const dirtyV = ref(false);
const dirtyI = ref(false);

const showAdvanced = ref(false);
const draftOvp = ref("3.60");
const draftOcp = ref("0.60");
const draftOpp = ref("150");
const draftOtp = ref("80");
const draftDelay = ref("0");
const draftRev = ref("0");

watch(
  () => ctrl.shadow,
  (s) => {
    if (!dirtyV.value && s.vset_mv !== null) draftV.value = (s.vset_mv / 1000).toFixed(2);
    if (!dirtyI.value && s.iset_ma !== null) draftI.value = (s.iset_ma / 1000).toFixed(2);
    if (s.ovp_mv !== null) draftOvp.value = (s.ovp_mv / 1000).toFixed(2);
    if (s.ocp_ma !== null) draftOcp.value = (s.ocp_ma / 1000).toFixed(2);
    if (s.opp_watts !== null) draftOpp.value = String(s.opp_watts);
    if (s.otp_c !== null) draftOtp.value = String(s.otp_c);
    if (s.delay_s !== null) draftDelay.value = String(s.delay_s);
    if (s.rev_s !== null) draftRev.value = String(s.rev_s);
  },
  { deep: true, immediate: true }
);

const maxVAllowed = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_voltage_mv / 1000 : 30.0
);
const maxIAllowed = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_current_ma / 1000 : 10.1
);

watch([maxVAllowed, maxIAllowed], ([mv, mi]) => {
  if (Number(draftV.value) > mv) draftV.value = mv.toFixed(2);
  if (Number(draftI.value) > mi) draftI.value = mi.toFixed(2);
});

type DraftField = "v" | "i" | "ovp" | "ocp" | "opp" | "otp" | "delay" | "rev";

function getDraftRef(field: DraftField) {
  switch (field) {
    case "v":
      return draftV;
    case "i":
      return draftI;
    case "ovp":
      return draftOvp;
    case "ocp":
      return draftOcp;
    case "opp":
      return draftOpp;
    case "otp":
      return draftOtp;
    case "delay":
      return draftDelay;
    case "rev":
      return draftRev;
  }
}

function onInputGuarded(e: Event, field: DraftField, max: number, decimals: number) {
  const next = guardInputString(e, max, decimals);
  getDraftRef(field).value = next;
  if (field === "v") dirtyV.value = true;
  if (field === "i") dirtyI.value = true;
}

function onBlurFormatted(field: DraftField, min: number, max: number, decimals: number) {
  const r = getDraftRef(field);
  r.value = formatFinalString(r.value, min, max, decimals);
}

async function submitV() {
  const num = Number(draftV.value);
  if (Number.isNaN(num) || num < 0 || num > 30) {
    ctrl.notify("电压范围须在 0.00 ~ 30.00 V", "error");
    return;
  }
  if (num > maxVAllowed.value) {
    ctrl.notify(
      `安全电压天花板已锁定 ≤ ${maxVAllowed.value.toFixed(2)}V，拒绝下发 ${num.toFixed(2)}V！`,
      "error"
    );
    return;
  }
  try {
    await ctrl.setVoltageV(num);
    draftV.value = num.toFixed(2);
    dirtyV.value = false;
  } catch {
    // 错误已提示
  }
}

async function submitI() {
  const num = Number(draftI.value);
  if (Number.isNaN(num) || num < 0 || num > 10.1) {
    ctrl.notify("电流范围须在 0.00 ~ 10.10 A", "error");
    return;
  }
  if (num > maxIAllowed.value) {
    ctrl.notify(
      `安全电流天花板已锁定 ≤ ${maxIAllowed.value.toFixed(2)}A，拒绝下发 ${num.toFixed(2)}A！`,
      "error"
    );
    return;
  }
  try {
    await ctrl.setCurrentA(num);
    draftI.value = num.toFixed(2);
    dirtyI.value = false;
  } catch {
    // 错误已提示
  }
}

const currentDraftV = computed(() => {
  const n = Number(draftV.value);
  return Number.isFinite(n) ? n : 0;
});
const currentDraftI = computed(() => {
  const n = Number(draftI.value);
  return Number.isFinite(n) ? n : 0;
});

async function nudgeV(delta: number) {
  const base = currentDraftV.value;
  const max = maxVAllowed.value;
  const rawNext = Number((base + delta).toFixed(2));
  const next = Number(Math.min(max, Math.max(0, rawNext)).toFixed(2));

  if (Math.abs(next - base) < 1e-9) {
    if (delta > 0) {
      ctrl.notify(
        shortStore.safety.ceiling_lock_enabled
          ? `已达安全电压上限 ${max.toFixed(2)} V，无法继续增加`
          : `已达最大电压量程 ${max.toFixed(2)} V`,
        "warn"
      );
    } else if (delta < 0) {
      ctrl.notify("已达最小设定电压 0.00 V", "warn");
    }
    return;
  }

  const hitMax = delta > 0 && rawNext > max + 1e-9;
  draftV.value = next.toFixed(2);
  dirtyV.value = false;
  if (conn.status.connected) {
    try {
      await ctrl.setVoltageV(next, hitMax);
      if (hitMax) {
        ctrl.notify(
          shortStore.safety.ceiling_lock_enabled
            ? `已触及安全电压上限：已限幅下发 ${next.toFixed(2)} V`
            : `已触及最大量程：已限幅下发 ${next.toFixed(2)} V`,
          "warn"
        );
      }
    } catch {
      // 错误已提示
    }
  } else if (hitMax) {
    ctrl.notify(`已限幅至上限 ${next.toFixed(2)} V`, "warn");
  }
}

async function nudgeI(delta: number) {
  const base = currentDraftI.value;
  const max = maxIAllowed.value;
  const rawNext = Number((base + delta).toFixed(2));
  const next = Number(Math.min(max, Math.max(0, rawNext)).toFixed(2));

  if (Math.abs(next - base) < 1e-9) {
    if (delta > 0) {
      ctrl.notify(
        shortStore.safety.ceiling_lock_enabled
          ? `已达安全电流上限 ${max.toFixed(2)} A，无法继续增加`
          : `已达最大电流量程 ${max.toFixed(2)} A`,
        "warn"
      );
    } else if (delta < 0) {
      ctrl.notify("已达最小设定电流 0.00 A", "warn");
    }
    return;
  }

  const hitMax = delta > 0 && rawNext > max + 1e-9;
  draftI.value = next.toFixed(2);
  dirtyI.value = false;
  if (conn.status.connected) {
    try {
      await ctrl.setCurrentA(next, hitMax);
      if (hitMax) {
        ctrl.notify(
          shortStore.safety.ceiling_lock_enabled
            ? `已触及安全电流上限：已限幅下发 ${next.toFixed(2)} A`
            : `已触及最大量程：已限幅下发 ${next.toFixed(2)} A`,
          "warn"
        );
      }
    } catch {
      // 错误已提示
    }
  } else if (hitMax) {
    ctrl.notify(`已限幅至上限 ${next.toFixed(2)} A`, "warn");
  }
}
</script>

<template>
  <div
    class="flex flex-col gap-2 rounded-lg border border-zinc-200 bg-white p-2.5 dark:border-zinc-800/90 dark:bg-[#111318]"
  >
    <!-- 标题栏 -->
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-1.5">
        <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          精准参数设定
        </h3>
        <HelpTip
          text="电压范围 0~30.00V，电流范围 0~10.10A。输入后按 Enter 或点「下发」生效防误触。VSET/ISET/OVP/OCP/DELAY/REV 需电源处于「数字或曲线界面」，OPP/OTP/输出开关全界面有效。"
        />
      </div>
      <span class="font-mono-num text-[10px] tracking-wider text-zinc-400 uppercase">
        DIGITAL / CURVE
      </span>
    </div>

    <!-- 电压设定 -->
    <div
      class="rounded-md border px-2.5 py-2 transition"
      :class="
        dirtyV
          ? 'border-zinc-900 bg-zinc-50 dark:border-zinc-300 dark:bg-zinc-900/80'
          : 'border-zinc-200 bg-zinc-50/60 dark:border-zinc-800 dark:bg-[#0d0f14]'
      "
    >
      <div class="flex items-center justify-between gap-2">
        <div class="flex min-w-0 items-center gap-1.5">
          <span class="whitespace-nowrap text-xs font-semibold text-zinc-900 dark:text-zinc-100">
            电压
          </span>
          <span class="font-mono-num text-[10px] font-medium text-zinc-400 dark:text-zinc-500">
            VSET
          </span>
          <span
            v-if="dirtyV"
            class="rounded bg-amber-500/15 px-1 py-0.5 font-mono-num text-[9px] font-semibold text-amber-600 dark:text-amber-400"
          >
            ENTER
          </span>
          <span
            v-else-if="shortStore.safety.ceiling_lock_enabled"
            class="inline-flex items-center gap-0.5 font-mono-num text-[10px] font-medium text-amber-700 dark:text-amber-400"
            :title="`安全上限已锁 ≤ ${maxVAllowed.toFixed(2)}V`"
          >
            <Lock class="h-2.5 w-2.5" />{{ maxVAllowed.toFixed(1) }}V
          </span>
        </div>

        <div class="flex shrink-0 items-center gap-1.5">
          <div class="relative flex items-center">
            <input
              :value="draftV"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              :title="`设定电压范围 0.00 ~ ${maxVAllowed.toFixed(2)} V`"
              class="h-7 w-[76px] rounded-md border border-zinc-300 bg-white pr-5 pl-1.5 text-right font-mono-num text-[13px] font-semibold text-zinc-950 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-50 dark:focus:border-zinc-300"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, maxVAllowed, 2)"
              @input="onInputGuarded($event, 'v', maxVAllowed, 2)"
              @blur="onBlurFormatted('v', 0, maxVAllowed, 2)"
              @keydown.enter="submitV"
            />
            <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] font-medium text-zinc-400">
              V
            </span>
          </div>
          <button
            :disabled="!conn.status.connected"
            class="inline-flex h-7 shrink-0 items-center justify-center gap-1 rounded-md bg-zinc-900 px-2 text-[11px] leading-none font-medium text-white transition enabled:hover:bg-zinc-700 active:scale-95 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
            @click="submitV"
          >
            <Send class="h-3 w-3 shrink-0" />
            <span>下发</span>
          </button>
        </div>
      </div>

      <div class="mt-1.5 grid grid-cols-6 gap-1">
        <button
          v-for="d in [-1, -0.1, -0.01, 0.01, 0.1, 1]"
          :key="d"
          :disabled="
            ctrl.busy ||
            (d < 0 && currentDraftV <= 1e-9) ||
            (d > 0 && currentDraftV >= maxVAllowed - 1e-9)
          "
          class="inline-flex h-6 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[10.5px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
          @click="nudgeV(d)"
        >
          <span>{{ d > 0 ? `+${d}` : d }}</span>
        </button>
      </div>
    </div>

    <!-- 电流设定 -->
    <div
      class="rounded-md border px-2.5 py-2 transition"
      :class="
        dirtyI
          ? 'border-zinc-900 bg-zinc-50 dark:border-zinc-300 dark:bg-zinc-900/80'
          : 'border-zinc-200 bg-zinc-50/60 dark:border-zinc-800 dark:bg-[#0d0f14]'
      "
    >
      <div class="flex items-center justify-between gap-2">
        <div class="flex min-w-0 items-center gap-1.5">
          <span class="whitespace-nowrap text-xs font-semibold text-zinc-900 dark:text-zinc-100">
            电流
          </span>
          <span class="font-mono-num text-[10px] font-medium text-zinc-400 dark:text-zinc-500">
            ISET
          </span>
          <span
            v-if="dirtyI"
            class="rounded bg-amber-500/15 px-1 py-0.5 font-mono-num text-[9px] font-semibold text-amber-600 dark:text-amber-400"
          >
            ENTER
          </span>
          <span
            v-else-if="shortStore.safety.ceiling_lock_enabled"
            class="inline-flex items-center gap-0.5 font-mono-num text-[10px] font-medium text-amber-700 dark:text-amber-400"
            :title="`安全上限已锁 ≤ ${maxIAllowed.toFixed(2)}A`"
          >
            <Lock class="h-2.5 w-2.5" />{{ maxIAllowed.toFixed(1) }}A
          </span>
        </div>

        <div class="flex shrink-0 items-center gap-1.5">
          <div class="relative flex items-center">
            <input
              :value="draftI"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              :title="`设定电流范围 0.00 ~ ${maxIAllowed.toFixed(2)} A`"
              class="h-7 w-[76px] rounded-md border border-zinc-300 bg-white pr-5 pl-1.5 text-right font-mono-num text-[13px] font-semibold text-zinc-950 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-50 dark:focus:border-zinc-300"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, maxIAllowed, 2)"
              @input="onInputGuarded($event, 'i', maxIAllowed, 2)"
              @blur="onBlurFormatted('i', 0, maxIAllowed, 2)"
              @keydown.enter="submitI"
            />
            <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] font-medium text-zinc-400">
              A
            </span>
          </div>
          <button
            :disabled="!conn.status.connected"
            class="inline-flex h-7 shrink-0 items-center justify-center gap-1 rounded-md bg-zinc-900 px-2 text-[11px] leading-none font-medium text-white transition enabled:hover:bg-zinc-700 active:scale-95 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
            @click="submitI"
          >
            <Send class="h-3 w-3 shrink-0" />
            <span>下发</span>
          </button>
        </div>
      </div>

      <div class="mt-1.5 grid grid-cols-6 gap-1">
        <button
          v-for="d in [-0.5, -0.1, -0.05, 0.05, 0.1, 0.5]"
          :key="d"
          :disabled="
            ctrl.busy ||
            (d < 0 && currentDraftI <= 1e-9) ||
            (d > 0 && currentDraftI >= maxIAllowed - 1e-9)
          "
          class="inline-flex h-6 items-center justify-center rounded border border-zinc-200 bg-white font-mono-num text-[10.5px] font-medium text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-100 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-zinc-800 dark:enabled:hover:text-zinc-100"
          @click="nudgeI(d)"
        >
          <span>{{ d > 0 ? `+${d}` : d }}</span>
        </button>
      </div>
    </div>

    <!-- 硬件保护与定时（平滑手风琴折叠区） -->
    <div class="overflow-hidden rounded-md border border-zinc-200 dark:border-zinc-800">
      <button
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
        <div class="flex items-center justify-between gap-1">
          <label class="font-mono-num text-[10.5px] text-zinc-500">OVP</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftOvp"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              title="过压保护 OVP (V)"
              class="h-6 w-[56px] rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-[11px] text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 30.5, 2)"
              @input="onInputGuarded($event, 'ovp', 30.5, 2)"
              @blur="onBlurFormatted('ovp', 0, 30.5, 2)"
            />
            <button
              :disabled="!conn.status.connected"
              class="inline-flex h-6 items-center justify-center rounded border border-zinc-300 bg-white px-1.5 text-[10.5px] font-medium text-zinc-700 enabled:hover:border-zinc-900 enabled:hover:bg-zinc-900 enabled:hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#283040] dark:enabled:hover:text-white"
              @click="ctrl.setOvpV(Number(formatFinalString(draftOvp, 0, 30.5, 2)))"
            >
              <span>设</span>
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="font-mono-num text-[10.5px] text-zinc-500">OCP</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftOcp"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              title="过流保护 OCP (A)"
              class="h-6 w-[56px] rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-[11px] text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 10.5, 2)"
              @input="onInputGuarded($event, 'ocp', 10.5, 2)"
              @blur="onBlurFormatted('ocp', 0, 10.5, 2)"
            />
            <button
              :disabled="!conn.status.connected"
              class="inline-flex h-6 items-center justify-center rounded border border-zinc-300 bg-white px-1.5 text-[10.5px] font-medium text-zinc-700 enabled:hover:border-zinc-900 enabled:hover:bg-zinc-900 enabled:hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#283040] dark:enabled:hover:text-white"
              @click="ctrl.setOcpA(Number(formatFinalString(draftOcp, 0, 10.5, 2)))"
            >
              <span>设</span>
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="font-mono-num text-[10.5px] text-zinc-500">OPP</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftOpp"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              title="过功率保护 OPP (W)"
              class="h-6 w-[56px] rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-[11px] text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 310, 0)"
              @input="onInputGuarded($event, 'opp', 310, 0)"
              @blur="onBlurFormatted('opp', 10, 310, 0)"
            />
            <button
              :disabled="!conn.status.connected"
              class="inline-flex h-6 items-center justify-center rounded border border-zinc-300 bg-white px-1.5 text-[10.5px] font-medium text-zinc-700 enabled:hover:border-zinc-900 enabled:hover:bg-zinc-900 enabled:hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#283040] dark:enabled:hover:text-white"
              @click="ctrl.setOppW(Number(formatFinalString(draftOpp, 10, 310, 0)))"
            >
              <span>设</span>
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="font-mono-num text-[10.5px] text-zinc-500">OTP</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftOtp"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              title="过温保护 OTP (℃)"
              class="h-6 w-[56px] rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-[11px] text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 100, 0)"
              @input="onInputGuarded($event, 'otp', 100, 0)"
              @blur="onBlurFormatted('otp', 60, 100, 0)"
            />
            <button
              :disabled="!conn.status.connected"
              class="inline-flex h-6 items-center justify-center rounded border border-zinc-300 bg-white px-1.5 text-[10.5px] font-medium text-zinc-700 enabled:hover:border-zinc-900 enabled:hover:bg-zinc-900 enabled:hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#283040] dark:enabled:hover:text-white"
              @click="ctrl.setOtpC(Number(formatFinalString(draftOtp, 60, 100, 0)))"
            >
              <span>设</span>
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="font-mono-num text-[10.5px] text-zinc-500">DELAY</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftDelay"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              title="延时输出 DELAY (s)"
              class="h-6 w-[56px] rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-[11px] text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 9999, 0)"
              @input="onInputGuarded($event, 'delay', 9999, 0)"
              @blur="onBlurFormatted('delay', 0, 9999, 0)"
            />
            <button
              :disabled="!conn.status.connected"
              class="inline-flex h-6 items-center justify-center rounded border border-zinc-300 bg-white px-1.5 text-[10.5px] font-medium text-zinc-700 enabled:hover:border-zinc-900 enabled:hover:bg-zinc-900 enabled:hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#283040] dark:enabled:hover:text-white"
              @click="ctrl.setDelayS(Number(formatFinalString(draftDelay, 0, 9999, 0)))"
            >
              <span>设</span>
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1">
          <label class="font-mono-num text-[10.5px] text-zinc-500">REV</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftRev"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              title="翻转周期 REV (s)"
              class="h-6 w-[56px] rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-[11px] text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100 dark:focus:border-zinc-400"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 9999, 0)"
              @input="onInputGuarded($event, 'rev', 9999, 0)"
              @blur="onBlurFormatted('rev', 0, 9999, 0)"
            />
            <button
              :disabled="!conn.status.connected"
              class="inline-flex h-6 items-center justify-center rounded border border-zinc-300 bg-white px-1.5 text-[10.5px] font-medium text-zinc-700 enabled:hover:border-zinc-900 enabled:hover:bg-zinc-900 enabled:hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#283040] dark:enabled:hover:text-white"
              @click="ctrl.setRevS(Number(formatFinalString(draftRev, 0, 9999, 0)))"
            >
              <span>设</span>
            </button>
          </div>
        </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
