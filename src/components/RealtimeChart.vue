<script setup lang="ts">
import {
  Camera,
  ChevronDown,
  ChevronUp,
  Download,
  Pause,
  Play,
  RotateCcw,
  Trash2,
  X,
} from "lucide-vue-next";
import uPlot from "uplot";
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import { useControlStore } from "../stores/control";
import { type TelemetryPoint, useTelemetryStore } from "../stores/telemetry";
import HelpTip from "./HelpTip.vue";

const props = defineProps<{
  darkMode: boolean;
}>();

const tel = useTelemetryStore();
const ctrl = useControlStore();

const chartContainer = ref<HTMLDivElement | null>(null);
let plot: uPlot | null = null;
let cursorCanvas: HTMLCanvasElement | null = null;
let resizeObserver: ResizeObserver | null = null;
let isDraggingSelect = false;
let pendingDataRefresh = false;

const windowSec = ref<number>(120); // 0 = 全部
const zoomRange = ref<{ min: number; max: number } | null>(null);
const showV = ref(true);
const showI = ref(true);
const showP = ref(false);
const showR = ref(true);
const showT = ref(false);

const hoveredPoint = ref<TelemetryPoint | null>(null);

const WINDOW_OPTIONS = [
  { label: "30s", val: 30, mono: true },
  { label: "2m", val: 120, mono: true },
  { label: "10m", val: 600, mono: true },
  { label: "全部", val: 0, mono: false },
];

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
  rMin: number | null;
  mah: number;
  mwh: number;
}

const selectionStats = ref<SelectionStats | null>(null);
const statsCollapsed = ref(false);

const visiblePoints = computed<TelemetryPoint[]>(() => {
  const pts = tel.history;
  if (pts.length === 0) return pts;

  // 缩放锁定时保留历史全段（或覆盖选区的切片），防止实时滚动把缩放区域顶空
  if (zoomRange.value) {
    return pts;
  }

  if (windowSec.value === 0) return pts;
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

const readoutPoint = computed<TelemetryPoint | null>(() => {
  if (hoveredPoint.value) return hoveredPoint.value;
  const pts = visiblePoints.value;
  return pts.length > 0 ? pts[pts.length - 1] : null;
});

const channelItems = computed(() => {
  const pt = readoutPoint.value;
  const rText =
    pt == null
      ? "--"
      : pt.resistanceOhm === null
        ? "OPEN"
        : pt.resistanceOhm >= 100
          ? `${pt.resistanceOhm.toFixed(1)}Ω`
          : `${pt.resistanceOhm.toFixed(2)}Ω`;

  return [
    {
      key: "v" as const,
      label: "电压",
      active: showV.value,
      value: pt ? `${pt.voltageV.toFixed(3)}V` : "--",
      dotClass: "bg-zinc-900 dark:bg-zinc-100",
      dashed: false,
      toggle: () => (showV.value = !showV.value),
    },
    {
      key: "i" as const,
      label: "电流",
      active: showI.value,
      value: pt ? `${pt.currentA.toFixed(3)}A` : "--",
      dotClass: "bg-blue-600 dark:bg-sky-400",
      dashed: false,
      toggle: () => (showI.value = !showI.value),
    },
    {
      key: "r" as const,
      label: "阻抗",
      active: showR.value,
      value: rText,
      dotClass: "bg-red-600 dark:bg-red-400",
      dashed: true,
      toggle: () => (showR.value = !showR.value),
    },
    {
      key: "p" as const,
      label: "功率",
      active: showP.value,
      value: pt ? `${pt.powerW.toFixed(2)}W` : "--",
      dotClass: "bg-slate-500 dark:bg-zinc-400",
      dashed: false,
      toggle: () => (showP.value = !showP.value),
    },
    {
      key: "t" as const,
      label: "温度",
      active: showT.value,
      value: pt ? `${pt.tempC.toFixed(1)}℃` : "--",
      dotClass: "bg-emerald-600 dark:bg-emerald-400",
      dashed: false,
      toggle: () => (showT.value = !showT.value),
    },
  ];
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

function computeSelectionStats(minT: number, maxT: number): SelectionStats | null {
  const pts = tel.history.filter((p) => p.tSec >= minT && p.tSec <= maxT);
  if (pts.length < 2) {
    return null;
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
  let rMin = Infinity;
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
      if (pt.resistanceOhm < rMin) rMin = pt.resistanceOhm;
      rCnt++;
    }

    if (k > 0) {
      const dt = Math.max(0, pt.tSec - pts[k - 1].tSec);
      mah += pt.currentA * 1000 * (dt / 3600);
      mwh += pt.powerW * 1000 * (dt / 3600);
    }
  }

  return {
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
    rMin: rCnt > 0 ? rMin : null,
    mah,
    mwh,
  };
}

function computeChartSize() {
  if (!chartContainer.value) return { width: 480, height: 200 };
  const width = Math.max(300, Math.floor(chartContainer.value.clientWidth));
  const height = Math.max(160, Math.floor(chartContainer.value.clientHeight));
  return { width, height };
}

function clearSelectBox(u: uPlot) {
  u.setSelect({ left: 0, top: 0, width: 0, height: 0 }, false);
}

/**
 * 与 uPlot 主画布共享物理像素坐标系绘制悬停圆点。
 * 原生 DOM `.u-cursor-pt` 使用 `Math.ceil(ptTop)` 取整 CSS 像素，在高分屏下会相对
 * `Math.round` + `pxAlign` 绘制的曲线稳定下偏 1~2 物理像素；直接按主画布路径公式
 * 同步渲染圆点可保证在任意 DPI 缩放下与曲线严格垂直/水平居中。
 */
function drawCursorDots(u: uPlot) {
  if (!cursorCanvas) return;
  const mainCan = u.ctx.canvas;
  if (cursorCanvas.width !== mainCan.width || cursorCanvas.height !== mainCan.height) {
    cursorCanvas.width = mainCan.width;
    cursorCanvas.height = mainCan.height;
  }
  const ctx = cursorCanvas.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, cursorCanvas.width, cursorCanvas.height);

  const left = u.cursor.left;
  const idx = u.cursor.idx;
  if (left == null || left < 0 || idx == null || idx < 0) return;

  const xArr = u.data[0];
  if (!xArr || idx >= xArr.length) return;

  const { left: bLeft, top: bTop, width: bWid, height: bHgt } = u.bbox;
  if (bWid <= 0 || bHgt <= 0) return;

  const dpr = uPlot.pxRatio || window.devicePixelRatio || 1;
  const haloColor = props.darkMode ? "#111318" : "#ffffff";
  const innerR = 2.5 * dpr;
  const outerR = 3.75 * dpr;

  ctx.save();
  const pad = Math.ceil(outerR + 1);
  ctx.beginPath();
  ctx.rect(bLeft - pad, bTop - pad, bWid + pad * 2, bHgt + pad * 2);
  ctx.clip();

  for (let si = 1; si < u.series.length; si++) {
    const s = u.series[si];
    if (!s.show || !s.scale) continue;

    const sIdx = u.cursor.idxs?.[si] ?? idx;
    if (sIdx == null || sIdx < 0) continue;

    const ptXVal = xArr[sIdx];
    const yVal = u.data[si]?.[sIdx];
    if (
      ptXVal == null ||
      yVal == null ||
      !Number.isFinite(ptXVal) ||
      !Number.isFinite(yVal)
    ) {
      continue;
    }

    // 精确复现 uPlot drawPath() + linear() 的线宽与 pxAlign 像素对齐偏移
    const lineW = Math.round((s.width ?? 1) * dpr * 1000) / 1000;
    const off = (lineW % 2) / 2;
    const alignOff = Number(s.pxAlign ?? 1) === 1 && off > 0 ? off : 0;

    const canX = Math.round(u.valToPos(ptXVal, "x", true)) + alignOff;
    const canY = Math.round(u.valToPos(yVal, s.scale, true)) + alignOff;

    if (
      canX < bLeft - 1 ||
      canX > bLeft + bWid + 1 ||
      canY < bTop - 1 ||
      canY > bTop + bHgt + 1
    ) {
      continue;
    }

    const strokeStyle =
      typeof s.stroke === "function" ? s.stroke(u, si) : s.stroke;
    const fillColor = typeof strokeStyle === "string" ? strokeStyle : "#18181b";

    // 外圈背景描边 + 内圈实心点，保证与曲线及十字虚线视觉清晰分离且像素级居中
    ctx.beginPath();
    ctx.arc(canX, canY, outerR, 0, Math.PI * 2);
    ctx.fillStyle = haloColor;
    ctx.fill();

    ctx.beginPath();
    ctx.arc(canX, canY, innerR, 0, Math.PI * 2);
    ctx.fillStyle = fillColor;
    ctx.fill();
  }

  ctx.restore();
}

function refreshPlotData() {
  if (!plot) return;
  if (isDraggingSelect) {
    pendingDataRefresh = true;
    return;
  }
  plot.setData(buildDataArrays(), true);
  if (zoomRange.value) {
    plot.setScale("x", { min: zoomRange.value.min, max: zoomRange.value.max });
  }
}

function createPlot() {
  if (!chartContainer.value) return;
  if (plot) {
    plot.destroy();
    plot = null;
  }
  cursorCanvas = null;

  const { width, height } = computeChartSize();
  const isDark = props.darkMode;
  const axisStroke = isDark ? "#71717a" : "#71717a";
  const gridStroke = isDark ? "rgba(255,255,255,0.06)" : "rgba(24,24,27,0.07)";
  const colV = isDark ? "#f4f4f5" : "#18181b";
  const colI = isDark ? "#38bdf8" : "#2563eb";
  const colP = isDark ? "#a1a1aa" : "#64748b";
  const colR = isDark ? "#f87171" : "#dc2626";
  const colT = isDark ? "#34d399" : "#059669";

  const opts: uPlot.Options = {
    width,
    height,
    padding: [10, 8, 6, 6],
    legend: {
      show: false,
    },
    cursor: {
      drag: {
        x: true,
        y: false,
        setScale: false,
        dist: 8,
      },
      points: {
        show: false,
      },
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
        font: '11px "JetBrains Mono", Consolas, monospace',
        size: 28,
        grid: { stroke: gridStroke, width: 1 },
        ticks: { stroke: gridStroke, size: 4 },
        values: (_, ticks) =>
          ticks.map((t) => {
            const span =
              zoomRange.value ? zoomRange.value.max - zoomRange.value.min : windowSec.value || 60;
            return span < 10 ? `${t.toFixed(1)}s` : `${t.toFixed(0)}s`;
          }),
      },
      {
        scale: "v",
        stroke: colV,
        font: '11px "JetBrains Mono", Consolas, monospace',
        grid: { stroke: gridStroke, width: 1 },
        ticks: { stroke: gridStroke, size: 4 },
        size: 54,
        values: (_, ticks) => ticks.map((v) => `${v.toFixed(2)}V`),
      },
      {
        side: 1,
        scale: "i",
        stroke: colI,
        font: '11px "JetBrains Mono", Consolas, monospace',
        grid: { show: false },
        ticks: { stroke: gridStroke, size: 4 },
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
        width: 1.25,
        show: showV.value,
      },
      {
        label: "I",
        scale: "i",
        stroke: colI,
        width: 1.25,
        show: showI.value,
      },
      {
        label: "P",
        scale: "v",
        stroke: colP,
        width: 1,
        show: showP.value,
      },
      {
        label: "R",
        scale: "r",
        stroke: colR,
        width: 1,
        dash: [3.5, 2.5],
        show: showR.value,
      },
      {
        label: "T",
        scale: "r",
        stroke: colT,
        width: 1,
        show: showT.value,
      },
    ],
    hooks: {
      draw: [
        (u) => {
          drawCursorDots(u);
        },
      ],
      setSize: [
        (u) => {
          drawCursorDots(u);
        },
      ],
      setCursor: [
        (u) => {
          const idx = u.cursor.idx;
          const pts = visiblePoints.value;
          if (idx == null || pts.length === 0 || idx < 0 || idx >= pts.length) {
            hoveredPoint.value = null;
          } else {
            hoveredPoint.value = pts[idx];
          }
          drawCursorDots(u);
        },
      ],
      setSelect: [
        (u) => {
          const left = u.select.left;
          const selWidth = u.select.width;
          // 无论是否命中有效点，放手后立即清除残留的选区阴影框
          clearSelectBox(u);

          if (selWidth < 8) return;
          if (tel.history.length < 2) return;

          const rawMin = u.posToVal(left, "x");
          const rawMax = u.posToVal(left + selWidth, "x");
          const minT = Math.min(rawMin, rawMax);
          const maxT = Math.max(rawMin, rawMax);
          if (!Number.isFinite(minT) || !Number.isFinite(maxT) || maxT - minT < 0.05) {
            return;
          }

          const stats = computeSelectionStats(minT, maxT);
          if (!stats) {
            ctrl.notify("框选区间内不足 2 个采样点，已保持当前视图", "warn");
            return;
          }

          zoomRange.value = { min: minT, max: maxT };
          selectionStats.value = stats;
          statsCollapsed.value = false;
          u.setData(buildDataArrays(), true);
          u.setScale("x", { min: minT, max: maxT });
        },
      ],
    },
  };

  plot = new uPlot(opts, buildDataArrays(), chartContainer.value);

  // 在 .u-wrap 顶层挂载与主画布像素完全对齐的悬停圆点覆盖层（位于十字虚线之上，不拦截鼠标事件）
  const wrapEl = plot.root.querySelector<HTMLDivElement>(".u-wrap");
  if (wrapEl) {
    const can = document.createElement("canvas");
    can.width = plot.ctx.canvas.width;
    can.height = plot.ctx.canvas.height;
    can.style.position = "absolute";
    can.style.top = "0";
    can.style.left = "0";
    can.style.width = "100%";
    can.style.height = "100%";
    can.style.pointerEvents = "none";
    can.style.zIndex = "2";
    wrapEl.appendChild(can);
    cursorCanvas = can;
  }

  // 拖拽框选期间挂起高频重绘，防止 10Hz 遥测刷新把正在拉动的选框冲掉
  const overEl = plot.over;
  overEl.addEventListener("mousedown", () => {
    if (tel.history.length < 2) return;
    isDraggingSelect = true;
  });
  overEl.addEventListener("dblclick", () => {
    if (zoomRange.value) {
      resetZoom();
    }
  });
}

function handleWindowMouseUp() {
  if (!isDraggingSelect) return;
  isDraggingSelect = false;
  if (pendingDataRefresh) {
    pendingDataRefresh = false;
    refreshPlotData();
  }
}

function resetZoom() {
  zoomRange.value = null;
  selectionStats.value = null;
  statsCollapsed.value = false;
  if (!plot) return;
  clearSelectBox(plot);
  plot.setData(buildDataArrays(), true);
}

function fmtOhm(val: number | null) {
  if (val === null) return "OPEN";
  return val >= 100 ? `${val.toFixed(1)}Ω` : `${val.toFixed(2)}Ω`;
}

watch(visiblePoints, () => {
  refreshPlotData();
});

watch(windowSec, () => {
  zoomRange.value = null;
  selectionStats.value = null;
  refreshPlotData();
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
  window.addEventListener("mouseup", handleWindowMouseUp);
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
  window.removeEventListener("mouseup", handleWindowMouseUp);
  resizeObserver?.disconnect();
  plot?.destroy();
  plot = null;
  cursorCanvas = null;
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
  const srcCanvas = plot?.ctx.canvas ?? chartContainer.value?.querySelector("canvas");
  if (!srcCanvas) return;
  const out = document.createElement("canvas");
  out.width = srcCanvas.width;
  out.height = srcCanvas.height;
  const ctx = out.getContext("2d");
  if (!ctx) return;
  ctx.fillStyle = props.darkMode ? "#111318" : "#ffffff";
  ctx.fillRect(0, 0, out.width, out.height);
  ctx.drawImage(srcCanvas, 0, 0);
  const a = document.createElement("a");
  a.href = out.toDataURL("image/png");
  a.download = `axpp300s_waveform_${Date.now()}.png`;
  a.click();
  ctrl.notify("波形截图 PNG 已保存", "ok");
}
</script>

<template>
  <div
    class="flex h-full min-h-0 flex-col overflow-hidden rounded-lg border border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]"
  >
    <!-- 顶栏 1：标题状态 + 统一高度 (h-7) 工具控制条 -->
    <div
      class="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-zinc-100 px-3.5 dark:border-zinc-800/80"
    >
      <div class="flex items-center gap-2">
        <div class="h-3.5 w-1 rounded-full bg-zinc-900 dark:bg-zinc-100" />
        <span class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          实时遥测曲线
        </span>
        <HelpTip
          text="在有采样数据的曲线上按住左键横向拖动即可框选缩放并查看区间统计；双击画布或点击「返回实时」可一键恢复滚动。"
        />

        <span
          v-if="zoomRange"
          class="inline-flex h-5 items-center gap-1 rounded border border-zinc-300 bg-zinc-100 px-1.5 font-mono-num text-[10px] font-semibold text-zinc-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200"
        >
          <span class="translate-y-[0.5px] leading-none">ZOOMED</span>
        </span>
        <span
          v-else-if="tel.paused"
          class="inline-flex h-5 items-center gap-1 rounded border border-amber-300/80 bg-amber-50 px-1.5 font-mono-num text-[10px] font-semibold text-amber-700 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-400"
        >
          <span class="translate-y-[0.5px] leading-none">PAUSED</span>
        </span>
        <span
          v-else-if="tel.history.length > 0"
          class="inline-flex h-5 items-center gap-1 rounded border border-emerald-300/70 bg-emerald-50/70 px-1.5 font-mono-num text-[10px] font-semibold text-emerald-700 dark:border-emerald-500/35 dark:bg-emerald-500/10 dark:text-emerald-400"
        >
          <span class="h-1.5 w-1.5 rounded-full bg-emerald-500" />
          <span class="translate-y-[0.5px] leading-none">LIVE</span>
        </span>
      </div>

      <!-- 右侧操作组：全员统一 h-7 高度与 SpaceX 分段风格 -->
      <div class="flex shrink-0 items-center gap-2">
        <!-- 时间窗口分段控件 -->
        <div
          class="inline-flex h-7 items-center gap-0.5 rounded-md border border-zinc-200 bg-zinc-100 px-1 text-[11px] dark:border-zinc-800 dark:bg-[#090a0d]"
        >
          <button
            v-for="opt in WINDOW_OPTIONS"
            :key="opt.val"
            class="inline-flex h-5 items-center justify-center rounded px-2 font-medium transition"
            :class="[
              opt.mono ? 'font-mono-num' : '',
              windowSec === opt.val && !zoomRange
                ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100',
            ]"
            @click="windowSec = opt.val"
          >
            <span>{{ opt.label }}</span>
          </button>
        </div>

        <div class="h-4 w-px bg-zinc-200 dark:bg-zinc-800" />

        <!-- 返回实时（缩放态出现） + 暂停/继续 -->
        <button
          v-if="zoomRange"
          title="退出框选缩放，恢复实时滚动（亦可双击画布）"
          class="inline-flex h-7 items-center gap-1 rounded-md bg-zinc-900 px-2.5 text-[11px] font-medium text-white transition hover:bg-zinc-700 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:hover:border-zinc-400 dark:hover:bg-[#333d52] dark:hover:text-white"
          @click="resetZoom"
        >
          <RotateCcw class="h-3 w-3 shrink-0" />
          <span>返回实时</span>
        </button>

        <button
          class="inline-flex h-7 items-center gap-1 rounded-md border border-zinc-200 bg-white px-2.5 text-[11px] font-medium text-zinc-700 transition hover:border-zinc-400 hover:text-zinc-950 dark:border-zinc-700/90 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-500 dark:hover:text-zinc-100"
          @click="tel.paused = !tel.paused"
        >
          <Play v-if="tel.paused" class="h-3 w-3 shrink-0 text-emerald-600 dark:text-emerald-400" />
          <Pause v-else class="h-3 w-3 shrink-0 text-zinc-500 dark:text-zinc-400" />
          <span>{{ tel.paused ? "继续" : "暂停" }}</span>
        </button>

        <div class="h-4 w-px bg-zinc-200 dark:bg-zinc-800" />

        <!-- 导出与清空组合条 -->
        <div
          class="inline-flex h-7 items-center overflow-hidden rounded-md border border-zinc-200 bg-white dark:border-zinc-700/90 dark:bg-[#14171f]"
        >
          <button
            title="导出 CSV 数据到文档目录"
            class="inline-flex h-full items-center gap-1 px-2 text-[11px] font-medium text-zinc-700 transition hover:bg-zinc-100 hover:text-zinc-950 dark:text-zinc-300 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
            @click="handleExportCsv"
          >
            <Download class="h-3 w-3 shrink-0" />
            <span class="font-mono-num">CSV</span>
          </button>
          <div class="h-3.5 w-px bg-zinc-200 dark:bg-zinc-800" />
          <button
            title="保存波形截图 PNG"
            class="inline-flex h-full w-7 items-center justify-center text-zinc-600 transition hover:bg-zinc-100 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
            @click="handleExportPng"
          >
            <Camera class="h-3.5 w-3.5 shrink-0" />
          </button>
          <div class="h-3.5 w-px bg-zinc-200 dark:bg-zinc-800" />
          <button
            title="清空波形历史"
            class="inline-flex h-full w-7 items-center justify-center text-zinc-500 transition hover:bg-red-50 hover:text-red-600 dark:text-zinc-400 dark:hover:bg-red-500/10 dark:hover:text-red-400"
            @click="
              tel.clearHistory();
              zoomRange = null;
              selectionStats = null;
              hoveredPoint = null;
            "
          >
            <Trash2 class="h-3.5 w-3.5 shrink-0" />
          </button>
        </div>
      </div>
    </div>

    <!-- 顶栏 2：一体化交互图例与光标读数条（点击切曲线，悬停实时读点，取代丑陋的原生底部图例） -->
    <div
      class="flex h-8 shrink-0 items-center justify-between gap-2 border-b border-zinc-100 bg-zinc-50/60 px-3.5 dark:border-zinc-800/70 dark:bg-[#0d0f14]"
    >
      <div class="flex min-w-0 items-center gap-1.5">
        <button
          v-for="ch in channelItems"
          :key="ch.key"
          :title="ch.active ? `点击隐藏${ch.label}曲线` : `点击显示${ch.label}曲线`"
          class="inline-flex h-6 items-center gap-1.5 rounded border px-2 text-[11px] transition"
          :class="
            ch.active
              ? 'border-zinc-200 bg-white text-zinc-800 shadow-[0_1px_1px_rgba(0,0,0,0.02)] hover:border-zinc-400 dark:border-zinc-700/90 dark:bg-[#14171f] dark:text-zinc-100 dark:hover:border-zinc-500'
              : 'border-transparent bg-transparent text-zinc-400 hover:text-zinc-700 dark:text-zinc-500 dark:hover:text-zinc-300'
          "
          @click="ch.toggle()"
        >
          <svg
            v-if="ch.dashed"
            class="h-3 w-3 shrink-0"
            :class="ch.active ? 'text-red-600 dark:text-red-400' : 'text-zinc-400 dark:text-zinc-600'"
            viewBox="0 0 12 12"
            fill="none"
          >
            <line
              x1="1"
              y1="6"
              x2="11"
              y2="6"
              stroke="currentColor"
              stroke-width="2"
              stroke-dasharray="3.5 2.5"
              stroke-linecap="round"
            />
          </svg>
          <span
            v-else
            class="h-2 w-2 shrink-0 rounded-full"
            :class="ch.active ? ch.dotClass : 'bg-zinc-300 dark:bg-zinc-700'"
          />
          <span class="font-medium">{{ ch.label }}</span>
          <span
            class="font-mono-num text-[10.5px] font-semibold"
            :class="ch.active ? 'text-zinc-900 dark:text-zinc-100' : 'text-zinc-400 dark:text-zinc-600'"
          >
            {{ ch.value }}
          </span>
        </button>
      </div>

      <div class="flex min-w-0 shrink items-center gap-2 font-mono-num text-[10.5px] text-zinc-400 dark:text-zinc-500">
        <span v-if="hoveredPoint" class="truncate">
          T+{{ hoveredPoint.tSec.toFixed(2) }}s
        </span>
        <span v-else-if="zoomRange" class="truncate font-sans">
          双击画布重置
        </span>
        <span v-else-if="tel.history.length >= 2" class="truncate font-sans">
          拖拽框选缩放
        </span>
        <span v-else>
          STANDBY
        </span>
      </div>
    </div>

    <!-- uPlot 画布容器（严格固定高度，零抖动） -->
    <div
      ref="chartContainer"
      class="relative min-h-0 flex-1 overflow-hidden"
      :class="
        tel.history.length < 2
          ? '[&_.u-over]:!cursor-default [&_.u-select]:!hidden'
          : '[&_.u-over]:cursor-crosshair'
      "
    >
      <!-- 鼠标框选区间测量浮卡（示波器风格：结构化 5 列指标 + 可折叠，不遮挡波形） -->
      <Transition name="stats-fade">
        <div
          v-if="selectionStats"
          class="absolute top-2.5 left-1/2 z-20 w-[min(640px,calc(100%-124px))] -translate-x-1/2 overflow-hidden rounded-lg border border-zinc-200/95 bg-white/95 shadow-lg backdrop-blur-md dark:border-zinc-700/90 dark:bg-[#14171f]/95"
        >
          <!-- 浮卡标题条 -->
          <div
            class="flex h-7 items-center justify-between gap-2 px-3 text-[11px]"
            :class="{ 'border-b border-zinc-100 dark:border-zinc-800/80': !statsCollapsed }"
          >
            <div class="flex min-w-0 items-center gap-2">
              <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-zinc-900 dark:bg-zinc-100" />
              <span class="shrink-0 font-semibold text-zinc-900 dark:text-zinc-100">选区测量</span>
              <span class="truncate font-mono-num text-[10.5px] text-zinc-500 dark:text-zinc-400">
                {{ selectionStats.startSec.toFixed(1) }}s – {{ selectionStats.endSec.toFixed(1) }}s
              </span>
              <span
                class="inline-flex h-4 shrink-0 items-center gap-1 rounded bg-zinc-900 px-1.5 text-[10px] font-semibold text-white dark:bg-[#232a38] dark:text-zinc-100 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65"
              >
                <span class="leading-none">时长</span>
                <span class="translate-y-[0.5px] font-mono-num leading-none">
                  {{ selectionStats.durationSec.toFixed(2) }}s
                </span>
              </span>
              <span class="shrink-0 font-mono-num text-[10px] text-zinc-400">
                {{ selectionStats.count }} 点
              </span>
            </div>

            <div class="flex shrink-0 items-center gap-0.5">
              <button
                :title="statsCollapsed ? '展开统计详情' : '收起统计（保持缩放状态查看曲线）'"
                class="inline-flex h-5 w-5 items-center justify-center rounded text-zinc-400 transition hover:bg-zinc-100 hover:text-zinc-900 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
                @click="statsCollapsed = !statsCollapsed"
              >
                <ChevronDown v-if="statsCollapsed" class="h-3.5 w-3.5" />
                <ChevronUp v-else class="h-3.5 w-3.5" />
              </button>
              <button
                title="关闭选区并返回实时滚动（双击画布也可退出）"
                class="inline-flex h-5 w-5 items-center justify-center rounded text-zinc-400 transition hover:bg-zinc-100 hover:text-zinc-900 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
                @click="resetZoom"
              >
                <X class="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          <!-- 5 列等宽测量数据网格 -->
          <div
            v-if="!statsCollapsed"
            class="grid grid-cols-5 divide-x divide-zinc-100 dark:divide-zinc-800/80"
          >
            <!-- 电压 -->
            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-zinc-900 dark:bg-zinc-100" />
                <span>平均电压</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-zinc-950 dark:text-zinc-50">
                {{ selectionStats.vAvg.toFixed(3) }} V
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                {{ selectionStats.vMin.toFixed(2) }}~{{ selectionStats.vMax.toFixed(2) }}V
              </div>
            </div>

            <!-- 电流 -->
            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-blue-600 dark:bg-sky-400" />
                <span>平均电流</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-blue-600 dark:text-sky-400">
                {{ selectionStats.iAvg.toFixed(3) }} A
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                峰值 {{ selectionStats.iMax.toFixed(3) }}A
              </div>
            </div>

            <!-- 功率 -->
            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-slate-500 dark:bg-zinc-400" />
                <span>平均功率</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                {{ selectionStats.pAvg.toFixed(2) }} W
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                峰值 {{ selectionStats.pMax.toFixed(2) }}W
              </div>
            </div>

            <!-- 阻抗 -->
            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-red-600 dark:bg-red-400" />
                <span>平均阻抗</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-red-600 dark:text-red-400">
                {{ fmtOhm(selectionStats.rAvg) }}
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                最低 {{ selectionStats.rMin !== null ? fmtOhm(selectionStats.rMin) : "---" }}
              </div>
            </div>

            <!-- 区间耗电 -->
            <div class="px-2.5 py-2">
              <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                <span class="h-1.5 w-1.5 rounded-full bg-emerald-600 dark:bg-emerald-400" />
                <span>区间耗电</span>
              </div>
              <div class="mt-0.5 font-mono-num text-xs font-semibold text-emerald-600 dark:text-emerald-400">
                {{ selectionStats.mah.toFixed(3) }} mAh
              </div>
              <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                {{ selectionStats.mwh.toFixed(3) }} mWh
              </div>
            </div>
          </div>
        </div>
      </Transition>

      <div
        v-if="tel.history.length === 0"
        class="pointer-events-none absolute inset-0 flex items-center justify-center text-xs text-zinc-400 dark:text-zinc-600"
      >
        <span>连接串口或在「设置」中启用模拟电源后开始实时遥测绘图</span>
      </div>
    </div>
  </div>
</template>

<style scoped>
.stats-fade-enter-active,
.stats-fade-leave-active {
  transition: opacity 0.14s ease, transform 0.14s ease;
}
.stats-fade-enter-from,
.stats-fade-leave-to {
  opacity: 0;
  transform: translate(-50%, -4px);
}
</style>
