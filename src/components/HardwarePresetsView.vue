<script setup lang="ts">
import { Check, Send } from "lucide-vue-next";
import { reactive, watch } from "vue";
import { useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import type { CutoffTimeUnit, HwPresetGroup } from "../types/power";
import {
  formatFinalNumber,
  guardBeforeInput,
  guardInputNumber,
  rememberValidValue,
} from "../utils/numberInput";
import HelpTip from "./HelpTip.vue";

const conn = useConnectionStore();
const ctrl = useControlStore();

interface EditableGroup {
  group: number;
  voltageV: number;
  currentA: number;
  ovpV: number;
  ocpA: number;
  cutoffCurrentA: number;
  cutoffTimeValue: number;
  cutoffTimeUnit: CutoffTimeUnit;
}

const rows = reactive<EditableGroup[]>(
  Array.from({ length: 5 }, (_, g) => ({
    group: g,
    voltageV: 3.3,
    currentA: 0.3,
    ovpV: 3.6,
    ocpA: 0.5,
    cutoffCurrentA: 0,
    cutoffTimeValue: 0,
    cutoffTimeUnit: "minutes",
  }))
);

watch(
  () => ctrl.shadow.hw_groups,
  (groups) => {
    if (!groups || groups.length === 0) return;
    groups.forEach((g) => {
      const target = rows.find((r) => r.group === g.group);
      if (target) {
        target.voltageV = Number((g.voltage_mv / 1000).toFixed(2));
        target.currentA = Number((g.current_ma / 1000).toFixed(2));
        target.ovpV = Number((g.ovp_mv / 1000).toFixed(2));
        target.ocpA = Number((g.ocp_ma / 1000).toFixed(2));
        target.cutoffCurrentA = Number((g.cutoff_current_ma / 1000).toFixed(2));
        target.cutoffTimeValue = g.cutoff_time_value;
        target.cutoffTimeUnit = g.cutoff_time_unit;
      }
    });
  },
  { deep: true, immediate: true }
);

function applyRowNum(e: Event, max: number, decimals: number, setter: (v: number) => void) {
  const v = guardInputNumber(e, max, decimals);
  if (v !== null) setter(v);
}

async function syncGroup(row: EditableGroup) {
  const payload: HwPresetGroup = {
    group: row.group,
    voltage_mv: Math.min(30000, Math.max(0, Math.round(row.voltageV * 1000))),
    current_ma: Math.min(10100, Math.max(0, Math.round(row.currentA * 1000))),
    ovp_mv: Math.min(30500, Math.max(0, Math.round(row.ovpV * 1000))),
    ocp_ma: Math.min(10500, Math.max(0, Math.round(row.ocpA * 1000))),
    cutoff_current_ma: Math.min(10000, Math.max(0, Math.round(row.cutoffCurrentA * 1000))),
    cutoff_time_value: Math.min(
      row.cutoffTimeUnit === "hours" ? 99 : 60,
      Math.max(0, Math.round(row.cutoffTimeValue))
    ),
    cutoff_time_unit: row.cutoffTimeUnit,
  };
  await ctrl.writeHwGroup(payload);
}
</script>

<template>
  <div class="space-y-3">
    <div class="flex items-center gap-2 px-0.5">
      <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
        本机 5 组参数列表（中文界面）
      </h2>
      <HelpTip
        variant="warn"
        text="本页指令（0x09 ~ 0x4F）仅在电源屏幕处于「中文界面」时生效。协议不支持回读机内参数列表，写入成功后将同步保存在本地配置中；支持关断电流与关断时间，适合电池充电或定时老化。"
      />
    </div>

    <div class="grid grid-cols-1 gap-2.5">
      <div
        v-for="row in rows"
        :key="row.group"
        class="rounded-lg border p-3.5 transition"
        :class="
          ctrl.shadow.active_hw_group === row.group
            ? 'border-zinc-900 bg-white dark:border-zinc-400 dark:bg-[#111318]'
            : 'border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]'
        "
      >
        <div class="mb-2.5 flex flex-wrap items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <span
              class="flex h-6 w-7 items-center justify-center rounded bg-zinc-900 font-mono-num text-[11px] font-semibold text-white dark:bg-zinc-100 dark:text-zinc-950"
            >
              M{{ row.group }}
            </span>
            <span class="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
              参数列表 {{ row.group }}
            </span>
            <span class="font-mono-num text-[11px] text-zinc-400">
              0x{{ (row.group * 16 + 10).toString(16).toUpperCase().padStart(2, "0") }}..0x{{
                (row.group * 16 + 15).toString(16).toUpperCase().padStart(2, "0")
              }}
            </span>
          </div>

          <div class="flex items-center gap-2">
            <button
              :disabled="!conn.status.connected"
              class="flex items-center gap-1 rounded-md border border-zinc-300 bg-white px-2.5 py-1 text-xs font-medium text-zinc-700 hover:border-zinc-900 hover:text-zinc-950 disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400"
              @click="ctrl.selectHwGroup(row.group)"
            >
              <Check class="h-3.5 w-3.5" />
              <span>切换 (0x09)</span>
            </button>
            <button
              :disabled="!conn.status.connected || ctrl.busy"
              class="flex items-center gap-1 rounded-md bg-zinc-900 px-3 py-1 text-xs font-medium text-white hover:bg-zinc-700 disabled:opacity-35 dark:bg-zinc-100 dark:text-zinc-950 dark:hover:bg-white"
              @click="syncGroup(row)"
            >
              <Send class="h-3 w-3" />
              <span>写入 6 项</span>
            </button>
          </div>
        </div>

        <div class="grid grid-cols-6 gap-2.5 text-xs">
          <div class="space-y-1">
            <label class="text-[11px] font-medium text-zinc-600 dark:text-zinc-400">电压 (0~30V)</label>
            <input
              :value="row.voltageV"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-8 w-24 rounded border border-zinc-300 bg-zinc-50 px-2 text-right font-mono-num text-zinc-900 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 30, 2)"
              @input="applyRowNum($event, 30, 2, (v) => (row.voltageV = v))"
              @blur="row.voltageV = formatFinalNumber($event, 0, 30, 2)"
            />
          </div>
          <div class="space-y-1">
            <label class="text-[11px] font-medium text-zinc-600 dark:text-zinc-400">电流 (0~10.1A)</label>
            <input
              :value="row.currentA"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-8 w-24 rounded border border-zinc-300 bg-zinc-50 px-2 text-right font-mono-num text-zinc-900 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 10.1, 2)"
              @input="applyRowNum($event, 10.1, 2, (v) => (row.currentA = v))"
              @blur="row.currentA = formatFinalNumber($event, 0, 10.1, 2)"
            />
          </div>
          <div class="space-y-1">
            <label class="text-[11px] text-zinc-500">OVP (0~30.5V)</label>
            <input
              :value="row.ovpV"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-8 w-24 rounded border border-zinc-300 bg-zinc-50 px-2 text-right font-mono-num text-zinc-900 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 30.5, 2)"
              @input="applyRowNum($event, 30.5, 2, (v) => (row.ovpV = v))"
              @blur="row.ovpV = formatFinalNumber($event, 0, 30.5, 2)"
            />
          </div>
          <div class="space-y-1">
            <label class="text-[11px] text-zinc-500">OCP (0~10.5A)</label>
            <input
              :value="row.ocpA"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-8 w-24 rounded border border-zinc-300 bg-zinc-50 px-2 text-right font-mono-num text-zinc-900 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 10.5, 2)"
              @input="applyRowNum($event, 10.5, 2, (v) => (row.ocpA = v))"
              @blur="row.ocpA = formatFinalNumber($event, 0, 10.5, 2)"
            />
          </div>
          <div class="space-y-1">
            <label class="text-[11px] text-zinc-500">关断电流 (0~10A)</label>
            <input
              :value="row.cutoffCurrentA"
              type="text"
              inputmode="decimal"
              autocomplete="off"
              class="h-8 w-24 rounded border border-zinc-300 bg-zinc-50 px-2 text-right font-mono-num text-zinc-900 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
              @focus="rememberValidValue"
              @beforeinput="guardBeforeInput($event, 10, 2)"
              @input="applyRowNum($event, 10, 2, (v) => (row.cutoffCurrentA = v))"
              @blur="row.cutoffCurrentA = formatFinalNumber($event, 0, 10, 2)"
            />
          </div>
          <div class="space-y-1">
            <label class="text-[11px] text-zinc-500">关断时间</label>
            <div class="flex gap-1">
              <input
                :value="row.cutoffTimeValue"
                type="text"
                inputmode="numeric"
                autocomplete="off"
                class="h-8 w-16 rounded border border-zinc-300 bg-zinc-50 px-2 text-right font-mono-num text-zinc-900 focus:border-zinc-900 focus:bg-white focus:outline-none dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-100"
                @focus="rememberValidValue"
                @beforeinput="guardBeforeInput($event, row.cutoffTimeUnit === 'hours' ? 99 : 60, 0)"
                @input="
                  applyRowNum(
                    $event,
                    row.cutoffTimeUnit === 'hours' ? 99 : 60,
                    0,
                    (v) => (row.cutoffTimeValue = v)
                  )
                "
                @blur="
                  row.cutoffTimeValue = formatFinalNumber(
                    $event,
                    0,
                    row.cutoffTimeUnit === 'hours' ? 99 : 60,
                    0
                  )
                "
              />
              <select
                v-model="row.cutoffTimeUnit"
                class="h-8 rounded border border-zinc-300 bg-zinc-50 px-1.5 text-xs text-zinc-800 dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-200"
                @change="
                  row.cutoffTimeValue = Math.min(
                    row.cutoffTimeValue,
                    row.cutoffTimeUnit === 'hours' ? 99 : 60
                  )
                "
              >
                <option value="seconds">秒</option>
                <option value="minutes">分</option>
                <option value="hours">时</option>
              </select>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>
