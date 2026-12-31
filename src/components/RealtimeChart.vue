<script setup lang="ts">
import {
  Camera,
  Download,
  Pause,
  Play,
  RotateCcw,
  Trash2,
} from "lucide-vue-next";
import uPlot from "uplot";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import HelpTip from "./HelpTip.vue";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import { useControlStore } from "../stores/control";
import { useTelemetryStore } from "../stores/telemetry";

const props = defineProps<{
  darkMode: boolean;
}>();

const tel = useTelemetryStore();
const ctrl = useControlStore();

const chartContainer = ref<HTMLDivElement | null>(null);
let plot: uPlot | null = null;
let resizeObserver: ResizeObserver | null = null;

const windowSec = ref<number>(120); // 0 = 全部
const zoomRange = ref<{ min: number; max: number } | null>(null);
const showV = ref(true);
const showI = ref(true);
const showP = ref(false);
const showR = ref(true);
const showT = ref(false);

interface SelectionStats {
  startSec: number;
  endSec: number;
  durationSec: number;
  count: number;
  vAvg: number;
  vMin: number;
  vMax: number;
  iAvg: number;
  iMin: number;
  iMax: number;
  pAvg: number;
  pMax: number;
  rAvg: number | null;
  mah: number;
  mwh: number;
}

const selectionStats = ref<SelectionStats | null>(null);

const visiblePoints = computed(() => {
  const pts = tel.history;
  if (pts.length === 0 || windowSec.value === 0) return pts;
  const maxT = pts[pts.length - 1].tSec;
  const minT = maxT - windowSec.value;
  let lo = 0;
  let hi = pts.length;
  while (lo < hi) {
    const mid = (lo + hi) >>> 1;
    if (pts[mid].tSec < minT) lo = mid + 1;
    else hi = mid;
  }
  return pts.slice(lo);
});

function buildDataArrays(): uPlot.AlignedData {
  const pts = visiblePoints.value;
  if (pts.length === 0) {
    return [[0], [null], [null], [null], [null], [null]];
  }
  const t = new Array<number>(pts.length);
  const v = new Array<number | null>(pts.length);
  const i = new Array<number | null>(pts.length);
  const p = new Array<number | null>(pts.length);
  const r = new Array<number | null>(pts.length);
  const temp = new Array<number | null>(pts.length);

  for (let idx = 0; idx < pts.length; idx++) {
    const pt = pts[idx];
    t[idx] = pt.tSec;
    v[idx] = pt.voltageV;
    i[idx] = pt.currentA;
    p[idx] = pt.powerW;
    // 阻抗上限裁到 200Ω，防止开路跳变撑爆纵轴，便于观察短路低阻变化
    r[idx] = pt.resistanceOhm !== null ? Math.min(pt.resistanceOhm, 200) : null;
    temp[idx] = pt.tempC;
  }
  return [t, v, i, p, r, temp];
}

function computeSelectionStats(minT: number, maxT: number) {
  const pts = visiblePoints.value.filter((p) => p.tSec >= minT && p.tSec <= maxT);
  if (pts.length < 2) {
    selectionStats.value = null;
    return;
  }
  let vSum = 0;
  let vMin = Infinity;
  let vMax = -Infinity;
  let iSum = 0;
  let iMin = Infinity;
  let iMax = -Infinity;
  let pSum = 0;
  let pMax = -Infinity;
  let rSum = 0;
  let rCnt = 0;
  let mah = 0;
  let mwh = 0;

  for (let k = 0; k < pts.length; k++) {
    const pt = pts[k];
    vSum += pt.voltageV;
    if (pt.voltageV < vMin) vMin = pt.voltageV;
    if (pt.voltageV > vMax) vMax = pt.voltageV;

    iSum += pt.currentA;
    if (pt.currentA < iMin) iMin = pt.currentA;
    if (pt.currentA > iMax) iMax = pt.currentA;

    pSum += pt.powerW;
    if (pt.powerW > pMax) pMax = pt.powerW;

    if (pt.resistanceOhm !== null) {
      rSum += pt.resistanceOhm;
      rCnt++;
    }

    if (k > 0) {
      const dt = Math.max(0, pt.tSec - pts[k - 1].tSec);
      mah += pt.currentA * 1000 * (dt / 3600);
      mwh += pt.powerW * 1000 * (dt / 3600);
    }
  }

  selectionStats.value = {
    startSec: pts[0].tSec,
    endSec: pts[pts.length - 1].tSec,
    durationSec: pts[pts.length - 1].tSec - pts[0].tSec,
    count: pts.length,
    vAvg: vSum / pts.length,
    vMin,
    vMax,
    iAvg: iSum / pts.length,
    iMin,
    iMax,
    pAvg: pSum / pts.length,
    pMax,
    rAvg: rCnt > 0 ? rSum / rCnt : null,
    mah,
    mwh,
  };
}

function computeChartSize() {
  if (!chartContainer.value) return { width: 480, height: 200 };
  const width = Math.max(300, Math.floor(chartContainer.value.clientWidth));
  // 预留固定单行图例高度（28px），杜绝图例数值变化引发高度回弹
  const height = Math.max(150, Math.floor(chartContainer.value.clientHeight - 28));
  return { width, height };
}

function createPlot() {
  if (!chartContainer.value) return;
  if (plot) {
    plot.destroy();
    plot = null;
  }

  const { width, height } = computeChartSize();
  const isDark = props.darkMode;
  const axisStroke = isDark ? "#71717a" : "#71717a";
  const gridStroke = isDark ? "rgba(255,255,255,0.06)" : "rgba(24,24,27,0.08)";
  // SpaceX 遥测曲线配色：主电压黑白高对比 + 电流遥测蓝 + 阻抗警示红
  const colV = isDark ? "#f4f4f5" : "#18181b";
  const colI = isDark ? "#38bdf8" : "#2563eb";
  const colP = isDark ? "#a1a1aa" : "#64748b";
  const colR = isDark ? "#f87171" : "#dc2626";
  const colT = isDark ? "#34d399" : "#059669";

  const opts: uPlot.Options = {
    width,
    height,
    cursor: {
      drag: { x: true, y: false, uni: 10 },
    },
    scales: {
      x: {
        time: false,
        range: (_u, dataMin, dataMax) => {
          if (zoomRange.value) {
            return [zoomRange.value.min, zoomRange.value.max];
          }
          if (windowSec.value === 0) {
            const lo = Number.isFinite(dataMin) ? Math.min(dataMin, 0) : 0;
            const hi = Number.isFinite(dataMax) ? Math.max(dataMax, 10) : 10;
            return [lo, hi];
          }
          // 固定时间窗：未满窗时 [0, windowSec] 从左向右绘，满窗后平滑滚动 [max-windowSec, max]
          const hi = Number.isFinite(dataMax) ? Math.max(dataMax, windowSec.value) : windowSec.value;
          return [hi - windowSec.value, hi];
        },
      },
      v: {
        range: (_u, _min, dataMax) => {
          const raw = Number.isFinite(dataMax) ? dataMax : 0;
          const top = Math.max(5, Math.ceil(raw * 1.15 * 2) / 2);
          return [0, top];
        },
      },
      i: {
        range: (_u, _min, dataMax) => {
          const raw = Number.isFinite(dataMax) ? dataMax : 0;
          const top = Math.max(0.5, Math.ceil(raw * 1.15 * 10) / 10);
          return [0, top];
        },
      },
      r: {
        range: (_u, _min, dataMax) => {
          const raw = Number.isFinite(dataMax) ? dataMax : 0;
          const top = Math.max(10, Math.ceil(raw * 1.15));
          return [0, top];
        },
      },
    },
    axes: [
      {
        stroke: axisStroke,
        grid: { stroke: gridStroke, width: 1 },
        values: (_, ticks) => ticks.map((t) => `${t.toFixed(0)}s`),
      },
      {
        scale: "v",
        stroke: colV,
        grid: { stroke: gridStroke, width: 1 },
        size: 54,
        values: (_, ticks) => ticks.map((v) => `${v.toFixed(2)}V`),
      },
      {
        side: 1,
        scale: "i",
        stroke: colI,
        grid: { show: false },
        size: 54,
        values: (_, ticks) => ticks.map((i) => `${i.toFixed(2)}A`),
      },
    ],
    series: [
      { label: "时间" },
      {
        label: "V",
        scale: "v",
        stroke: colV,
        width: 2,
        show: showV.value,
        value: (_, val) => (val == null ? "--" : `${val.toFixed(3)}V`),
      },
      {
        label: "I",
        scale: "i",
        stroke: colI,
        width: 2,
        show: showI.value,
        value: (_, val) => (val == null ? "--" : `${val.toFixed(3)}A`),
      },
      {
        label: "P",
        scale: "v",
        stroke: colP,
        width: 1.5,
        show: showP.value,
        value: (_, val) => (val == null ? "--" : `${val.toFixed(2)}W`),
      },
      {
        label: "R",
        scale: "r",
        stroke: colR,
        width: 1.6,
        dash: [4, 3],
        show: showR.value,
        value: (_, val) => (val == null ? "OPEN" : `${val.toFixed(2)}Ω`),
      },
      {
        label: "T",
        scale: "r",
        stroke: colT,
        width: 1.4,
        show: showT.value,
        value: (_, val) => (val == null ? "--" : `${val.toFixed(1)}℃`),
      },
    ],
    hooks: {
      setSelect: [
        (u) => {
          const left = u.select.left;
          const selWidth = u.select.width;
          if (selWidth > 4) {
            const minT = u.posToVal(left, "x");
            const maxT = u.posToVal(left + selWidth, "x");
            zoomRange.value = { min: minT, max: maxT };
            computeSelectionStats(minT, maxT);
            u.setScale("x", { min: minT, max: maxT });
          }
        },
      ],
    },
  };

  plot = new uPlot(opts, buildDataArrays(), chartContainer.value);
}

function resetZoom() {
  zoomRange.value = null;
  selectionStats.value = null;
  if (!plot) return;
  plot.setData(buildDataArrays(), true);
}

watch(visiblePoints, () => {
  if (!plot) return;
  plot.setData(buildDataArrays(), true);
});

watch(windowSec, () => {
  zoomRange.value = null;
  selectionStats.value = null;
  if (plot) {
    plot.setData(buildDataArrays(), true);
  }
});

watch([showV, showI, showP, showR, showT], () => {
  if (!plot) return;
  plot.setSeries(1, { show: showV.value });
  plot.setSeries(2, { show: showI.value });
  plot.setSeries(3, { show: showP.value });
  plot.setSeries(4, { show: showR.value });
  plot.setSeries(5, { show: showT.value });
});

watch(
  () => props.darkMode,
  () => {
    createPlot();
  }
);

onMounted(() => {
  createPlot();
  if (chartContainer.value) {
    let lastW = 0;
    let lastH = 0;
    resizeObserver = new ResizeObserver(() => {
      if (!plot || !chartContainer.value) return;
      const { width, height } = computeChartSize();
      if (Math.abs(width - lastW) > 1 || Math.abs(height - lastH) > 1) {
        lastW = width;
        lastH = height;
        plot.setSize({ width, height });
      }
    });
    resizeObserver.observe(chartContainer.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
  plot?.destroy();
});

async function handleExportCsv() {
  if (tel.history.length === 0) {
    ctrl.notify("暂无采样数据可导出", "warn");
    return;
  }
  const csv = tel.buildCsv();
  try {
    if (isTauriEnv()) {
      const savedPath = await tauriApi.exportCsvLog(csv, "axpp300s_trace");
      ctrl.notify(`CSV 已导出至: ${savedPath}`, "ok");
    } else {
      const blob = new Blob(["\uFEFF" + csv], { type: "text/csv;charset=utf-8;" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `axpp300s_trace_${Date.now()}.csv`;
      a.click();
      URL.revokeObjectURL(url);
      ctrl.notify("CSV 已下载", "ok");
    }
  } catch (e) {
    ctrl.notify(String(e), "error");
  }
}

function handleExportPng() {
  const canvas = chartContainer.value?.querySelector("canvas");
  if (!canvas) return;
  const a = document.createElement("a");
  a.href = canvas.toDataURL("image/png");
  a.download = `axpp300s_waveform_${Date.now()}.png`;
  a.click();
  ctrl.notify("波形截图 PNG 已保存", "ok");
}
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col overflow-hidden rounded-lg border border-zinc-200 bg-white p-3.5 dark:border-zinc-800/90 dark:bg-[#111318]"
  >
    <!-- 波形工具栏 -->
    <div class="mb-2 flex flex-wrap items-center justify-between gap-2">
      <div class="flex flex-wrap items-center gap-1.5">
        <div class="flex items-center gap-1 pr-1">
          <span class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
            实时遥测曲线
          </span>
          <HelpTip
            text="按住鼠标左键在曲线上横向拖动，可框选缩放并悬浮统计该区间的电压/电流/功率均值、峰谷、平均阻抗与消耗电量。"
          />
        </div>

        <button
          class="flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] font-medium transition"
          :class="
            showV
              ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-200 dark:bg-zinc-200 dark:text-zinc-950'
              : 'border-zinc-200 bg-zinc-50 text-zinc-400 dark:border-zinc-800 dark:bg-transparent dark:text-zinc-500'
          "
          @click="showV = !showV"
        >
          电压 V
        </button>
        <button
          class="flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] font-medium transition"
          :class="
            showI
              ? 'border-blue-600/40 bg-blue-50 text-blue-700 dark:border-sky-400/50 dark:bg-sky-500/15 dark:text-sky-300'
              : 'border-zinc-200 bg-zinc-50 text-zinc-400 dark:border-zinc-800 dark:bg-transparent dark:text-zinc-500'
          "
          @click="showI = !showI"
        >
          电流 A
        </button>
        <button
          class="flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] font-medium transition"
          :class="
            showR
              ? 'border-red-300 bg-red-50 text-red-700 dark:border-red-500/50 dark:bg-red-500/15 dark:text-red-400'
              : 'border-zinc-200 bg-zinc-50 text-zinc-400 dark:border-zinc-800 dark:bg-transparent dark:text-zinc-500'
          "
          @click="showR = !showR"
        >
          阻抗 Ω
        </button>
        <button
          class="flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] font-medium transition"
          :class="
            showP
              ? 'border-zinc-400 bg-zinc-100 text-zinc-800 dark:border-zinc-600 dark:bg-zinc-800 dark:text-zinc-200'
              : 'border-zinc-200 bg-zinc-50 text-zinc-400 dark:border-zinc-800 dark:bg-transparent dark:text-zinc-500'
          "
          @click="showP = !showP"
        >
          功率 W
        </button>
        <button
          class="flex items-center gap-1 rounded border px-2 py-0.5 text-[11px] font-medium transition"
          :class="
            showT
              ? 'border-emerald-300 bg-emerald-50 text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-500/10 dark:text-emerald-400'
              : 'border-zinc-200 bg-zinc-50 text-zinc-400 dark:border-zinc-800 dark:bg-transparent dark:text-zinc-500'
          "
          @click="showT = !showT"
        >
          温度 ℃
        </button>
      </div>

      <div class="flex flex-wrap items-center gap-1.5">
        <div
          class="flex overflow-hidden rounded-md border border-zinc-300 text-[11px] dark:border-zinc-700"
        >
          <button
            v-for="opt in [
              { label: '30s', val: 30 },
              { label: '2m', val: 120 },
              { label: '10m', val: 600 },
              { label: '全部', val: 0 },
            ]"
            :key="opt.val"
            class="px-2 py-1 font-mono-num font-medium transition"
            :class="
              windowSec === opt.val
                ? 'bg-zinc-900 text-white dark:bg-zinc-100 dark:text-zinc-950'
                : 'bg-white text-zinc-600 hover:bg-zinc-100 dark:bg-[#0d0f14] dark:text-zinc-400 dark:hover:bg-zinc-800'
            "
            @click="windowSec = opt.val"
          >
            {{ opt.label }}
          </button>
        </div>

        <button
          class="flex h-7 items-center gap-1 rounded-md border border-zinc-300 bg-white px-2 text-xs text-zinc-700 hover:border-zinc-500 dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-500"
          @click="tel.paused = !tel.paused"
        >
          <Play v-if="tel.paused" class="h-3 w-3 text-emerald-600 dark:text-emerald-400" />
          <Pause v-else class="h-3 w-3 text-zinc-600 dark:text-zinc-300" />
          <span>{{ tel.paused ? "继续" : "暂停" }}</span>
        </button>

        <button
          v-if="selectionStats"
          class="flex h-7 items-center gap-1 rounded-md border border-zinc-900 bg-zinc-900 px-2 text-xs text-white dark:border-zinc-200 dark:bg-zinc-200 dark:text-zinc-950"
          @click="resetZoom"
        >
          <RotateCcw class="h-3 w-3" />
          <span>重置缩放</span>
        </button>

        <button
          title="清空波形历史"
          class="flex h-7 w-7 items-center justify-center rounded-md border border-zinc-300 bg-white text-zinc-500 hover:border-red-500 hover:text-red-600 dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-400 dark:hover:text-red-400"
          @click="
            tel.clearHistory();
            zoomRange = null;
            selectionStats = null;
          "
        >
          <Trash2 class="h-3.5 w-3.5" />
        </button>

        <button
          title="导出 CSV 数据到文档目录"
          class="flex h-7 items-center gap-1 rounded-md border border-zinc-300 bg-white px-2 text-xs text-zinc-700 hover:border-zinc-500 dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-300"
          @click="handleExportCsv"
        >
          <Download class="h-3 w-3" />
          <span>CSV</span>
        </button>

        <button
          title="保存波形截图 PNG"
          class="flex h-7 w-7 items-center justify-center rounded-md border border-zinc-300 bg-white text-zinc-600 hover:border-zinc-500 dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-300"
          @click="handleExportPng"
        >
          <Camera class="h-3.5 w-3.5" />
        </button>
      </div>
    </div>

    <!-- uPlot 画布容器（严格固定高度，不随图例或框选浮层变化） -->
    <div ref="chartContainer" class="relative min-h-0 flex-1 overflow-hidden">
      <!-- 鼠标框选区间统计：极简半透明悬浮条 -->
      <div
        v-if="selectionStats"
        class="absolute top-1.5 right-14 left-14 z-20 flex flex-wrap items-center justify-between gap-2 rounded-md border border-zinc-300 bg-white/95 px-3 py-1.5 font-mono-num text-[11px] text-zinc-700 shadow-md backdrop-blur-md dark:border-zinc-700 dark:bg-[#111318]/95 dark:text-zinc-200"
      >
        <div class="flex flex-wrap items-center gap-3">
          <span class="font-sans font-semibold text-zinc-950 dark:text-white">
            选区 {{ selectionStats.durationSec.toFixed(2) }}s
          </span>
          <span>
            V {{ selectionStats.vAvg.toFixed(3) }}V ({{ selectionStats.vMin.toFixed(2) }}~{{
              selectionStats.vMax.toFixed(2)
            }})
          </span>
          <span class="text-blue-600 dark:text-sky-400">
            I {{ selectionStats.iAvg.toFixed(3) }}A ({{ selectionStats.iMin.toFixed(2) }}~{{
              selectionStats.iMax.toFixed(2)
            }})
          </span>
          <span>
            P {{ selectionStats.pAvg.toFixed(2) }}W (峰 {{ selectionStats.pMax.toFixed(2) }}W)
          </span>
          <span class="text-red-600 dark:text-red-400">
            R {{ selectionStats.rAvg !== null ? selectionStats.rAvg.toFixed(2) + "Ω" : "OPEN" }}
          </span>
          <span class="text-emerald-600 dark:text-emerald-400">
            {{ selectionStats.mah.toFixed(3) }}mAh / {{ selectionStats.mwh.toFixed(3) }}mWh
          </span>
        </div>
        <button
          class="font-sans text-zinc-500 underline hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-white"
          @click="resetZoom"
        >
          清除
        </button>
      </div>

      <div
        v-if="tel.history.length === 0"
        class="pointer-events-none absolute inset-0 flex items-center justify-center text-xs text-zinc-400 dark:text-zinc-600"
      >
        <span>连接串口或在「设置」中启用模拟电源后开始实时遥测绘图</span>
      </div>
    </div>
  </div>
</template>
