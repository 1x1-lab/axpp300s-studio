<script setup lang="ts">
import { BookmarkPlus, Trash2, Zap } from "lucide-vue-next";
import { ref } from "vue";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import type { LocalPreset } from "../../types/power";
import { HelpTip, UiButton, UiCard, UiNumberInput } from "../ui";

const conn = useConnectionStore();
const ctrl = useControlStore();

const adding = ref(false);
const form = ref({
  name: "新板卡上电",
  tag: "限流",
  voltageV: 3.3,
  currentA: 0.2,
  ovpV: 3.6,
  ocpA: 0.5,
});

async function handleAdd() {
  if (!form.value.name.trim()) return;
  const item: LocalPreset = {
    id: `preset-${Date.now()}`,
    name: form.value.name.trim(),
    tag: form.value.tag.trim() || "自定义",
    voltage_mv: Math.round(form.value.voltageV * 1000),
    current_ma: Math.round(form.value.currentA * 1000),
    ovp_mv: Math.round(form.value.ovpV * 1000),
    ocp_ma: Math.round(form.value.ocpA * 1000),
  };
  await ctrl.savePresets([...ctrl.presets, item]);
  adding.value = false;
}

async function handleDelete(id: string) {
  await ctrl.savePresets(ctrl.presets.filter((p) => p.id !== id));
}
</script>

<template>
  <UiCard padding="sm">
    <div class="mb-2 flex items-center justify-between">
      <div class="flex items-center gap-1.5">
        <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          安全上电预设库
        </h3>
        <HelpTip
          text="本地离线存储，点击「应用」时按 OVP → OCP → ISET → VSET 安全顺序下发，且不会自动打开输出，确认无误后再手动上电。"
        />
      </div>
      <UiButton variant="secondary" size="xs" @click="adding = !adding">
        <BookmarkPlus class="h-3 w-3" />
        <span>{{ adding ? "取消" : "新增" }}</span>
      </UiButton>
    </div>

    <!-- 新增表单（平滑展开/收起） -->
    <div class="collapse-wrap" :class="{ 'is-open': adding }">
      <div class="collapse-inner">
        <div
          class="mb-2.5 grid grid-cols-2 gap-1.5 rounded-md border border-zinc-300 bg-zinc-50 p-2 text-xs dark:border-zinc-700 dark:bg-[#0d0f14]"
        >
          <input
            v-model="form.name"
            placeholder="名称，如 ESP32 3.3V"
            class="h-7 rounded border border-zinc-300 bg-white px-2 text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
          />
          <input
            v-model="form.tag"
            placeholder="标签，如 限流/烧机"
            class="h-7 rounded border border-zinc-300 bg-white px-2 text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
          />
          <div class="flex items-center justify-between gap-1">
            <span class="font-mono-num text-[10px] text-zinc-500">VSET</span>
            <UiNumberInput
              :model-value="form.voltageV"
              :min="0"
              :max="30"
              :decimals="2"
              width-class="w-[74px]"
              @update:model-value="(v) => (form.voltageV = Number(v))"
            />
          </div>
          <div class="flex items-center justify-between gap-1">
            <span class="font-mono-num text-[10px] text-zinc-500">ISET</span>
            <UiNumberInput
              :model-value="form.currentA"
              :min="0"
              :max="10.1"
              :decimals="2"
              width-class="w-[74px]"
              @update:model-value="(v) => (form.currentA = Number(v))"
            />
          </div>
          <div class="flex items-center justify-between gap-1">
            <span class="font-mono-num text-[10px] text-zinc-500">OVP</span>
            <UiNumberInput
              :model-value="form.ovpV"
              :min="0"
              :max="30.5"
              :decimals="2"
              width-class="w-[74px]"
              @update:model-value="(v) => (form.ovpV = Number(v))"
            />
          </div>
          <div class="flex items-center justify-between gap-1">
            <span class="font-mono-num text-[10px] text-zinc-500">OCP</span>
            <UiNumberInput
              :model-value="form.ocpA"
              :min="0"
              :max="10.5"
              :decimals="2"
              width-class="w-[74px]"
              @update:model-value="(v) => (form.ocpA = Number(v))"
            />
          </div>
          <div class="col-span-2 flex justify-end pt-0.5">
            <UiButton variant="primary" size="sm" @click="handleAdd">
              <span>保存预设</span>
            </UiButton>
          </div>
        </div>
      </div>
    </div>

    <!-- 预设子卡片列表 -->
    <div
      v-if="ctrl.presets.length === 0"
      class="rounded-md border border-dashed border-zinc-200 py-4 text-center text-[11px] text-zinc-400 dark:border-zinc-800 dark:text-zinc-500"
    >
      暂无预设，点击右上角「新增」添加
    </div>

    <TransitionGroup v-else name="list-fade" tag="div" class="space-y-1.5">
      <div
        v-for="p in ctrl.presets"
        :key="p.id"
        class="group flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/60 px-2.5 py-1.5 transition hover:border-zinc-400 hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:hover:border-zinc-600 dark:hover:bg-[#14171f]"
      >
        <div class="min-w-0 flex-1">
          <div class="flex items-center gap-1.5">
            <span
              class="truncate text-[11.5px] font-medium text-zinc-900 dark:text-zinc-100"
              :title="p.name"
            >
              {{ p.name }}
            </span>
            <span
              class="shrink-0 rounded px-1 py-0.5 text-[9.5px] leading-none font-medium"
              :class="
                p.tag === '烧机'
                  ? 'bg-red-50 text-red-600 dark:bg-red-500/15 dark:text-red-400'
                  : p.tag === '限流'
                    ? 'bg-amber-50 text-amber-700 dark:bg-amber-500/15 dark:text-amber-400'
                    : 'bg-zinc-200/80 text-zinc-600 dark:bg-zinc-800 dark:text-zinc-400'
              "
            >
              {{ p.tag }}
            </span>
          </div>

          <div class="mt-0.5 flex items-center gap-2 font-mono-num text-[11px] leading-tight">
            <span>
              <span class="font-semibold text-zinc-950 dark:text-zinc-100">
                {{ (p.voltage_mv / 1000).toFixed(2) }}V
              </span>
              <span class="mx-0.5 text-zinc-300 dark:text-zinc-700">/</span>
              <span class="font-semibold text-blue-600 dark:text-sky-400">
                {{ (p.current_ma / 1000).toFixed(2) }}A
              </span>
            </span>
            <span class="truncate text-[10px] text-zinc-400 dark:text-zinc-500">
              OVP {{ (p.ovp_mv / 1000).toFixed(1) }}V
            </span>
          </div>
        </div>

        <div class="flex shrink-0 items-center gap-1">
          <button
            type="button"
            title="删除预设"
            class="inline-flex h-6 w-6 items-center justify-center rounded text-zinc-400 opacity-0 transition group-hover:opacity-100 hover:bg-red-50 hover:text-red-500 dark:hover:bg-red-500/10 dark:hover:text-red-400"
            @click.stop="handleDelete(p.id)"
          >
            <Trash2 class="h-3 w-3" />
          </button>
          <button
            type="button"
            :disabled="!conn.status.connected || ctrl.busy"
            class="inline-flex h-6 shrink-0 items-center justify-center gap-0.5 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 transition enabled:hover:border-zinc-900 enabled:hover:bg-zinc-900 enabled:hover:text-white active:scale-95 disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#283040] dark:enabled:hover:text-white"
            @click="ctrl.applyPreset(p)"
          >
            <Zap class="h-2.5 w-2.5 shrink-0" />
            <span>应用</span>
          </button>
        </div>
      </div>
    </TransitionGroup>
  </UiCard>
</template>
