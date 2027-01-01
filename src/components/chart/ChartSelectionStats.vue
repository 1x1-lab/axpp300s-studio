<script setup lang="ts">
import { ChevronDown, X } from "lucide-vue-next";
import { fmtOhm } from "../../utils/format";
import type { SelectionStats } from "./chartTypes";

const props = defineProps<{
  stats: SelectionStats | null;
  collapsed: boolean;
}>();

const emit = defineEmits<{
  (e: "update:collapsed", val: boolean): void;
  (e: "close"): void;
}>();
</script>

<template>
  <Transition name="stats-fade">
    <div
      v-if="props.stats"
      class="absolute top-8 left-1/2 z-20 w-[min(640px,calc(100%-132px))] -translate-x-1/2 overflow-hidden rounded-lg border border-zinc-200/95 bg-white/95 shadow-lg backdrop-blur-md dark:border-zinc-700/90 dark:bg-[#14171f]/95"
    >
      <div
        class="flex h-7 items-center justify-between gap-2 px-3 text-[11px]"
        :class="{ 'border-b border-zinc-100 dark:border-zinc-800/80': !props.collapsed }"
      >
        <div class="flex min-w-0 items-center gap-2">
          <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-zinc-900 dark:bg-zinc-100" />
          <span class="shrink-0 font-semibold text-zinc-900 dark:text-zinc-100">选区测量</span>
          <span class="truncate font-mono-num text-[10.5px] text-zinc-500 dark:text-zinc-400">
            {{ props.stats.startSec.toFixed(1) }}s – {{ props.stats.endSec.toFixed(1) }}s
          </span>
          <span
            class="inline-flex h-4 shrink-0 items-center gap-1 rounded bg-zinc-900 px-1.5 text-[10px] font-semibold text-white dark:bg-[#232a38] dark:text-zinc-100 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65"
          >
            <span class="leading-none">时长</span>
            <span class="translate-y-[0.5px] font-mono-num leading-none">
              {{ props.stats.durationSec.toFixed(2) }}s
            </span>
          </span>
          <span class="shrink-0 font-mono-num text-[10px] text-zinc-400">
            {{ props.stats.count }} 点
          </span>
        </div>

        <div class="flex shrink-0 items-center gap-0.5">
          <button
            type="button"
            :title="props.collapsed ? '展开统计详情' : '收起统计（保持缩放状态查看曲线）'"
            class="inline-flex h-5 w-5 items-center justify-center rounded text-zinc-400 transition hover:bg-zinc-100 hover:text-zinc-900 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
            @click="emit('update:collapsed', !props.collapsed)"
          >
            <ChevronDown
              class="h-3.5 w-3.5 transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)]"
              :class="props.collapsed ? 'rotate-0' : 'rotate-180'"
            />
          </button>
          <button
            type="button"
            title="关闭选区并返回实时滚动（双击画布也可退出）"
            class="inline-flex h-5 w-5 items-center justify-center rounded text-zinc-400 transition hover:bg-zinc-100 hover:text-zinc-900 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
            @click="emit('close')"
          >
            <X class="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <div class="collapse-wrap" :class="{ 'is-open': !props.collapsed }">
        <div class="collapse-inner">
          <div class="grid grid-cols-5 divide-x divide-zinc-100 dark:divide-zinc-800/80">
            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-zinc-900 dark:bg-zinc-100" />
                <span>平均电压</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-zinc-950 dark:text-zinc-50">
                {{ props.stats.vAvg.toFixed(3) }} V
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                {{ props.stats.vMin.toFixed(2) }}~{{ props.stats.vMax.toFixed(2) }}V
              </div>
            </div>

            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-blue-600 dark:bg-sky-400" />
                <span>平均电流</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-blue-600 dark:text-sky-400">
                {{ props.stats.iAvg.toFixed(3) }} A
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                峰值 {{ props.stats.iMax.toFixed(3) }}A
              </div>
            </div>

            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-amber-600 dark:bg-amber-400" />
                <span>平均功率</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                {{ props.stats.pAvg.toFixed(2) }} W
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                峰值 {{ props.stats.pMax.toFixed(2) }}W
              </div>
            </div>

            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-red-600 dark:bg-red-400" />
                <span>平均阻抗</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-red-600 dark:text-red-400">
                {{ fmtOhm(props.stats.rAvg) }}
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                最低 {{ props.stats.rMin !== null ? fmtOhm(props.stats.rMin) : "---" }}
              </div>
            </div>

            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-emerald-600 dark:bg-emerald-400" />
                <span>区间耗电</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-emerald-600 dark:text-emerald-400">
                {{ props.stats.mah.toFixed(3) }} mAh
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                {{ props.stats.mwh.toFixed(3) }} mWh
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </Transition>
</template>

<style scoped lang="less">
.stats-fade {
  &-enter-active,
  &-leave-active {
    transition:
      opacity 0.18s @ease-mission,
      transform 0.2s @ease-mission;
  }

  &-enter-from,
  &-leave-to {
    opacity: 0;
    transform: translate(-50%, -6px) scale(0.985);
  }
}
</style>
