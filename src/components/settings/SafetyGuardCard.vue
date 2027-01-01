<script setup lang="ts">
import { AlertTriangle, Check, Lock, RotateCcw, Send, ShieldCheck, Unlock } from "lucide-vue-next";
import { computed, reactive, ref, watch } from "vue";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { RAIL_CEILINGS, useShortDebugStore } from "../../stores/shortDebug";
import { useTelemetryStore } from "../../stores/telemetry";
import type { SafetyGuardConfig } from "../../types/power";
import { HelpTip, UiButton, UiCard, UiModal, UiNumberInput } from "../ui";
import {
  computeSafetyDiffs,
  computeSafetyRiskWarnings,
  deriveHwGuardFromSafety,
  parseNumberInRange,
  shortRailLabel,
} from "./safetyHelpers";

const emit = defineEmits<{
  (e: "dirty-change", dirty: boolean): void;
  (e: "hw-guard-synced"): void;
}>();

const conn = useConnectionStore();
const ctrl = useControlStore();
const tel = useTelemetryStore();
const shortStore = useShortDebugStore();

type SafetyFieldKey =
  | "max_voltage_v"
  | "max_current_a"
  | "max_continuous_on_sec"
  | "cleared_resistance_ohm"
  | "temp_warn_c"
  | "vin_low_warn_v";

interface SafetyFieldSpec {
  key: SafetyFieldKey;
  label: string;
  hint: string;
  unit: string;
  decimals: number;
  bold?: boolean;
}

const SAFETY_FIELDS: SafetyFieldSpec[] = [
  { key: "max_voltage_v", label: "电压上限", hint: "0.10~30V", unit: "V", decimals: 2, bold: true },
  { key: "max_current_a", label: "电流上限", hint: "0.05~10.1A", unit: "A", decimals: 2, bold: true },
  { key: "max_continuous_on_sec", label: "超时断电", hint: "0=禁用", unit: "s", decimals: 0 },
  { key: "cleared_resistance_ohm", label: "解除阻值", hint: "CC→CV阈值", unit: "Ω", decimals: 1 },
  { key: "temp_warn_c", label: "温升预警", hint: "35~100℃", unit: "℃", decimals: 1 },
  { key: "vin_low_warn_v", label: "欠压预警", hint: "5~30V", unit: "V", decimals: 1 },
];

const draft = reactive({
  ceiling_lock_enabled: false,
  max_voltage_v: "3.30",
  max_current_a: "3.00",
  max_continuous_on_sec: "60",
  cleared_resistance_ohm: "20.0",
  temp_warn_c: "65.0",
  vin_low_warn_v: "10.0",
  auto_off_on_short_cleared: true,
});

const confirmOpen = ref(false);
const confirmSyncHwGuard = ref(true);
const applying = ref(false);

function loadDraftFromStore(cfg: SafetyGuardConfig) {
  draft.ceiling_lock_enabled = cfg.ceiling_lock_enabled;
  draft.max_voltage_v = (cfg.max_voltage_mv / 1000).toFixed(2);
  draft.max_current_a = (cfg.max_current_ma / 1000).toFixed(2);
  draft.max_continuous_on_sec = String(cfg.max_continuous_on_sec);
  draft.cleared_resistance_ohm = cfg.cleared_resistance_ohm.toFixed(1);
  draft.temp_warn_c = cfg.temp_warn_c.toFixed(1);
  draft.vin_low_warn_v = cfg.vin_low_warn_v.toFixed(1);
  draft.auto_off_on_short_cleared = cfg.auto_off_on_short_cleared;
}

loadDraftFromStore(shortStore.safety);

const fieldErrors = computed(() => {
  const errs: Partial<Record<SafetyFieldKey, string>> = {};
  if (parseNumberInRange(draft.max_voltage_v, 0.1, 30, 2) === null) errs.max_voltage_v = "0.10 ~ 30.00 V";
  if (parseNumberInRange(draft.max_current_a, 0.05, 10.1, 2) === null) errs.max_current_a = "0.05 ~ 10.10 A";
  if (parseNumberInRange(draft.max_continuous_on_sec, 0, 3600, 0) === null) errs.max_continuous_on_sec = "整数 0 ~ 3600 s";
  if (parseNumberInRange(draft.cleared_resistance_ohm, 2, 500, 1) === null) errs.cleared_resistance_ohm = "2.0 ~ 500.0 Ω";
  if (parseNumberInRange(draft.temp_warn_c, 35, 100, 1) === null) errs.temp_warn_c = "35.0 ~ 100.0 ℃";
  if (parseNumberInRange(draft.vin_low_warn_v, 5, 30, 1) === null) errs.vin_low_warn_v = "5.0 ~ 30.0 V";
  return errs;
});

const hasErrors = computed(() => Object.keys(fieldErrors.value).length > 0);

const parsedNext = computed<SafetyGuardConfig | null>(() => {
  if (hasErrors.value) return null;
  return {
    ceiling_lock_enabled: draft.ceiling_lock_enabled,
    max_voltage_mv: Math.round(Number(draft.max_voltage_v.trim()) * 1000),
    max_current_ma: Math.round(Number(draft.max_current_a.trim()) * 1000),
    max_continuous_on_sec: Math.round(Number(draft.max_continuous_on_sec.trim())),
    cleared_resistance_ohm: Number(Number(draft.cleared_resistance_ohm.trim()).toFixed(1)),
    temp_warn_c: Number(Number(draft.temp_warn_c.trim()).toFixed(1)),
    vin_low_warn_v: Number(Number(draft.vin_low_warn_v.trim()).toFixed(1)),
    auto_off_on_short_cleared: draft.auto_off_on_short_cleared,
  };
});

const diffs = computed(() =>
  parsedNext.value ? computeSafetyDiffs(shortStore.safety, parsedNext.value) : []
);
const riskWarnings = computed(() =>
  parsedNext.value ? computeSafetyRiskWarnings(shortStore.safety, parsedNext.value) : []
);
const derivedHwGuard = computed(() =>
  parsedNext.value ? deriveHwGuardFromSafety(parsedNext.value) : null
);
const hasUnsavedChanges = computed(() => hasErrors.value || diffs.value.length > 0);

watch(hasUnsavedChanges, (dirty) => emit("dirty-change", dirty), { immediate: true });

watch(
  () => shortStore.safety,
  (next) => {
    if (!hasUnsavedChanges.value && !confirmOpen.value) {
      loadDraftFromStore(next);
    }
  },
  { deep: true }
);

const maxV = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_voltage_mv / 1000 : 30.0
);
const maxI = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_current_ma / 1000 : 10.1
);
const timeoutProgressPct = computed(() => {
  if (!shortStore.safety.ceiling_lock_enabled || shortStore.safety.max_continuous_on_sec <= 0) {
    return 0;
  }
  const sec = tel.latest?.continuous_on_sec ?? 0;
  return Math.min(100, (sec / shortStore.safety.max_continuous_on_sec) * 100);
});

function selectRailPreset(railMv: number) {
  draft.ceiling_lock_enabled = true;
  draft.max_voltage_v = (railMv / 1000).toFixed(2);
}

function requestSubmit() {
  if (hasErrors.value) {
    ctrl.notify("请先修正安全护栏中超出范围的红色输入项", "error");
    return;
  }
  if (diffs.value.length === 0) return;
  confirmSyncHwGuard.value = Boolean(parsedNext.value?.ceiling_lock_enabled);
  confirmOpen.value = true;
}

async function confirmApply() {
  const next = parsedNext.value;
  if (!next) return;
  applying.value = true;
  try {
    await shortStore.syncSafety(next);
    loadDraftFromStore(shortStore.safety);

    let extra = "";
    if (confirmSyncHwGuard.value) {
      const hw = deriveHwGuardFromSafety(next);
      try {
        const res = await ctrl.saveAndSyncHwGuard({
          ovp_mv: hw.ovp_mv,
          ocp_ma: hw.ocp_ma,
          opp_watts: hw.opp_watts,
          otp_c: hw.otp_c,
          delay_s: null,
          rev_s: null,
          push_to_device: conn.status.connected,
        });
        emit("hw-guard-synced");
        if (conn.status.connected) {
          extra =
            res.failed.length === 0
              ? `，并已同步下发 ${res.applied.length} 项硬件护栏`
              : `；硬件护栏已保存，下发成功 ${res.applied.length} 项、未生效 ${res.failed.length} 项`;
        } else {
          extra = "，已同步保存硬件护栏（连接电源后自动覆盖下发）";
        }
      } catch (e) {
        extra = `（硬件护栏同步失败：${String(e)}）`;
      }
    }

    confirmOpen.value = false;
    ctrl.notify(
      next.ceiling_lock_enabled
        ? `安全护栏已生效：≤${(next.max_voltage_mv / 1000).toFixed(2)}V / ≤${(next.max_current_ma / 1000).toFixed(2)}A${extra}`
        : `安全护栏已更新：上限硬锁已解除（0~30.00V / 0~10.10A 全量程）${extra}`,
      next.ceiling_lock_enabled ? "ok" : "warn"
    );
  } catch (e) {
    ctrl.notify(`保存安全护栏失败: ${String(e)}`, "error");
  } finally {
    applying.value = false;
  }
}
</script>

<template>
  <UiCard
    :tone="shortStore.safety.ceiling_lock_enabled ? 'amber' : 'default'"
    class="col-span-6 flex flex-col justify-between gap-3"
  >
    <div class="space-y-3">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <ShieldCheck
            class="h-4 w-4 shrink-0"
            :class="shortStore.safety.ceiling_lock_enabled ? 'text-amber-500' : 'text-zinc-400'"
          />
          <div>
            <div class="flex items-center gap-1.5">
              <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                软件安全护栏
              </h2>
              <HelpTip
                text="在电脑端 Rust 后端与前端双重拦截超限指令，全局保护主控仪表台、短路烧机与 MCP AI 控制；修改草稿后须点击「上送护栏设置」并确认才会生效。"
              />
            </div>
            <p class="mt-0.5 text-[11px] text-zinc-500">
              防误调高压/大流硬锁、超时自动断电与预警阈值
            </p>
          </div>
        </div>

        <UiButton
          :variant="draft.ceiling_lock_enabled ? 'amber-active' : 'secondary'"
          size="sm"
          @click="draft.ceiling_lock_enabled = !draft.ceiling_lock_enabled"
        >
          <Lock v-if="draft.ceiling_lock_enabled" class="h-3 w-3" />
          <Unlock v-else class="h-3 w-3" />
          <span>{{ draft.ceiling_lock_enabled ? "已选锁定" : "未锁定" }}</span>
        </UiButton>
      </div>

      <!-- 快捷电源轨预填 -->
      <div class="space-y-1.5">
        <div class="flex items-center justify-between text-[11px] text-zinc-500">
          <span>电源轨快速预填</span>
          <span class="font-mono-num text-[10.5px]">
            生效：{{
              shortStore.safety.ceiling_lock_enabled
                ? `≤${maxV.toFixed(2)}V / ≤${maxI.toFixed(2)}A`
                : "全量程 (30V/10.1A)"
            }}
          </span>
        </div>
        <div class="grid grid-cols-7 gap-1">
          <button
            v-for="rail in RAIL_CEILINGS"
            :key="rail.mv"
            type="button"
            :title="rail.label"
            class="inline-flex h-6 items-center justify-center rounded border font-mono-num text-[11px] font-medium transition"
            :class="
              draft.ceiling_lock_enabled && draft.max_voltage_v === (rail.mv / 1000).toFixed(2)
                ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#232a38] dark:text-zinc-50'
                : 'border-zinc-200 bg-zinc-50 text-zinc-700 hover:border-zinc-400 hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#171b24]'
            "
            @click="selectRailPreset(rail.mv)"
          >
            <span>{{ shortRailLabel(rail.mv) }}</span>
          </button>
        </div>
      </div>

      <!-- 2x3 参数草稿网格 -->
      <div
        class="grid grid-cols-2 gap-x-3 gap-y-2.5 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div
          v-for="f in SAFETY_FIELDS"
          :key="f.key"
          class="flex items-center justify-between gap-1.5"
        >
          <div class="min-w-0">
            <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">
              {{ f.label }}
            </label>
            <div
              class="truncate font-mono-num text-[10px]"
              :class="fieldErrors[f.key] ? 'text-red-500' : 'text-zinc-400'"
            >
              {{ fieldErrors[f.key] || f.hint }}
            </div>
          </div>
          <UiNumberInput
            :model-value="draft[f.key]"
            mode="free"
            :decimals="f.decimals"
            :unit="f.unit"
            :bold="f.bold"
            :error="Boolean(fieldErrors[f.key])"
            width-class="w-[78px] xl:w-22"
            @update:model-value="(v) => (draft[f.key] = String(v))"
            @enter="requestSubmit"
          />
        </div>
      </div>

      <label class="flex cursor-pointer items-center gap-2 text-[11px] text-zinc-600 dark:text-zinc-400">
        <input
          v-model="draft.auto_off_on_short_cleared"
          type="checkbox"
          class="h-3.5 w-3.5 accent-zinc-900 dark:accent-zinc-200"
        />
        <span>检测到短路解除（CC → CV）时自动关闭输出</span>
      </label>

      <div
        v-if="shortStore.safety.ceiling_lock_enabled && shortStore.safety.max_continuous_on_sec > 0"
        class="space-y-1"
      >
        <div class="flex justify-between font-mono-num text-[10px] text-zinc-500">
          <span>超时断电计时</span>
          <span>
            {{ Math.floor(tel.latest?.continuous_on_sec ?? 0) }}s /
            {{ shortStore.safety.max_continuous_on_sec }}s
          </span>
        </div>
        <div class="h-1 w-full overflow-hidden rounded-full bg-zinc-200 dark:bg-zinc-800">
          <div
            class="h-full transition-all duration-300"
            :class="timeoutProgressPct > 75 ? 'bg-red-500' : 'bg-zinc-900 dark:bg-zinc-200'"
            :style="{ width: `${timeoutProgressPct}%` }"
          />
        </div>
      </div>
    </div>

    <!-- 显式上送条 -->
    <div
      class="flex items-center justify-between gap-2 rounded-md border px-2.5 py-2 text-xs"
      :class="
        hasUnsavedChanges
          ? 'border-amber-300 bg-amber-50/70 dark:border-amber-500/40 dark:bg-amber-500/10'
          : 'border-zinc-200 bg-zinc-50/60 dark:border-zinc-800 dark:bg-[#0d0f14]'
      "
    >
      <span
        class="truncate text-[11px] font-medium"
        :class="
          hasErrors
            ? 'text-red-600 dark:text-red-400'
            : hasUnsavedChanges
              ? 'text-amber-800 dark:text-amber-300'
              : 'text-zinc-500'
        "
      >
        {{
          hasErrors
            ? "请修正红色输入项"
            : hasUnsavedChanges
              ? `${diffs.length} 项待上送（需弹窗确认）`
              : "已与当前护栏一致"
        }}
      </span>

      <div class="flex shrink-0 items-center gap-1.5">
        <UiButton
          variant="secondary"
          size="sm"
          :disabled="!hasUnsavedChanges"
          @click="loadDraftFromStore(shortStore.safety)"
        >
          <RotateCcw class="h-3 w-3" />
          <span>重置</span>
        </UiButton>
        <UiButton
          variant="primary"
          size="sm"
          :disabled="!hasUnsavedChanges || hasErrors"
          @click="requestSubmit"
        >
          <Send class="h-3 w-3" />
          <span>上送护栏</span>
        </UiButton>
      </div>
    </div>
  </UiCard>

  <!-- 软件安全护栏二次确认弹窗 -->
  <UiModal
    :open="confirmOpen && Boolean(parsedNext)"
    title="确认上送安全护栏设置"
    :closable="!applying"
    @close="confirmOpen = false"
  >
    <template #icon>
      <AlertTriangle v-if="riskWarnings.length > 0" class="h-4 w-4 text-amber-500" />
      <ShieldCheck v-else class="h-4 w-4 text-emerald-500" />
    </template>

    <div class="space-y-3">
      <div
        v-if="riskWarnings.length > 0"
        class="space-y-1 rounded-lg border border-red-300 bg-red-50/80 px-3 py-2.5 text-[11px] leading-relaxed text-red-800 dark:border-red-500/45 dark:bg-red-500/10 dark:text-red-300"
      >
        <div class="font-semibold">高风险护栏放宽提示</div>
        <p v-for="(w, idx) in riskWarnings" :key="idx">• {{ w }}</p>
      </div>

      <div class="overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-800">
        <div
          class="border-b border-zinc-100 bg-zinc-50 px-3 py-1.5 text-[11px] font-medium text-zinc-500 dark:border-zinc-800 dark:bg-[#0d0f14]"
        >
          以下 {{ diffs.length }} 项护栏参数将被应用到 Rust 后端并持久保存：
        </div>
        <div class="divide-y divide-zinc-100 dark:divide-zinc-800/70">
          <div
            v-for="item in diffs"
            :key="item.label"
            class="flex items-center justify-between gap-3 px-3 py-2"
          >
            <span class="font-medium text-zinc-700 dark:text-zinc-300">{{ item.label }}</span>
            <div class="flex items-center gap-1.5 font-mono-num text-[11px]">
              <span class="text-zinc-400 line-through">{{ item.before }}</span>
              <span class="text-zinc-400">→</span>
              <span
                class="font-semibold"
                :class="
                  item.risky
                    ? 'text-red-600 dark:text-red-400'
                    : 'text-emerald-700 dark:text-emerald-400'
                "
              >
                {{ item.after }}
              </span>
            </div>
          </div>
        </div>
      </div>

      <label
        v-if="derivedHwGuard"
        class="flex cursor-pointer items-start gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2 text-[11px] text-zinc-700 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300"
      >
        <input
          v-model="confirmSyncHwGuard"
          type="checkbox"
          class="mt-0.5 h-3.5 w-3.5 accent-zinc-900 dark:accent-zinc-200"
        />
        <div class="space-y-0.5">
          <div class="font-medium text-zinc-900 dark:text-zinc-100">
            同步更新电源本机硬件护栏
            <span class="font-normal text-zinc-500">
              {{
                conn.status.connected
                  ? "（立即写入电源并保存）"
                  : "（保存到本地，连接电源后自动覆盖下发）"
              }}
            </span>
          </div>
          <div class="font-mono-num text-[10.5px] text-zinc-600 dark:text-zinc-400">
            OVP {{ (derivedHwGuard.ovp_mv / 1000).toFixed(2) }}V ·
            OCP {{ (derivedHwGuard.ocp_ma / 1000).toFixed(2) }}A ·
            OPP {{ derivedHwGuard.opp_watts }}W ·
            OTP {{ derivedHwGuard.otp_c }}℃
          </div>
        </div>
      </label>
    </div>

    <template #footer>
      <UiButton variant="secondary" size="md" :disabled="applying" @click="confirmOpen = false">
        <span>取消</span>
      </UiButton>
      <UiButton
        :variant="riskWarnings.length > 0 ? 'danger' : 'primary'"
        size="md"
        :disabled="applying"
        @click="confirmApply"
      >
        <Check class="h-3.5 w-3.5" />
        <span>{{ applying ? "正在应用..." : "确认上送并生效" }}</span>
      </UiButton>
    </template>
  </UiModal>
</template>
