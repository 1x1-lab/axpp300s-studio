<script setup lang="ts">
import { computed, ref } from "vue";
import { useControlStore } from "../../stores/control";
import { useTelemetryStore } from "../../stores/telemetry";
import { fmtOhm } from "../../utils/format";
import ChartDisplayMenu from "./ChartDisplayMenu.vue";
import { exportStackedWaveformPng, exportTelemetryCsv } from "./chartExport";
import ChartSelectionStats from "./ChartSelectionStats.vue";
import ChartToolbar from "./ChartToolbar.vue";
import ChartTrackHeader from "./ChartTrackHeader.vue";
import type { AuxChannelItem, OverlayChannelItem } from "./chartTypes";
import { useRealtimePlotEngine } from "./useRealtimePlotEngine";

const props = defineProps<{
  darkMode: boolean;
}>();

const tel = useTelemetryStore();
const ctrl = useControlStore();

const primaryContainer = ref<HTMLDivElement | null>(null);
const currentContainer = ref<HTMLDivElement | null>(null);
const auxContainer = ref<HTMLDivElement | null>(null);
const toolbarRef = ref<InstanceType<typeof ChartToolbar> | null>(null);
const displayMenuOpen = ref(false);

const {
  windowSec,
  yScaleMode,
  trackLayout,
  showV,
  showI,
  showAuxTrack,
  auxChannel,
  zoomRange,
  hoveredPoint,
  readoutPoint,
  hoveredTimeLabel,
  selectionStats,
  statsCollapsed,
  resetZoom,
  clearChartHistory,
  getActiveCanvases,
} = useRealtimePlotEngine(
  { primaryContainer, currentContainer, auxContainer },
  () => props.darkMode
);

const displaySummaryText = computed(() => {
  const layoutText = trackLayout.value === "split" ? "分轨" : "叠图";
  const yText = yScaleMode.value === "zero" ? "0基线" : "紧贴波动";
  const auxText = showAuxTrack.value ? "副轨开" : "副轨关";
  return `显示设置：${layoutText} · ${yText} · ${auxText}`;
});

const voltageReadout = computed(() =>
  readoutPoint.value ? `${readoutPoint.value.voltageV.toFixed(3)}V` : "--"
);
const currentReadout = computed(() =>
  readoutPoint.value ? `${readoutPoint.value.currentA.toFixed(3)}A` : "--"
);

const overlayMainChannelItems = computed<OverlayChannelItem[]>(() => [
  {
    key: "v",
    label: "电压",
    axisHint: "左轴",
    active: showV.value,
    value: voltageReadout.value,
    dotClass: "bg-zinc-900 dark:bg-zinc-100",
    toggle: () => (showV.value = !showV.value),
  },
  {
    key: "i",
    label: "电流",
    axisHint: "右轴",
    active: showI.value,
    value: currentReadout.value,
    dotClass: "bg-blue-600 dark:bg-sky-400",
    toggle: () => (showI.value = !showI.value),
  },
]);

const auxChannelItems = computed<AuxChannelItem[]>(() => {
  const pt = readoutPoint.value;
  return [
    {
      key: "r",
      label: "阻抗",
      unit: "Ω",
      value: pt ? fmtOhm(pt.resistanceOhm) : "--",
      dotClass: "bg-red-600 dark:bg-red-400",
    },
    {
      key: "p",
      label: "功率",
      unit: "W",
      value: pt ? `${pt.powerW.toFixed(2)}W` : "--",
      dotClass: "bg-amber-600 dark:bg-amber-400",
    },
    {
      key: "t",
      label: "温度",
      unit: "℃",
      value: pt ? `${pt.tempC.toFixed(1)}℃` : "--",
      dotClass: "bg-emerald-600 dark:bg-emerald-400",
    },
  ];
});

const primaryRightMeta = computed(() => {
  if (hoveredPoint.value) {
    return { text: hoveredTimeLabel.value, mono: true, active: true };
  }
  if (zoomRange.value) {
    return { text: "双击画布重置", mono: false, active: false };
  }
  if (tel.history.length >= 2) {
    return { text: "拖拽框选缩放", mono: false, active: false };
  }
  return { text: "VOUT · V", mono: true, active: false };
});

const auxUnitTag = computed(() =>
  auxChannel.value === "r" ? "R_EQ · Ω" : auxChannel.value === "p" ? "POUT · W" : "TEMP · ℃"
);

const canvasCursorClass = computed(() =>
  tel.history.length < 2
    ? "[&_.u-over]:!cursor-default [&_.u-select]:!hidden"
    : "[&_.u-over]:cursor-crosshair"
);

async function handleExportCsv() {
  if (tel.history.length === 0) {
    ctrl.notify("暂无采样数据可导出", "warn");
    return;
  }
  await exportTelemetryCsv(tel.buildCsv(), ctrl.notify);
}

function handleExportPng() {
  exportStackedWaveformPng(getActiveCanvases(), props.darkMode, ctrl.notify);
}
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col overflow-hidden rounded-lg border border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]"
  >
    <ChartToolbar
      ref="toolbarRef"
      :window-sec="windowSec"
      :zoomed="Boolean(zoomRange)"
      :paused="tel.paused"
      :has-data="tel.history.length > 0"
      :display-menu-open="displayMenuOpen"
      :display-summary-text="displaySummaryText"
      @update:window-sec="(v) => (windowSec = v)"
      @toggle-display-menu="displayMenuOpen = !displayMenuOpen"
      @reset-zoom="resetZoom"
      @toggle-pause="tel.paused = !tel.paused"
      @export-csv="handleExportCsv"
      @export-png="handleExportPng"
      @clear="clearChartHistory"
    />

    <!-- 主体波形区（多轨同步共享时间轴与纵向十字光标） -->
    <div class="relative flex min-h-0 flex-1 flex-col overflow-hidden">

      <!-- 轨 1：分轨时为「电压 V 独立轨」；叠图时为「电压+电流主轨」 -->
      <div
        class="flex min-h-0 flex-col overflow-hidden"
        :class="
          trackLayout === 'split'
            ? showAuxTrack
              ? 'flex-[36]'
              : 'flex-1'
            : showAuxTrack
              ? 'flex-[58]'
              : 'flex-1'
        "
      >
        <ChartTrackHeader
          v-if="trackLayout === 'split'"
          channel-tag="CH1"
          single-label="输出电压"
          :single-value="voltageReadout"
          single-dot-class="bg-zinc-900 dark:bg-zinc-100"
          :right-text="primaryRightMeta.text"
          :right-mono="primaryRightMeta.mono"
          :right-active="primaryRightMeta.active"
        />
        <ChartTrackHeader
          v-else
          channel-tag="CH1"
          :overlay-items="overlayMainChannelItems"
          :right-text="primaryRightMeta.text"
          :right-mono="primaryRightMeta.mono"
          :right-active="primaryRightMeta.active"
        />

        <div
          ref="primaryContainer"
          class="relative min-h-0 flex-1 overflow-hidden"
          :class="canvasCursorClass"
        >
          <div
            v-if="tel.history.length === 0 && trackLayout === 'overlay'"
            class="pointer-events-none absolute inset-0 flex items-center justify-center text-xs text-zinc-400 dark:text-zinc-600"
          >
            <span>连接串口或在「设置」中启用模拟电源后开始实时遥测绘图</span>
          </div>
        </div>
      </div>

      <!-- 轨 2（仅分轨模式）：电流 I 独立轨 -->
      <div
        v-if="trackLayout === 'split'"
        class="flex min-h-0 flex-col overflow-hidden border-t border-zinc-200 dark:border-zinc-800/90"
        :class="showAuxTrack ? 'flex-[36]' : 'flex-1'"
      >
        <ChartTrackHeader
          channel-tag="CH2"
          single-label="输出电流"
          :single-value="currentReadout"
          single-dot-class="bg-blue-600 dark:bg-sky-400"
          single-value-class="text-blue-600 dark:text-sky-400"
          right-text="IOUT · A"
        />

        <div
          ref="currentContainer"
          class="relative min-h-0 flex-1 overflow-hidden"
          :class="canvasCursorClass"
        >
          <div
            v-if="tel.history.length === 0"
            class="pointer-events-none absolute inset-0 flex items-center justify-center text-xs text-zinc-400 dark:text-zinc-600"
          >
            <span>连接串口或在「设置」中启用模拟电源后开始实时遥测绘图</span>
          </div>
        </div>
      </div>

      <!-- 底部副轨：阻抗 / 功率 / 温度独立实轴 -->
      <div
        v-if="showAuxTrack"
        class="aux-track-in flex min-h-0 flex-col overflow-hidden border-t border-zinc-200 dark:border-zinc-800/90"
        :class="trackLayout === 'split' ? 'flex-[28]' : 'flex-[42]'"
      >
        <ChartTrackHeader
          :channel-tag="trackLayout === 'split' ? 'CH3' : 'CH2'"
          :aux-items="auxChannelItems"
          :active-aux="auxChannel"
          :right-text="auxUnitTag"
          @select-aux="(ch) => (auxChannel = ch)"
        />

        <div
          ref="auxContainer"
          class="relative min-h-0 flex-1 overflow-hidden"
          :class="canvasCursorClass"
        />
      </div>
    </div>

    <ChartDisplayMenu
      :open="displayMenuOpen"
      :anchor-el="toolbarRef?.displayBtnRef ?? null"
      :track-layout="trackLayout"
      :y-scale-mode="yScaleMode"
      :show-aux-track="showAuxTrack"
      :aux-channel="auxChannel"
      :aux-channel-items="auxChannelItems"
      @close="displayMenuOpen = false"
      @update:track-layout="(v) => (trackLayout = v)"
      @update:y-scale-mode="(v) => (yScaleMode = v)"
      @update:show-aux-track="(v) => (showAuxTrack = v)"
      @update:aux-channel="(v) => (auxChannel = v)"
    />

    <!-- 选区测量独立可拖拽浮窗（不占用、不压缩主波形布局） -->
    <ChartSelectionStats
      :stats="selectionStats"
      :collapsed="statsCollapsed"
      @update:collapsed="(v) => (statsCollapsed = v)"
      @close="resetZoom"
    />
  </div>
</template>

<style scoped lang="less">
@keyframes aux-track-reveal {
  from {
    opacity: 0;
  }
  to {
    opacity: 1;
  }
}

.aux-track-in {
  animation: aux-track-reveal 0.16s ease-out;
}
</style>
