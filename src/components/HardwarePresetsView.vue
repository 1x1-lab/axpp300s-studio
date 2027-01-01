<script setup lang="ts">
import { Check, Layers, Send } from "lucide-vue-next";
import { reactive, ref, watch } from "vue";
import { useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import type { CutoffTimeUnit, HwPresetGroup } from "../types/power";
import {
  formatFinalString,
  guardBeforeInput,
  guardInputString,
  rememberValidValue,
} from "../utils/numberInput";
import HelpTip from "./HelpTip.vue";
import UiSelect, { type UiSelectOption } from "./UiSelect.vue";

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

type NumericField =
  | "voltageV"
  | "currentA"
  | "ovpV"
  | "ocpA"
  | "cutoffCurrentA"
  | "cutoffTimeValue";

function onRowInput(e: Event, row: EditableGroup, field: NumericField, max: number, decimals: number) {
  row[field] = guardInputString(e, max, decimals);
}

function onRowBlur(row: EditableGroup, field: NumericField, max: number, decimals: number) {
  row[field] = formatFinalString(row[field], 0, max, decimals);
}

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
</script>

<template>
  <div class="w-full">
    <!-- 单张紧凑 SpaceX 参数矩阵卡片 -->
    <div
      class="overflow-hidden rounded-lg border border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]"
    >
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
          <button
            :disabled="!conn.status.connected || ctrl.busy || writingAll"
            title="依次将 M0~M4 全部 5 组参数同步写入电源"
            class="inline-flex h-7 items-center gap-1 rounded-md border border-zinc-300 bg-white px-2.5 text-[11px] font-medium text-zinc-700 transition enabled:hover:border-zinc-900 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#1c202a] dark:enabled:hover:text-zinc-100"
            @click="syncAllGroups"
          >
            <Layers class="h-3 w-3 shrink-0" />
            <span>{{ writingAll ? "写入中..." : "写入全部" }}</span>
          </button>
        </div>
      </div>

      <!-- 紧凑 8 列参数表（共享唯一表头，零重复标签） -->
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
              :class="
                ctrl.shadow.active_hw_group === row.group
                  ? 'bg-zinc-50/60 dark:bg-zinc-800/20'
                  : ''
              "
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

              <!-- VSET -->
              <td class="px-3 py-2 text-right">
                <div class="relative inline-flex items-center">
                  <input
                    :value="row.voltageV"
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    title="电压 0 ~ 30.00 V"
                    class="h-7 w-[88px] rounded border border-zinc-300 bg-white pr-4 pl-1.5 text-right font-mono-num text-xs font-semibold text-zinc-950 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100 dark:focus:border-zinc-400"
                    @focus="rememberValidValue"
                    @beforeinput="guardBeforeInput($event, 30, 2)"
                    @input="onRowInput($event, row, 'voltageV', 30, 2)"
                    @blur="onRowBlur(row, 'voltageV', 30, 2)"
                  />
                  <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">V</span>
                </div>
              </td>

              <!-- ISET -->
              <td class="px-3 py-2 text-right">
                <div class="relative inline-flex items-center">
                  <input
                    :value="row.currentA"
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    title="电流 0 ~ 10.10 A"
                    class="h-7 w-[88px] rounded border border-zinc-300 bg-white pr-4 pl-1.5 text-right font-mono-num text-xs font-semibold text-zinc-950 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100 dark:focus:border-zinc-400"
                    @focus="rememberValidValue"
                    @beforeinput="guardBeforeInput($event, 10.1, 2)"
                    @input="onRowInput($event, row, 'currentA', 10.1, 2)"
                    @blur="onRowBlur(row, 'currentA', 10.1, 2)"
                  />
                  <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
                </div>
              </td>

              <!-- OVP -->
              <td class="px-3 py-2 text-right">
                <div class="relative inline-flex items-center">
                  <input
                    :value="row.ovpV"
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    title="OVP 0 ~ 30.50 V"
                    class="h-7 w-[88px] rounded border border-zinc-200 bg-zinc-50/70 pr-4 pl-1.5 text-right font-mono-num text-xs text-zinc-800 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:focus:border-zinc-400"
                    @focus="rememberValidValue"
                    @beforeinput="guardBeforeInput($event, 30.5, 2)"
                    @input="onRowInput($event, row, 'ovpV', 30.5, 2)"
                    @blur="onRowBlur(row, 'ovpV', 30.5, 2)"
                  />
                  <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">V</span>
                </div>
              </td>

              <!-- OCP -->
              <td class="px-3 py-2 text-right">
                <div class="relative inline-flex items-center">
                  <input
                    :value="row.ocpA"
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    title="OCP 0 ~ 10.50 A"
                    class="h-7 w-[88px] rounded border border-zinc-200 bg-zinc-50/70 pr-4 pl-1.5 text-right font-mono-num text-xs text-zinc-800 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:focus:border-zinc-400"
                    @focus="rememberValidValue"
                    @beforeinput="guardBeforeInput($event, 10.5, 2)"
                    @input="onRowInput($event, row, 'ocpA', 10.5, 2)"
                    @blur="onRowBlur(row, 'ocpA', 10.5, 2)"
                  />
                  <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
                </div>
              </td>

              <!-- 关断电流 -->
              <td class="px-3 py-2 text-right">
                <div class="relative inline-flex items-center">
                  <input
                    :value="row.cutoffCurrentA"
                    type="text"
                    inputmode="decimal"
                    autocomplete="off"
                    title="关断电流 0 ~ 10.00 A"
                    class="h-7 w-[88px] rounded border border-zinc-200 bg-zinc-50/70 pr-4 pl-1.5 text-right font-mono-num text-xs text-zinc-800 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:focus:border-zinc-400"
                    @focus="rememberValidValue"
                    @beforeinput="guardBeforeInput($event, 10, 2)"
                    @input="onRowInput($event, row, 'cutoffCurrentA', 10, 2)"
                    @blur="onRowBlur(row, 'cutoffCurrentA', 10, 2)"
                  />
                  <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
                </div>
              </td>

              <!-- 关断时间 -->
              <td class="px-3 py-2 text-right">
                <div class="inline-flex items-center gap-1">
                  <input
                    :value="row.cutoffTimeValue"
                    type="text"
                    inputmode="numeric"
                    autocomplete="off"
                    title="关断时间（秒/分 0~60，时 0~99）"
                    class="h-7 w-[50px] rounded border border-zinc-200 bg-zinc-50/70 px-1.5 text-right font-mono-num text-xs text-zinc-800 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:focus:border-zinc-400"
                    @focus="rememberValidValue"
                    @beforeinput="guardBeforeInput($event, row.cutoffTimeUnit === 'hours' ? 99 : 60, 0)"
                    @input="
                      onRowInput(
                        $event,
                        row,
                        'cutoffTimeValue',
                        row.cutoffTimeUnit === 'hours' ? 99 : 60,
                        0
                      )
                    "
                    @blur="
                      onRowBlur(
                        row,
                        'cutoffTimeValue',
                        row.cutoffTimeUnit === 'hours' ? 99 : 60,
                        0
                      )
                    "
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

                  <button
                    :disabled="!conn.status.connected || ctrl.busy || writingAll"
                    title="将该组全部 6 项参数写入电源"
                    class="inline-flex h-7 items-center justify-center gap-1 rounded-md bg-zinc-900 px-2.5 text-[11px] font-medium text-white transition enabled:hover:bg-zinc-700 active:scale-95 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
                    @click="syncGroup(row)"
                  >
                    <Send class="h-3 w-3 shrink-0" />
                    <span>写入</span>
                  </button>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
      </div>
    </div>
  </div>
</template>
