<script setup lang="ts">
import {
  Camera,
  Download,
  Pause,
  Play,
  RotateCcw,
  SlidersHorizontal,
  Trash2,
} from "lucide-vue-next";
import { ref } from "vue";
import type { ChartWindowSec } from "../../types/power";
import { HelpTip, UiButton, UiSegmented } from "../ui";
import { WINDOW_OPTIONS } from "./chartTypes";

const props = defineProps<{
  windowSec: ChartWindowSec;
  zoomed: boolean;
  paused: boolean;
  hasData: boolean;
  displayMenuOpen: boolean;
  displaySummaryText: string;
}>();

const emit = defineEmits<{
  (e: "update:windowSec", val: ChartWindowSec): void;
  (e: "toggle-display-menu"): void;
  (e: "reset-zoom"): void;
  (e: "toggle-pause"): void;
  (e: "export-csv"): void;
  (e: "export-png"): void;
  (e: "clear"): void;
}>();

const displayBtnRef = ref<HTMLButtonElement | null>(null);

defineExpose({ displayBtnRef });
</script>

<template>
  <div
    class="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-zinc-100 px-3.5 dark:border-zinc-800/80"
  >
    <!-- 左侧标题 + 状态徽标 -->
    <div class="flex min-w-0 items-center gap-2">
      <div class="h-3.5 w-1 shrink-0 rounded-full bg-zinc-900 dark:bg-zinc-100" />
      <span class="shrink-0 text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
        实时遥测曲线
      </span>
      <HelpTip
        text="默认「分轨」模式将电压、电流与副通道（阻抗/功率/温度）物理隔离在独立联动轨道中，彻底避免电流电压重叠遮挡；也可一键切「叠图」同屏对比，且支持 0基线 / 紧贴波动 缩放与框选测量。"
      />

      <span
        v-if="props.zoomed"
        class="inline-flex h-5 shrink-0 items-center gap-1 rounded border border-zinc-300 bg-zinc-100 px-1.5 font-mono-num text-[10px] font-semibold text-zinc-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200"
      >
        <span class="translate-y-[0.5px] leading-none">ZOOMED</span>
      </span>
      <span
        v-else-if="props.paused"
        class="inline-flex h-5 shrink-0 items-center gap-1 rounded border border-amber-300/80 bg-amber-50 px-1.5 font-mono-num text-[10px] font-semibold text-amber-700 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-400"
      >
        <span class="translate-y-[0.5px] leading-none">PAUSED</span>
      </span>
      <span
        v-else-if="props.hasData"
        class="inline-flex h-5 shrink-0 items-center gap-1 rounded border border-emerald-300/70 bg-emerald-50/70 px-1.5 font-mono-num text-[10px] font-semibold text-emerald-700 dark:border-emerald-500/35 dark:bg-emerald-500/10 dark:text-emerald-400"
      >
        <span class="h-1.5 w-1.5 rounded-full bg-emerald-500" />
        <span class="translate-y-[0.5px] leading-none">LIVE</span>
      </span>
    </div>

    <!-- 右侧操作组 -->
    <div class="flex shrink-0 items-center gap-1.5">
      <UiSegmented
        :model-value="props.windowSec"
        :options="WINDOW_OPTIONS"
        size="sm"
        :active-disabled="props.zoomed"
        @update:model-value="(v) => emit('update:windowSec', v as ChartWindowSec)"
      />

      <button
        ref="displayBtnRef"
        type="button"
        :title="props.displaySummaryText"
        :aria-expanded="props.displayMenuOpen"
        class="inline-flex h-7 items-center gap-1 rounded-md border px-2 text-[11px] font-medium transition"
        :class="
          props.displayMenuOpen
            ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#232a38] dark:text-zinc-50'
            : 'border-zinc-200 bg-white text-zinc-700 hover:border-zinc-400 hover:bg-zinc-50 hover:text-zinc-950 dark:border-zinc-700/90 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-500 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100'
        "
        @click="emit('toggle-display-menu')"
      >
        <SlidersHorizontal class="h-3 w-3 shrink-0" />
        <span>显示</span>
      </button>

      <div class="h-4 w-px bg-zinc-200 dark:bg-zinc-800" />

      <Transition name="inline-pop">
        <UiButton
          v-if="props.zoomed"
          variant="primary"
          size="sm"
          title="退出框选缩放，恢复实时滚动（亦可双击画布）"
          @click="emit('reset-zoom')"
        >
          <RotateCcw class="h-3 w-3 shrink-0" />
          <span>返回实时</span>
        </UiButton>
      </Transition>

      <UiButton variant="subtle" size="sm" @click="emit('toggle-pause')">
        <Play v-if="props.paused" class="h-3 w-3 shrink-0 text-emerald-600 dark:text-emerald-400" />
        <Pause v-else class="h-3 w-3 shrink-0 text-zinc-500 dark:text-zinc-400" />
        <span>{{ props.paused ? "继续" : "暂停" }}</span>
      </UiButton>

      <div class="h-4 w-px bg-zinc-200 dark:bg-zinc-800" />

      <!-- 导出与清空组合条 -->
      <div
        class="inline-flex h-7 items-center overflow-hidden rounded-md border border-zinc-200 bg-white dark:border-zinc-700/90 dark:bg-[#14171f]"
      >
        <button
          type="button"
          title="导出 CSV 数据到文档目录"
          class="inline-flex h-full items-center gap-1 px-2 text-[11px] font-medium text-zinc-700 transition hover:bg-zinc-100 hover:text-zinc-950 dark:text-zinc-300 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
          @click="emit('export-csv')"
        >
          <Download class="h-3 w-3 shrink-0" />
          <span class="font-mono-num">CSV</span>
        </button>
        <div class="h-3.5 w-px bg-zinc-200 dark:bg-zinc-800" />
        <button
          type="button"
          title="保存波形截图 PNG（包含全部活动轨道拼接）"
          class="inline-flex h-full w-7 items-center justify-center text-zinc-600 transition hover:bg-zinc-100 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
          @click="emit('export-png')"
        >
          <Camera class="h-3.5 w-3.5 shrink-0" />
        </button>
        <div class="h-3.5 w-px bg-zinc-200 dark:bg-zinc-800" />
        <button
          type="button"
          title="清空波形历史"
          class="inline-flex h-full w-7 items-center justify-center text-zinc-500 transition hover:bg-red-50 hover:text-red-600 dark:text-zinc-400 dark:hover:bg-red-500/10 dark:hover:text-red-400"
          @click="emit('clear')"
        >
          <Trash2 class="h-3.5 w-3.5 shrink-0" />
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped lang="less">
.inline-pop {
  &-enter-active,
  &-leave-active {
    transition:
      opacity 0.16s @ease-mission,
      transform 0.18s @ease-mission;
  }

  &-enter-from,
  &-leave-to {
    opacity: 0;
    transform: scale(0.92);
  }
}
</style>
