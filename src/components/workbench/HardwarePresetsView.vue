<script setup lang="ts">
import { Check, Layers, Send } from "lucide-vue-next";
import { reactive, ref, watch } from "vue";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import type { CutoffTimeUnit, HwPresetGroup } from "../../types/power";
import { formatFinalString } from "../../utils/numberInput";
import { HelpTip, UiButton, UiCard, UiNumberInput, UiSelect, type UiSelectOption } from "../ui";

const TIME_UNIT_OPTIONS: UiSelectOption[] = [
  { value: "seconds", label: "秒" },
  { value: "minutes", label: "分" },
  { value: "hours", label: "时" },
];

const conn = useConnectionStore();
const ctrl = useControlStore();
const writingAll = ref(false);

interface EditableGroup {
  group: number;
  voltageV: string;
  currentA: string;
  ovpV: string;
  ocpA: string;
  cutoffCurrentA: string;
  cutoffTimeValue: string;
  cutoffTimeUnit: CutoffTimeUnit;
}

const DEFAULT_ROWS: EditableGroup[] = [
  { group: 0, voltageV: "3.30", currentA: "0.30", ovpV: "3.60", ocpA: "0.50", cutoffCurrentA: "0.00", cutoffTimeValue: "0", cutoffTimeUnit: "minutes" },
  { group: 1, voltageV: "5.00", currentA: "0.50", ovpV: "5.50", ocpA: "1.00", cutoffCurrentA: "0.00", cutoffTimeValue: "0", cutoffTimeUnit: "minutes" },
  { group: 2, voltageV: "12.00", currentA: "1.00", ovpV: "13.00", ocpA: "1.50", cutoffCurrentA: "0.00", cutoffTimeValue: "0", cutoffTimeUnit: "minutes" },
  { group: 3, voltageV: "4.20", currentA: "1.00", ovpV: "4.35", ocpA: "1.20", cutoffCurrentA: "0.10", cutoffTimeValue: "0", cutoffTimeUnit: "minutes" },
  { group: 4, voltageV: "1.80", currentA: "0.20", ovpV: "2.00", ocpA: "0.40", cutoffCurrentA: "0.00", cutoffTimeValue: "0", cutoffTimeUnit: "minutes" },
];

const rows = reactive<EditableGroup[]>(DEFAULT_ROWS.map((r) => ({ ...r })));

watch(
  () => ctrl.shadow.hw_groups,
  (groups) => {
    if (!groups || groups.length === 0) return;
    groups.forEach((g) => {
      const target = rows.find((r) => r.group === g.group);
      if (target) {
        target.voltageV = (g.voltage_mv / 1000).toFixed(2);
        target.currentA = (g.current_ma / 1000).toFixed(2);
        target.ovpV = (g.ovp_mv / 1000).toFixed(2);
        target.ocpA = (g.ocp_ma / 1000).toFixed(2);
        target.cutoffCurrentA = (g.cutoff_current_ma / 1000).toFixed(2);
        target.cutoffTimeValue = String(g.cutoff_time_value);
        target.cutoffTimeUnit = g.cutoff_time_unit;
      }
    });
  },
  { deep: true, immediate: true }
);

function buildPayload(row: EditableGroup): HwPresetGroup {
  const v = Number(formatFinalString(row.voltageV, 0, 30, 2));
  const i = Number(formatFinalString(row.currentA, 0, 10.1, 2));
  const ovp = Number(formatFinalString(row.ovpV, 0, 30.5, 2));
  const ocp = Number(formatFinalString(row.ocpA, 0, 10.5, 2));
  const cutI = Number(formatFinalString(row.cutoffCurrentA, 0, 10, 2));
  const maxTime = row.cutoffTimeUnit === "hours" ? 99 : 60;
  const cutT = Number(formatFinalString(row.cutoffTimeValue, 0, maxTime, 0));

  row.voltageV = v.toFixed(2);
  row.currentA = i.toFixed(2);
  row.ovpV = ovp.toFixed(2);
  row.ocpA = ocp.toFixed(2);
  row.cutoffCurrentA = cutI.toFixed(2);
  row.cutoffTimeValue = String(Math.round(cutT));

  return {
    group: row.group,
    voltage_mv: Math.round(v * 1000),
    current_ma: Math.round(i * 1000),
    ovp_mv: Math.round(ovp * 1000),
    ocp_ma: Math.round(ocp * 1000),
    cutoff_current_ma: Math.round(cutI * 1000),
    cutoff_time_value: Math.round(cutT),
    cutoff_time_unit: row.cutoffTimeUnit,
  };
}

function hexRange(group: number) {
  const start = (group * 16 + 10).toString(16).toUpperCase().padStart(2, "0");
  const end = (group * 16 + 15).toString(16).toUpperCase().padStart(2, "0");
  return `0x${start}–${end}`;
}

async function syncGroup(row: EditableGroup) {
  await ctrl.writeHwGroup(buildPayload(row));
}

async function syncAllGroups() {
  if (writingAll.value) return;
  writingAll.value = true;
  try {
    for (const row of rows) {
      await ctrl.writeHwGroup(buildPayload(row));
    }
  } finally {
    writingAll.value = false;
  }
}

const NUMERIC_COLUMNS = [
  { key: "voltageV" as const, max: 30, unit: "V", title: "电压 0 ~ 30.00 V", primary: true },
  { key: "currentA" as const, max: 10.1, unit: "A", title: "电流 0 ~ 10.10 A", primary: true },
  { key: "ovpV" as const, max: 30.5, unit: "V", title: "OVP 0 ~ 30.50 V", primary: false },
  { key: "ocpA" as const, max: 10.5, unit: "A", title: "OCP 0 ~ 10.50 A", primary: false },
  { key: "cutoffCurrentA" as const, max: 10, unit: "A", title: "关断电流 0 ~ 10.00 A", primary: false },
];
</script>

<template>
  <div class="w-full">
    <UiCard padding="none" class="overflow-hidden">
      <!-- 顶栏 -->
      <div
        class="flex h-10 items-center justify-between gap-3 border-b border-zinc-200 px-3.5 dark:border-zinc-800"
      >
        <div class="flex items-center gap-2">
          <div class="h-3.5 w-1 rounded-full bg-zinc-900 dark:bg-zinc-100" />
          <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
            本机预设矩阵
          </h2>
          <span
            class="inline-flex h-5 items-center rounded border border-zinc-200 bg-zinc-50 px-1.5 font-mono-num text-[10px] font-medium text-zinc-500 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400"
          >
            <span class="translate-y-[0.5px] leading-none">M0–M4</span>
          </span>
          <HelpTip
            variant="warn"
            text="本页指令（0x09 ~ 0x4F）仅在电源屏幕处于「中文界面」时生效。协议不支持回读机内列表，写入成功后自动保存在本地；支持关断电流与关断时间，适合电池充电或定时老化。"
          />
        </div>

        <div class="flex items-center gap-2">
          <span
            class="rounded border border-amber-300/70 bg-amber-50/70 px-2 py-0.5 font-mono-num text-[10px] font-medium text-amber-800 dark:border-amber-500/35 dark:bg-amber-500/10 dark:text-amber-400"
          >
            CHINESE UI · 当前 M{{ ctrl.shadow.active_hw_group }}
          </span>
          <UiButton
            variant="secondary"
            size="sm"
            :disabled="!conn.status.connected || ctrl.busy || writingAll"
            title="依次将 M0~M4 全部 5 组参数同步写入电源"
            @click="syncAllGroups"
          >
            <Layers class="h-3 w-3 shrink-0" />
            <span>{{ writingAll ? "写入中..." : "写入全部" }}</span>
          </UiButton>
        </div>
      </div>

      <!-- 紧凑 8 列参数表 -->
      <div class="overflow-x-auto">
        <table class="w-full border-collapse text-xs">
          <thead>
            <tr
              class="border-b border-zinc-200 bg-zinc-50/80 text-[10.5px] font-semibold text-zinc-500 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400"
            >
              <th class="w-[140px] py-2 pl-4 pr-2 text-left font-mono-num tracking-wider">组别</th>
              <th class="px-3 py-2 text-right" title="范围 0 ~ 30.00 V">电压 VSET</th>
              <th class="px-3 py-2 text-right" title="范围 0 ~ 10.10 A">电流 ISET</th>
              <th class="px-3 py-2 text-right" title="过压保护 0 ~ 30.50 V">OVP</th>
              <th class="px-3 py-2 text-right" title="过流保护 0 ~ 10.50 A">OCP</th>
              <th class="px-3 py-2 text-right" title="截止关断电流 0 ~ 10.00 A（0=禁用）">关断电流</th>
              <th class="w-[140px] px-3 py-2 text-right" title="定时关断（0=不限时）">关断时间</th>
              <th class="w-[164px] py-2 pl-3 pr-4 text-right">操作</th>
            </tr>
          </thead>

          <tbody class="divide-y divide-zinc-100 dark:divide-zinc-800/70">
            <tr
              v-for="row in rows"
              :key="row.group"
              class="transition-colors hover:bg-zinc-50/80 dark:hover:bg-zinc-800/25"
              :class="ctrl.shadow.active_hw_group === row.group ? 'bg-zinc-50/60 dark:bg-zinc-800/20' : ''"
            >
              <!-- 组别与地址 -->
              <td
                class="py-2 pl-3.5 pr-2"
                :class="
                  ctrl.shadow.active_hw_group === row.group
                    ? 'border-l-2 border-l-zinc-900 dark:border-l-zinc-100'
                    : 'border-l-2 border-l-transparent'
                "
              >
                <div class="flex items-center gap-2">
                  <span
                    class="inline-flex h-6 w-7 shrink-0 items-center justify-center rounded font-mono-num text-[11px] font-semibold"
                    :class="
                      ctrl.shadow.active_hw_group === row.group
                        ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                        : 'border border-zinc-200 bg-zinc-50 text-zinc-700 dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-300'
                    "
                  >
                    <span class="translate-y-[0.5px] leading-none">M{{ row.group }}</span>
                  </span>
                  <span class="font-mono-num text-[10.5px] text-zinc-400 dark:text-zinc-500">
                    {{ hexRange(row.group) }}
                  </span>
                </div>
              </td>

              <!-- 5 项常规数值列 -->
              <td v-for="col in NUMERIC_COLUMNS" :key="col.key" class="px-3 py-2 text-right">
                <UiNumberInput
                  :model-value="row[col.key]"
                  :min="0"
                  :max="col.max"
                  :decimals="2"
                  :unit="col.unit"
                  :bold="col.primary"
                  :tone="col.primary ? 'default' : 'muted'"
                  width-class="w-[88px]"
                  :title="col.title"
                  @update:model-value="(v) => (row[col.key] = String(v))"
                />
              </td>

              <!-- 关断时间 -->
              <td class="px-3 py-2 text-right">
                <div class="inline-flex items-center gap-1">
                  <UiNumberInput
                    :model-value="row.cutoffTimeValue"
                    :min="0"
                    :max="row.cutoffTimeUnit === 'hours' ? 99 : 60"
                    :decimals="0"
                    tone="muted"
                    width-class="w-[50px]"
                    title="关断时间（秒/分 0~60，时 0~99）"
                    @update:model-value="(v) => (row.cutoffTimeValue = String(v))"
                  />
                  <UiSelect
                    :model-value="row.cutoffTimeUnit"
                    :options="TIME_UNIT_OPTIONS"
                    trigger-class="h-7 w-[50px] shrink-0"
                    @update:model-value="
                      (v) => {
                        row.cutoffTimeUnit = v as CutoffTimeUnit;
                        const maxT = row.cutoffTimeUnit === 'hours' ? 99 : 60;
                        row.cutoffTimeValue = formatFinalString(row.cutoffTimeValue, 0, maxT, 0);
                      }
                    "
                  />
                </div>
              </td>

              <!-- 操作 -->
              <td class="py-2 pl-3 pr-4 text-right">
                <div class="inline-flex items-center gap-1.5">
                  <button
                    type="button"
                    :disabled="!conn.status.connected"
                    title="切换电源本机参数列表至该组 (0x09)"
                    class="inline-flex h-7 items-center justify-center gap-1 rounded-md border px-2 text-[11px] font-medium transition disabled:opacity-35"
                    :class="
                      ctrl.shadow.active_hw_group === row.group
                        ? 'border-emerald-300 bg-emerald-50 text-emerald-700 hover:bg-emerald-100 dark:border-emerald-500/40 dark:bg-emerald-500/10 dark:text-emerald-400 dark:hover:bg-emerald-500/20'
                        : 'border-zinc-300 bg-white text-zinc-700 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:text-zinc-100'
                    "
                    @click="ctrl.selectHwGroup(row.group)"
                  >
                    <Check class="h-3 w-3 shrink-0" />
                    <span>{{ ctrl.shadow.active_hw_group === row.group ? "当前" : "启用" }}</span>
                  </button>

                  <UiButton
                    variant="primary"
                    size="sm"
                    pressable
                    :disabled="!conn.status.connected || ctrl.busy || writingAll"
                    title="将该组全部 6 项参数写入电源"
                    @click="syncGroup(row)"
                  >
                    <Send class="h-3 w-3 shrink-0" />
                    <span>写入</span>
                  </UiButton>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </UiCard>
  </div>
</template>
