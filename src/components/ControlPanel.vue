<script setup lang="ts">
import {
  ChevronDown,
  ChevronUp,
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

async function nudgeV(delta: number) {
  const base = Number(draftV.value) || 0;
  const next = Math.min(maxVAllowed.value, Math.max(0, Number((base + delta).toFixed(2))));
  draftV.value = next.toFixed(2);
  dirtyV.value = false;
  if (conn.status.connected) {
    await submitV();
  }
}

async function nudgeI(delta: number) {
  const base = Number(draftI.value) || 0;
  const next = Math.min(maxIAllowed.value, Math.max(0, Number((base + delta).toFixed(2))));
  draftI.value = next.toFixed(2);
  dirtyI.value = false;
  if (conn.status.connected) {
    await submitI();
  }
}
</script>

<template>
  <div
    class="flex flex-col gap-3 rounded-lg border border-zinc-200 bg-white p-3.5 dark:border-zinc-800/90 dark:bg-[#111318]"
  >
    <!-- 标题栏 -->
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-1.5">
        <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          精准参数设定
        </h3>
        <HelpTip
          text="输入后按 Enter 或点「下发」生效防误触。VSET/ISET/OVP/OCP/DELAY/REV 需电源处于「数字或曲线界面」，OPP/OTP/输出开关全界面有效。协议不支持回读设定值，框内显示上次已确认下发的记录。"
        />
      </div>
      <span class="font-mono-num text-[10px] tracking-wider text-zinc-400 uppercase">
        DIGITAL / CURVE
      </span>
    </div>

    <!-- 电压设定 -->
    <div
      class="rounded-md border p-2.5 transition"
      :class="
        dirtyV
          ? 'border-zinc-900 bg-zinc-50 dark:border-zinc-300 dark:bg-zinc-900/80'
          : 'border-zinc-200 bg-zinc-50/60 dark:border-zinc-800 dark:bg-[#0d0f14]'
      "
    >
      <div class="flex items-center justify-between gap-2">
        <div class="min-w-0 leading-tight">
          <div class="text-xs font-semibold text-zinc-900 dark:text-zinc-100">设定电压 VSET</div>
          <div v-if="dirtyV" class="mt-0.5 text-[10px] font-medium text-amber-600 dark:text-amber-400">
            按 Enter 下发
          </div>
          <div
            v-else-if="shortStore.safety.ceiling_lock_enabled"
            class="mt-0.5 flex items-center gap-1 text-[10px] font-medium text-amber-700 dark:text-amber-400"
          >
            <Lock class="h-2.5 w-2.5" /> 上限 {{ maxVAllowed.toFixed(2) }}V
          </div>
          <div v-else class="mt-0.5 font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
            0 ~ 30.00 V
          </div>
        </div>

        <div class="flex shrink-0 items-center gap-1.5">
          <div class="relative flex items-center">
            <input
              :value="draftV"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-8 w-24 rounded-md border border-zinc-300 bg-white pr-6 pl-2 text-right font-mono-num text-sm font-semibold text-zinc-950 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-50 dark:focus:border-zinc-300"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, maxVAllowed, 2)"
              @input="onInputGuarded($event, 'v', maxVAllowed, 2)"
              @blur="onBlurFormatted('v', 0, maxVAllowed, 2)"
              @keydown.enter="submitV"
            />
            <span class="pointer-events-none absolute right-2 font-mono-num text-[11px] font-medium text-zinc-400">
              V
            </span>
          </div>
          <button
            :disabled="!conn.status.connected"
            class="inline-flex h-8 shrink-0 items-center justify-center gap-1 rounded-md bg-zinc-900 px-2.5 text-xs leading-none font-medium text-white transition hover:bg-zinc-700 active:scale-95 disabled:opacity-35 dark:bg-zinc-100 dark:text-zinc-950 dark:hover:bg-white"
            @click="submitV"
          >
            <Send class="h-3 w-3 shrink-0" />
            <span>下发</span>
          </button>
        </div>
      </div>

      <div class="mt-2 grid grid-cols-6 gap-1">
        <button
          v-for="d in [-1, -0.1, -0.01, 0.01, 0.1, 1]"
          :key="d"
          class="rounded border border-zinc-200 bg-white py-1 font-mono-num text-[11px] font-medium text-zinc-600 transition hover:border-zinc-400 hover:bg-zinc-100 hover:text-zinc-950 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:hover:border-zinc-600 dark:hover:text-zinc-100"
          @click="nudgeV(d)"
        >
          {{ d > 0 ? `+${d}` : d }}
        </button>
      </div>
    </div>

    <!-- 电流设定 -->
    <div
      class="rounded-md border p-2.5 transition"
      :class="
        dirtyI
          ? 'border-zinc-900 bg-zinc-50 dark:border-zinc-300 dark:bg-zinc-900/80'
          : 'border-zinc-200 bg-zinc-50/60 dark:border-zinc-800 dark:bg-[#0d0f14]'
      "
    >
      <div class="flex items-center justify-between gap-2">
        <div class="min-w-0 leading-tight">
          <div class="text-xs font-semibold text-zinc-900 dark:text-zinc-100">设定电流 ISET</div>
          <div v-if="dirtyI" class="mt-0.5 text-[10px] font-medium text-amber-600 dark:text-amber-400">
            按 Enter 下发
          </div>
          <div
            v-else-if="shortStore.safety.ceiling_lock_enabled"
            class="mt-0.5 flex items-center gap-1 text-[10px] font-medium text-amber-700 dark:text-amber-400"
          >
            <Lock class="h-2.5 w-2.5" /> 上限 {{ maxIAllowed.toFixed(2) }}A
          </div>
          <div v-else class="mt-0.5 font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
            0 ~ 10.10 A
          </div>
        </div>

        <div class="flex shrink-0 items-center gap-1.5">
          <div class="relative flex items-center">
            <input
              :value="draftI"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-8 w-24 rounded-md border border-zinc-300 bg-white pr-6 pl-2 text-right font-mono-num text-sm font-semibold text-zinc-950 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-50 dark:focus:border-zinc-300"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, maxIAllowed, 2)"
              @input="onInputGuarded($event, 'i', maxIAllowed, 2)"
              @blur="onBlurFormatted('i', 0, maxIAllowed, 2)"
              @keydown.enter="submitI"
            />
            <span class="pointer-events-none absolute right-2 font-mono-num text-[11px] font-medium text-zinc-400">
              A
            </span>
          </div>
          <button
            :disabled="!conn.status.connected"
            class="inline-flex h-8 shrink-0 items-center justify-center gap-1 rounded-md bg-zinc-900 px-2.5 text-xs leading-none font-medium text-white transition hover:bg-zinc-700 active:scale-95 disabled:opacity-35 dark:bg-zinc-100 dark:text-zinc-950 dark:hover:bg-white"
            @click="submitI"
          >
            <Send class="h-3 w-3 shrink-0" />
            <span>下发</span>
          </button>
        </div>
      </div>

      <div class="mt-2 grid grid-cols-6 gap-1">
        <button
          v-for="d in [-0.5, -0.1, -0.05, 0.05, 0.1, 0.5]"
          :key="d"
          class="rounded border border-zinc-200 bg-white py-1 font-mono-num text-[11px] font-medium text-zinc-600 transition hover:border-zinc-400 hover:bg-zinc-100 hover:text-zinc-950 dark:border-zinc-800 dark:bg-[#14171f] dark:text-zinc-400 dark:hover:border-zinc-600 dark:hover:text-zinc-100"
          @click="nudgeI(d)"
        >
          {{ d > 0 ? `+${d}` : d }}
        </button>
      </div>
    </div>

    <!-- 硬件保护与定时（折叠区） -->
    <div class="rounded-md border border-zinc-200 dark:border-zinc-800">
      <button
        class="flex w-full items-center justify-between px-3 py-2 text-xs font-medium text-zinc-700 hover:bg-zinc-50 dark:text-zinc-300 dark:hover:bg-zinc-800/40"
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
        <ChevronUp v-if="showAdvanced" class="h-3.5 w-3.5 text-zinc-400" />
        <ChevronDown v-else class="h-3.5 w-3.5 text-zinc-400" />
      </button>

      <div
        v-if="showAdvanced"
        class="grid grid-cols-2 gap-x-3 gap-y-2 border-t border-zinc-200 p-2.5 text-xs dark:border-zinc-800"
      >
        <div class="flex items-center justify-between gap-1.5">
          <label class="font-mono-num text-[11px] text-zinc-500">OVP(V)</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftOvp"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-7 w-20 rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 30.5, 2)"
              @input="onInputGuarded($event, 'ovp', 30.5, 2)"
              @blur="onBlurFormatted('ovp', 0, 30.5, 2)"
            />
            <button
              :disabled="!conn.status.connected"
              class="h-7 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 hover:border-zinc-900 hover:bg-zinc-900 hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-200 dark:hover:bg-zinc-100 dark:hover:text-zinc-950"
              @click="ctrl.setOvpV(Number(formatFinalString(draftOvp, 0, 30.5, 2)))"
            >
              设
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1.5">
          <label class="font-mono-num text-[11px] text-zinc-500">OCP(A)</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftOcp"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-7 w-20 rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 10.5, 2)"
              @input="onInputGuarded($event, 'ocp', 10.5, 2)"
              @blur="onBlurFormatted('ocp', 0, 10.5, 2)"
            />
            <button
              :disabled="!conn.status.connected"
              class="h-7 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 hover:border-zinc-900 hover:bg-zinc-900 hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-200 dark:hover:bg-zinc-100 dark:hover:text-zinc-950"
              @click="ctrl.setOcpA(Number(formatFinalString(draftOcp, 0, 10.5, 2)))"
            >
              设
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1.5">
          <label class="font-mono-num text-[11px] text-zinc-500">OPP(W)</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftOpp"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              class="h-7 w-20 rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 310, 0)"
              @input="onInputGuarded($event, 'opp', 310, 0)"
              @blur="onBlurFormatted('opp', 10, 310, 0)"
            />
            <button
              :disabled="!conn.status.connected"
              class="h-7 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 hover:border-zinc-900 hover:bg-zinc-900 hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-200 dark:hover:bg-zinc-100 dark:hover:text-zinc-950"
              @click="ctrl.setOppW(Number(formatFinalString(draftOpp, 10, 310, 0)))"
            >
              设
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1.5">
          <label class="font-mono-num text-[11px] text-zinc-500">OTP(℃)</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftOtp"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              class="h-7 w-20 rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 100, 0)"
              @input="onInputGuarded($event, 'otp', 100, 0)"
              @blur="onBlurFormatted('otp', 60, 100, 0)"
            />
            <button
              :disabled="!conn.status.connected"
              class="h-7 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 hover:border-zinc-900 hover:bg-zinc-900 hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-200 dark:hover:bg-zinc-100 dark:hover:text-zinc-950"
              @click="ctrl.setOtpC(Number(formatFinalString(draftOtp, 60, 100, 0)))"
            >
              设
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1.5">
          <label class="font-mono-num text-[11px] text-zinc-500">DELAY(s)</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftDelay"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              class="h-7 w-20 rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 9999, 0)"
              @input="onInputGuarded($event, 'delay', 9999, 0)"
              @blur="onBlurFormatted('delay', 0, 9999, 0)"
            />
            <button
              :disabled="!conn.status.connected"
              class="h-7 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 hover:border-zinc-900 hover:bg-zinc-900 hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-200 dark:hover:bg-zinc-100 dark:hover:text-zinc-950"
              @click="ctrl.setDelayS(Number(formatFinalString(draftDelay, 0, 9999, 0)))"
            >
              设
            </button>
          </div>
        </div>

        <div class="flex items-center justify-between gap-1.5">
          <label class="font-mono-num text-[11px] text-zinc-500">REV(s)</label>
          <div class="flex items-center gap-1">
            <input
              :value="draftRev"
              type="text"
              inputmode="numeric"
              autocomplete="off"
              class="h-7 w-20 rounded border border-zinc-300 bg-white px-1.5 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 9999, 0)"
              @input="onInputGuarded($event, 'rev', 9999, 0)"
              @blur="onBlurFormatted('rev', 0, 9999, 0)"
            />
            <button
              :disabled="!conn.status.connected"
              class="h-7 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 hover:border-zinc-900 hover:bg-zinc-900 hover:text-white disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-200 dark:hover:bg-zinc-100 dark:hover:text-zinc-950"
              @click="ctrl.setRevS(Number(formatFinalString(draftRev, 0, 9999, 0)))"
            >
              设
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
