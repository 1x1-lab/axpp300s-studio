<script setup lang="ts">
import { Check, Cpu, RotateCcw, Send, Sparkles } from "lucide-vue-next";
import { computed, reactive, ref, watch } from "vue";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { useShortDebugStore } from "../../stores/shortDebug";
import type { HwGuardPatch, ShadowSettings } from "../../types/power";
import { HelpTip, UiButton, UiCard, UiModal, UiNumberInput } from "../ui";
import {
  computeHwGuardDiffs,
  deriveHwGuardFromSafety,
  parseNumberInRange,
} from "./safetyHelpers";

const emit = defineEmits<{
  (e: "dirty-change", dirty: boolean): void;
}>();

const conn = useConnectionStore();
const ctrl = useControlStore();
const shortStore = useShortDebugStore();

type HwFieldKey = "ovp_v" | "ocp_a" | "opp_w" | "otp_c" | "delay_s" | "rev_s";

interface HwFieldSpec {
  key: HwFieldKey;
  label: string;
  hint: string;
  unit: string;
  decimals: number;
  bold?: boolean;
}

const HW_FIELDS: HwFieldSpec[] = [
  { key: "ovp_v", label: "过压 OVP", hint: "0~30.5V · 数字/曲线", unit: "V", decimals: 2, bold: true },
  { key: "ocp_a", label: "过流 OCP", hint: "0~10.5A · 数字/曲线", unit: "A", decimals: 2, bold: true },
  { key: "opp_w", label: "过功率 OPP", hint: "10~310W · 全界面", unit: "W", decimals: 0 },
  { key: "otp_c", label: "过温 OTP", hint: "60~100℃ · 全界面", unit: "℃", decimals: 0 },
  { key: "delay_s", label: "延时 DELAY", hint: "0~9999s (0=关)", unit: "s", decimals: 0 },
  { key: "rev_s", label: "翻转 REV", hint: "0~9999s (0=关)", unit: "s", decimals: 0 },
];

const draft = reactive<Record<HwFieldKey, string>>({
  ovp_v: "3.60",
  ocp_a: "3.25",
  opp_w: "150",
  otp_c: "80",
  delay_s: "0",
  rev_s: "0",
});

const confirmOpen = ref(false);
const applying = ref(false);

function loadFromShadow(sh: ShadowSettings) {
  draft.ovp_v = sh.ovp_mv !== null ? (sh.ovp_mv / 1000).toFixed(2) : "3.60";
  draft.ocp_a = sh.ocp_ma !== null ? (sh.ocp_ma / 1000).toFixed(2) : "3.25";
  draft.opp_w = sh.opp_watts !== null ? String(sh.opp_watts) : "150";
  draft.otp_c = sh.otp_c !== null ? String(sh.otp_c) : "80";
  draft.delay_s = sh.delay_s !== null ? String(sh.delay_s) : "0";
  draft.rev_s = sh.rev_s !== null ? String(sh.rev_s) : "0";
}

loadFromShadow(ctrl.shadow);

const fieldErrors = computed(() => {
  const errs: Partial<Record<HwFieldKey, string>> = {};
  if (parseNumberInRange(draft.ovp_v, 0, 30.5, 2) === null) errs.ovp_v = "0 ~ 30.50 V";
  if (parseNumberInRange(draft.ocp_a, 0, 10.5, 2) === null) errs.ocp_a = "0 ~ 10.50 A";
  if (parseNumberInRange(draft.opp_w, 10, 310, 0) === null) errs.opp_w = "10 ~ 310 W";
  if (parseNumberInRange(draft.otp_c, 60, 100, 0) === null) errs.otp_c = "60 ~ 100 ℃";
  if (parseNumberInRange(draft.delay_s, 0, 9999, 0) === null) errs.delay_s = "0 ~ 9999 s";
  if (parseNumberInRange(draft.rev_s, 0, 9999, 0) === null) errs.rev_s = "0 ~ 9999 s";
  return errs;
});

const hasErrors = computed(() => Object.keys(fieldErrors.value).length > 0);

const parsedNext = computed<Omit<HwGuardPatch, "push_to_device"> | null>(() => {
  if (hasErrors.value) return null;
  const oppRaw = Math.min(30, Math.max(0, Math.round((Number(draft.opp_w.trim()) - 10) / 10)));
  const otpRaw = Math.min(10, Math.max(6, Math.round(Number(draft.otp_c.trim()) / 10)));
  return {
    ovp_mv: Math.floor(Math.round(Number(draft.ovp_v.trim()) * 1000) / 10) * 10,
    ocp_ma: Math.floor(Math.round(Number(draft.ocp_a.trim()) * 1000) / 10) * 10,
    opp_watts: oppRaw * 10 + 10,
    otp_c: otpRaw * 10,
    delay_s: Math.round(Number(draft.delay_s.trim())),
    rev_s: Math.round(Number(draft.rev_s.trim())),
  };
});

const diffs = computed(() =>
  parsedNext.value ? computeHwGuardDiffs(ctrl.shadow, parsedNext.value) : []
);
const hasUnsavedChanges = computed(() => hasErrors.value || diffs.value.length > 0);

watch(hasUnsavedChanges, (dirty) => emit("dirty-change", dirty), { immediate: true });

watch(
  () => ctrl.shadow,
  (next) => {
    if (!hasUnsavedChanges.value && !confirmOpen.value) {
      loadFromShadow(next);
    }
  },
  { deep: true }
);

function reloadFromShadow() {
  loadFromShadow(ctrl.shadow);
}

defineExpose({ reloadFromShadow });

function fillFromSafety() {
  const hw = deriveHwGuardFromSafety(shortStore.safety);
  draft.ovp_v = (hw.ovp_mv / 1000).toFixed(2);
  draft.ocp_a = (hw.ocp_ma / 1000).toFixed(2);
  draft.opp_w = String(hw.opp_watts);
  draft.otp_c = String(hw.otp_c);
}

function requestSubmit() {
  if (hasErrors.value) {
    ctrl.notify("请先修正硬件护栏中超出范围的红色输入项", "error");
    return;
  }
  if (diffs.value.length === 0 && !conn.status.connected) return;
  confirmOpen.value = true;
}

async function confirmApply() {
  const next = parsedNext.value;
  if (!next) return;
  applying.value = true;
  try {
    const res = await ctrl.saveAndSyncHwGuard({
      ...next,
      push_to_device: conn.status.connected,
    });
    loadFromShadow(ctrl.shadow);
    confirmOpen.value = false;
    if (conn.status.connected) {
      if (res.failed.length === 0) {
        ctrl.notify(`硬件护栏已下发至电源（共 ${res.applied.length} 项）`, "ok");
      } else {
        ctrl.notify(
          `硬件护栏已保存：电源下发成功 ${res.applied.length} 项，未生效 ${res.failed.length} 项（${res.failed[0]}）`,
          "warn"
        );
      }
    } else {
      ctrl.notify(
        `已保存 ${res.saved.length} 项硬件护栏，连接电源后将通过配置覆盖自动下发`,
        "ok"
      );
    }
  } catch (e) {
    ctrl.notify(`上送硬件护栏失败: ${String(e)}`, "error");
  } finally {
    applying.value = false;
  }
}

const confirmRows = computed(() => {
  const n = parsedNext.value;
  if (!n) return [];
  return [
    { label: "过压保护 OVP", value: `${((n.ovp_mv ?? 0) / 1000).toFixed(2)} V` },
    { label: "过流保护 OCP", value: `${((n.ocp_ma ?? 0) / 1000).toFixed(2)} A` },
    { label: "过功率保护 OPP", value: `${n.opp_watts} W` },
    { label: "过温保护 OTP", value: `${n.otp_c} ℃` },
    { label: "延时输出 DELAY", value: `${n.delay_s} s` },
    { label: "状态翻转 REV", value: `${n.rev_s} s` },
  ];
});
</script>

<template>
  <UiCard class="col-span-6 flex flex-col justify-between gap-3">
    <div class="space-y-3">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Cpu class="h-4 w-4 shrink-0 text-zinc-500 dark:text-zinc-400" />
          <div>
            <div class="flex items-center gap-1.5">
              <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                硬件护栏与定时（电源本机）
              </h2>
              <HelpTip
                text="写入 AX PP300S 电源芯片内部执行（断开电脑也有效）。支持离线编辑保存，连接电源后随配置覆盖自动同步。"
              />
            </div>
            <p class="mt-0.5 text-[11px] text-zinc-500">
              电源本机保护阈值与定时，离线保存、联机同步
            </p>
          </div>
        </div>

        <UiButton
          variant="secondary"
          size="sm"
          title="根据当前软件安全护栏自动推算 OVP/OCP/OPP/OTP（仅填入草稿）"
          @click="fillFromSafety"
        >
          <Sparkles class="h-3 w-3" />
          <span>按安全护栏推算</span>
        </UiButton>
      </div>

      <!-- 2x3 硬件护栏草稿网格 -->
      <div
        class="grid grid-cols-2 gap-x-3 gap-y-2.5 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div
          v-for="f in HW_FIELDS"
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

      <p class="text-[11px] leading-relaxed text-zinc-500">
        AX PP300 协议不支持回读机内硬件保护值；建议在此保存后配合下方「连接后配置覆盖」，确保每次联机硬件保护与软件完全一致。
      </p>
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
              ? `${diffs.length} 项待同步（需弹窗确认）`
              : conn.status.connected
                ? "已与本地一致（可强制重新写入电源）"
                : "已保存本地，联机后自动覆盖"
        }}
      </span>

      <div class="flex shrink-0 items-center gap-1.5">
        <UiButton
          variant="secondary"
          size="sm"
          :disabled="!hasUnsavedChanges"
          @click="loadFromShadow(ctrl.shadow)"
        >
          <RotateCcw class="h-3 w-3" />
          <span>重置</span>
        </UiButton>
        <UiButton
          variant="primary"
          size="sm"
          :disabled="hasErrors || (!hasUnsavedChanges && !conn.status.connected)"
          @click="requestSubmit"
        >
          <Send class="h-3 w-3" />
          <span>{{ conn.status.connected ? "上送同步" : "保存配置" }}</span>
        </UiButton>
      </div>
    </div>
  </UiCard>

  <!-- 硬件护栏独立上送确认弹窗 -->
  <UiModal
    :open="confirmOpen && Boolean(parsedNext)"
    :title="conn.status.connected ? '确认保存并下发硬件护栏到电源' : '确认保存硬件护栏配置'"
    :closable="!applying"
    @close="confirmOpen = false"
  >
    <template #icon>
      <Cpu class="h-4 w-4 text-emerald-500" />
    </template>

    <div class="space-y-3">
      <div class="overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-800">
        <div
          class="border-b border-zinc-100 bg-zinc-50 px-3 py-1.5 text-[11px] font-medium text-zinc-500 dark:border-zinc-800 dark:bg-[#0d0f14]"
        >
          {{
            conn.status.connected
              ? "以下 6 项电源本机硬件保护与定时将保存并立即写入电源："
              : "当前未连接电源，以下 6 项将保存并在连接电源后自动覆盖下发："
          }}
        </div>
        <div class="divide-y divide-zinc-100 font-mono-num dark:divide-zinc-800/70">
          <div
            v-for="row in confirmRows"
            :key="row.label"
            class="flex items-center justify-between px-3 py-1.5"
          >
            <span class="font-sans text-zinc-700 dark:text-zinc-300">{{ row.label }}</span>
            <span class="font-semibold text-zinc-950 dark:text-zinc-100">{{ row.value }}</span>
          </div>
        </div>
      </div>

      <p class="text-[11px] leading-relaxed text-zinc-500">
        提示：OVP / OCP / DELAY / REV 需电源处于「数字或曲线界面」生效，OPP / OTP 全界面生效；本操作不会自动开启输出。
      </p>
    </div>

    <template #footer>
      <UiButton variant="secondary" size="md" :disabled="applying" @click="confirmOpen = false">
        <span>取消</span>
      </UiButton>
      <UiButton variant="primary" size="md" :disabled="applying" @click="confirmApply">
        <Check class="h-3.5 w-3.5" />
        <span>
          {{
            applying
              ? "正在同步..."
              : conn.status.connected
                ? "确认并写入电源"
                : "确认保存配置"
          }}
        </span>
      </UiButton>
    </template>
  </UiModal>
</template>
