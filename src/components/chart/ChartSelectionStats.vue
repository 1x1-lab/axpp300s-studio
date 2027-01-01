<script setup lang="ts">
import { useDraggable, useElementSize, useStorage, useWindowSize } from "@vueuse/core";
import { ChevronDown, GripVertical, X } from "lucide-vue-next";
import { computed, nextTick, ref, watch } from "vue";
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

const MARGIN_X = 12;
const MARGIN_TOP = 12;
const MARGIN_BOTTOM = 44; // 避开底部抽屉把手栏
const DEFAULT_WIDTH = 272;
const DEFAULT_EXPANDED_HEIGHT = 204;

const panelRef = ref<HTMLDivElement | null>(null);
const handleRef = ref<HTMLDivElement | null>(null);

const { width: winW, height: winH } = useWindowSize();
const { width: measuredW, height: measuredH } = useElementSize(panelRef);

const savedPos = useStorage<{ x: number; y: number } | null>(
  "axpp300s-selection-hud-pos",
  null,
  undefined,
  {
    serializer: {
      read: (raw) => {
        try {
          const parsed = JSON.parse(raw);
          if (
            parsed &&
            typeof parsed.x === "number" &&
            typeof parsed.y === "number" &&
            Number.isFinite(parsed.x) &&
            Number.isFinite(parsed.y)
          ) {
            return { x: parsed.x, y: parsed.y };
          }
          return null;
        } catch {
          return null;
        }
      },
      write: (val) => JSON.stringify(val),
    },
  }
);

function getPanelSize() {
  const w = measuredW.value > 0 ? measuredW.value : DEFAULT_WIDTH;
  const h = measuredH.value > 0 ? measuredH.value : DEFAULT_EXPANDED_HEIGHT;
  return { w, h };
}

function clampPosition(rawX: number, rawY: number) {
  const { w, h } = getPanelSize();
  const maxX = Math.max(MARGIN_X, winW.value - w - MARGIN_X);
  const maxY = Math.max(MARGIN_TOP, winH.value - h - MARGIN_BOTTOM);
  return {
    x: Math.round(Math.min(maxX, Math.max(MARGIN_X, rawX))),
    y: Math.round(Math.min(maxY, Math.max(MARGIN_TOP, rawY))),
  };
}

function getDefaultCornerPos() {
  const { w, h } = getPanelSize();
  return clampPosition(winW.value - w - 20, winH.value - h - MARGIN_BOTTOM - 6);
}

const { x, y, isDragging } = useDraggable(panelRef, {
  handle: handleRef,
  preventDefault: true,
  initialValue: getDefaultCornerPos(),
  onStart: (_pos, event) => {
    if ((event.target as HTMLElement | null)?.closest("button")) {
      return false;
    }
  },
  onMove: (pos) => {
    const clamped = clampPosition(pos.x, pos.y);
    pos.x = clamped.x;
    pos.y = clamped.y;
  },
  onEnd: (pos) => {
    const clamped = clampPosition(pos.x, pos.y);
    x.value = clamped.x;
    y.value = clamped.y;
    savedPos.value = clamped;
  },
});

function syncPosition() {
  if (!props.stats) return;
  const target = savedPos.value
    ? clampPosition(savedPos.value.x, savedPos.value.y)
    : getDefaultCornerPos();
  x.value = target.x;
  y.value = target.y;
}

function resetPosition() {
  savedPos.value = null;
  const corner = getDefaultCornerPos();
  x.value = corner.x;
  y.value = corner.y;
}

watch(
  () => Boolean(props.stats),
  async (visible) => {
    if (!visible) return;
    await nextTick();
    syncPosition();
  },
  { immediate: true }
);

watch([winW, winH, measuredW, measuredH], () => {
  if (!props.stats || isDragging.value) return;
  if (savedPos.value) {
    const clamped = clampPosition(x.value, y.value);
    x.value = clamped.x;
    y.value = clamped.y;
  } else {
    const corner = getDefaultCornerPos();
    x.value = corner.x;
    y.value = corner.y;
  }
});

const panelStyle = computed(() => ({
  left: `${x.value}px`,
  top: `${y.value}px`,
}));
</script>

<template>
  <Teleport to="body">
    <Transition name="hud-float">
      <div
        v-if="props.stats"
        ref="panelRef"
        :style="panelStyle"
        class="fixed z-30 overflow-hidden rounded-lg border border-zinc-200/95 bg-white/92 shadow-[0_10px_30px_-8px_rgba(0,0,0,0.18)] backdrop-blur-md select-none dark:border-zinc-700/90 dark:bg-[#14171f]/92 dark:shadow-[0_12px_32px_-8px_rgba(0,0,0,0.55)]"
        :class="[
          props.collapsed ? 'w-auto max-w-[360px]' : 'w-[272px]',
          isDragging ? 'ring-1 ring-zinc-900/20 dark:ring-sky-400/35' : '',
        ]"
      >
        <!-- 拖拽标题栏：支持全窗口任意拖动，双击复位右下角 -->
        <div
          ref="handleRef"
          title="按住拖拽浮窗到任意位置（双击复位右下角）"
          class="flex h-7.5 cursor-move items-center justify-between gap-2 px-2.5 text-[11px]"
          :class="{ 'border-b border-zinc-100 dark:border-zinc-800/80': !props.collapsed }"
          @dblclick="resetPosition"
        >
          <div class="flex min-w-0 items-center gap-1.5">
            <GripVertical class="h-3.5 w-3.5 shrink-0 text-zinc-400 dark:text-zinc-500" />
            <span class="shrink-0 font-semibold text-zinc-900 dark:text-zinc-100">选区测量</span>
            <span
              class="inline-flex h-4 shrink-0 items-center rounded bg-zinc-900 px-1.5 font-mono-num text-[10px] font-semibold text-white dark:bg-[#232a38] dark:text-zinc-100 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65"
            >
              {{ props.stats.durationSec.toFixed(2) }}s
            </span>
            <span
              v-if="props.collapsed"
              class="truncate font-mono-num text-[10.5px] text-zinc-500 dark:text-zinc-400"
            >
              {{ props.stats.vAvg.toFixed(2) }}V · {{ props.stats.iAvg.toFixed(3) }}A
            </span>
          </div>

          <div class="flex shrink-0 items-center gap-0.5">
            <button
              type="button"
              :title="props.collapsed ? '展开测量详情' : '收起为迷你胶囊'"
              class="inline-flex h-5 w-5 items-center justify-center rounded text-zinc-400 transition hover:bg-zinc-100 hover:text-zinc-900 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
              @click="emit('update:collapsed', !props.collapsed)"
            >
              <ChevronDown
                class="h-3.5 w-3.5 transition-transform duration-150"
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

        <!-- 紧凑竖排仪表读数表（展开态仅 272px 宽） -->
        <div v-if="!props.collapsed" class="px-2.5 py-2">
          <div
            class="mb-1.5 flex items-center justify-between text-[10px] text-zinc-400 dark:text-zinc-500"
          >
            <span class="font-mono-num">
              {{ props.stats.startSec.toFixed(1) }}s – {{ props.stats.endSec.toFixed(1) }}s ·
              {{ props.stats.count }} 点
            </span>
            <span>拖动标题可移位</span>
          </div>

          <div class="divide-y divide-zinc-100 dark:divide-zinc-800/75">
            <div class="flex items-center justify-between gap-2 py-1">
              <span class="flex items-center gap-1.5 text-[11px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-zinc-900 dark:bg-zinc-100" />
                <span>电压</span>
              </span>
              <div class="flex items-baseline gap-2 font-mono-num">
                <span class="text-xs font-semibold text-zinc-950 dark:text-zinc-50">
                  {{ props.stats.vAvg.toFixed(3) }}V
                </span>
                <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
                  {{ props.stats.vMin.toFixed(2) }}~{{ props.stats.vMax.toFixed(2) }}
                </span>
              </div>
            </div>

            <div class="flex items-center justify-between gap-2 py-1">
              <span class="flex items-center gap-1.5 text-[11px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-blue-600 dark:bg-sky-400" />
                <span>电流</span>
              </span>
              <div class="flex items-baseline gap-2 font-mono-num">
                <span class="text-xs font-semibold text-blue-600 dark:text-sky-400">
                  {{ props.stats.iAvg.toFixed(3) }}A
                </span>
                <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
                  峰 {{ props.stats.iMax.toFixed(3) }}A
                </span>
              </div>
            </div>

            <div class="flex items-center justify-between gap-2 py-1">
              <span class="flex items-center gap-1.5 text-[11px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-amber-600 dark:bg-amber-400" />
                <span>功率</span>
              </span>
              <div class="flex items-baseline gap-2 font-mono-num">
                <span class="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                  {{ props.stats.pAvg.toFixed(2) }}W
                </span>
                <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
                  峰 {{ props.stats.pMax.toFixed(2) }}W
                </span>
              </div>
            </div>

            <div class="flex items-center justify-between gap-2 py-1">
              <span class="flex items-center gap-1.5 text-[11px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-red-600 dark:bg-red-400" />
                <span>阻抗</span>
              </span>
              <div class="flex items-baseline gap-2 font-mono-num">
                <span class="text-xs font-semibold text-red-600 dark:text-red-400">
                  {{ fmtOhm(props.stats.rAvg) }}
                </span>
                <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
                  低 {{ props.stats.rMin !== null ? fmtOhm(props.stats.rMin) : "---" }}
                </span>
              </div>
            </div>

            <div class="flex items-center justify-between gap-2 pt-1">
              <span class="flex items-center gap-1.5 text-[11px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-emerald-600 dark:bg-emerald-400" />
                <span>耗电</span>
              </span>
              <div class="flex items-baseline gap-2 font-mono-num">
                <span class="text-xs font-semibold text-emerald-600 dark:text-emerald-400">
                  {{ props.stats.mah.toFixed(3) }}mAh
                </span>
                <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
                  {{ props.stats.mwh.toFixed(3) }}mWh
                </span>
              </div>
            </div>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped lang="less">
.hud-float {
  &-enter-active,
  &-leave-active {
    transition:
      opacity 0.16s @ease-mission,
      transform 0.18s @ease-mission;
  }

  &-enter-from,
  &-leave-to {
    opacity: 0;
    transform: translateY(6px) scale(0.97);
  }
}
</style>
