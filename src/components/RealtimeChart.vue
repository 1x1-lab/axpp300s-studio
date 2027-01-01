<script setup lang="ts">
import {
  Camera,
  ChevronDown,
  Download,
  Pause,
  Play,
  RotateCcw,
  SlidersHorizontal,
  Trash2,
  X,
} from "lucide-vue-next";
import { storeToRefs } from "pinia";
import uPlot from "uplot";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import { useChartDisplayStore } from "../stores/chartDisplay";
import { useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import { type TelemetryPoint, useTelemetryStore } from "../stores/telemetry";
import type { ChartAuxChannel, ChartWindowSec } from "../types/power";
import HelpTip from "./HelpTip.vue";

const props = defineProps<{
  darkMode: boolean;
}>();

const conn = useConnectionStore();
const tel = useTelemetryStore();
const ctrl = useControlStore();
const chartDisplay = useChartDisplayStore();

type AuxChannel = ChartAuxChannel;

const SYNC_KEY = "axpp300s-multi-track";
const Y_AXIS_SIZE = 58;

const primaryContainer = ref<HTMLDivElement | null>(null); // split: V 轨; overlay: V+I 叠加轨
const currentContainer = ref<HTMLDivElement | null>(null); // split 专属: I 独立轨
const auxContainer = ref<HTMLDivElement | null>(null); // 副通道轨: R / P / T

let plotPrimary: uPlot | null = null;
let plotCurrent: uPlot | null = null;
let plotAux: uPlot | null = null;

let cursorCanvasPrimary: HTMLCanvasElement | null = null;
let cursorCanvasCurrent: HTMLCanvasElement | null = null;
let cursorCanvasAux: HTMLCanvasElement | null = null;

let resizeObserverPrimary: ResizeObserver | null = null;
let resizeObserverCurrent: ResizeObserver | null = null;
let resizeObserverAux: ResizeObserver | null = null;

let isDraggingSelect = false;
let pendingDataRefresh = false;
let handlingSelect = false;

// 60fps 平滑滚屏引擎状态（非响应式纯数值，零 Vue 响应式开销）
let displayOriginT = 0; // 当前画布右缘 (x = 0) 对应的绝对时间戳 tSec
let lastPacketWallMs = 0;
let lastRafWallMs = 0;
let rafId: number | null = null;
let singlePaintRafId: number | null = null;

// 复用数据缓冲区，避免每帧分配 6 个临时数组触发 GC 掉帧
const bufX: number[] = [0];
const bufV: (number | null)[] = [null];
const bufI: (number | null)[] = [null];
const bufAux: (number | null)[] = [null];
let renderedPoints: TelemetryPoint[] = [];

const { windowSec, yScaleMode, trackLayout, showV, showI, showAuxTrack, auxChannel } =
  storeToRefs(chartDisplay);
const zoomRange = ref<{ min: number; max: number } | null>(null);

// 紧凑型显示设置浮层（收纳 分轨/叠图、0基线/紧贴波动、副轨开关）
const displayMenuOpen = ref(false);
const displayBtnRef = ref<HTMLButtonElement | null>(null);
const displayMenuRef = ref<HTMLDivElement | null>(null);
const displayMenuPos = ref({ top: "0px", left: "0px" });

const displaySummaryText = computed(() => {
  const layoutText = trackLayout.value === "split" ? "分轨" : "叠图";
  const yText = yScaleMode.value === "zero" ? "0基线" : "紧贴波动";
  const auxText = showAuxTrack.value ? "副轨开" : "副轨关";
  return `显示设置：${layoutText} · ${yText} · ${auxText}`;
});

async function updateDisplayMenuPos() {
  await nextTick();
  const btn = displayBtnRef.value;
  if (!btn) return;
  const rect = btn.getBoundingClientRect();
  const menuW = displayMenuRef.value?.offsetWidth || 236;
  const menuH = displayMenuRef.value?.offsetHeight || 196;
  const pad = 10;

  let left = rect.right - menuW;
  if (left < pad) left = pad;
  if (left + menuW > window.innerWidth - pad) {
    left = Math.max(pad, window.innerWidth - menuW - pad);
  }

  let top = rect.bottom + 6;
  if (top + menuH > window.innerHeight - pad) {
    top = Math.max(pad, rect.top - menuH - 6);
  }

  displayMenuPos.value = {
    top: `${Math.round(top)}px`,
    left: `${Math.round(left)}px`,
  };
}

function toggleDisplayMenu() {
  displayMenuOpen.value = !displayMenuOpen.value;
  if (displayMenuOpen.value) {
    void updateDisplayMenuPos();
  }
}

function handleDocumentMouseDown(e: MouseEvent) {
  if (!displayMenuOpen.value) return;
  const target = e.target as Node | null;
  if (
    target &&
    (displayBtnRef.value?.contains(target) || displayMenuRef.value?.contains(target))
  ) {
    return;
  }
  displayMenuOpen.value = false;
}

function handleDisplayMenuResize() {
  if (displayMenuOpen.value) {
    void updateDisplayMenuPos();
  }
}

const hoveredPoint = ref<TelemetryPoint | null>(null);
const hoveredCursorXVal = ref<number | null>(null);

const WINDOW_OPTIONS: Array<{ label: string; val: ChartWindowSec; mono: boolean }> = [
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

function isRelativeRollingMode(): boolean {
  return !zoomRange.value && windowSec.value > 0;
}

const latestPoint = computed<TelemetryPoint | null>(() => {
  void tel.historyVersion;
  const pts = tel.history;
  return pts.length > 0 ? pts[pts.length - 1] : null;
});

const readoutPoint = computed<TelemetryPoint | null>(() => {
  return hoveredPoint.value ?? latestPoint.value;
});

function fmtOhm(val: number | null) {
  if (val === null) return "OPEN";
  return val >= 100 ? `${val.toFixed(1)}Ω` : `${val.toFixed(2)}Ω`;
}

const voltageReadout = computed(() =>
  readoutPoint.value ? `${readoutPoint.value.voltageV.toFixed(3)}V` : "--"
);

const currentReadout = computed(() =>
  readoutPoint.value ? `${readoutPoint.value.currentA.toFixed(3)}A` : "--"
);

const overlayMainChannelItems = computed(() => [
  {
    key: "v" as const,
    label: "电压",
    axisHint: "左轴",
    active: showV.value,
    value: voltageReadout.value,
    dotClass: "bg-zinc-900 dark:bg-zinc-100",
    toggle: () => (showV.value = !showV.value),
  },
  {
    key: "i" as const,
    label: "电流",
    axisHint: "右轴",
    active: showI.value,
    value: currentReadout.value,
    dotClass: "bg-blue-600 dark:bg-sky-400",
    toggle: () => (showI.value = !showI.value),
  },
]);

const auxChannelItems = computed(() => {
  const pt = readoutPoint.value;
  return [
    {
      key: "r" as AuxChannel,
      label: "阻抗",
      unit: "Ω",
      value: pt ? fmtOhm(pt.resistanceOhm) : "--",
      dotClass: "bg-red-600 dark:bg-red-400",
    },
    {
      key: "p" as AuxChannel,
      label: "功率",
      unit: "W",
      value: pt ? `${pt.powerW.toFixed(2)}W` : "--",
      dotClass: "bg-amber-600 dark:bg-amber-400",
    },
    {
      key: "t" as AuxChannel,
      label: "温度",
      unit: "℃",
      value: pt ? `${pt.tempC.toFixed(1)}℃` : "--",
      dotClass: "bg-emerald-600 dark:bg-emerald-400",
    },
  ];
});

const hoveredTimeLabel = computed(() => {
  const pt = hoveredPoint.value;
  if (!pt) return "";
  const cursorX = hoveredCursorXVal.value;
  if (isRelativeRollingMode()) {
    const delta = cursorX !== null ? cursorX : pt.tSec - displayOriginT;
    return Math.abs(delta) < 0.05 ? "0s (NOW)" : `${delta.toFixed(1)}s`;
  }
  const absT = cursorX !== null ? cursorX : pt.tSec;
  return `T+${absT.toFixed(2)}s`;
});

/**
 * 将当前视窗数据写入复用数组（零额外对象分配），滚动模式下转为相对时间 `tSec - originT`，
 * 使 X 轴刻度与垂直网格线保持 100% 静止、仅曲线以 60fps 平滑向左流动。
 */
function populateFrameBuffers(originT: number) {
  const all = tel.history;
  const ch = auxChannel.value;

  if (all.length === 0) {
    bufX.length = 1;
    bufV.length = 1;
    bufI.length = 1;
    bufAux.length = 1;
    bufX[0] = 0;
    bufV[0] = null;
    bufI[0] = null;
    bufAux[0] = null;
    renderedPoints = [];
    return;
  }

  const relative = isRelativeRollingMode();
  let startIdx = 0;
  let endIdx = all.length - 1;

  if (relative) {
    // 左右各多带 1 个边界点，保证折线严密贴紧画布最左/最右边缘不出现缺口
    const minT = originT - windowSec.value;
    let lo = 0;
    let hi = all.length;
    while (lo < hi) {
      const mid = (lo + hi) >>> 1;
      if (all[mid].tSec < minT) lo = mid + 1;
      else hi = mid;
    }
    startIdx = Math.max(0, lo - 1);

    let rLo = startIdx;
    let rHi = all.length;
    while (rLo < rHi) {
      const mid = (rLo + rHi) >>> 1;
      if (all[mid].tSec <= originT) rLo = mid + 1;
      else rHi = mid;
    }
    endIdx = Math.min(all.length - 1, rLo);
  }

  const count = Math.max(0, endIdx - startIdx + 1);
  if (count === 0) {
    bufX.length = 1;
    bufV.length = 1;
    bufI.length = 1;
    bufAux.length = 1;
    bufX[0] = 0;
    bufV[0] = null;
    bufI[0] = null;
    bufAux[0] = null;
    renderedPoints = [];
    return;
  }

  bufX.length = count;
  bufV.length = count;
  bufI.length = count;
  bufAux.length = count;
  renderedPoints.length = count;

  for (let k = 0; k < count; k++) {
    const pt = all[startIdx + k];
    renderedPoints[k] = pt;
    bufX[k] = relative ? pt.tSec - originT : pt.tSec;
    bufV[k] = pt.voltageV;
    bufI[k] = pt.currentA;
    if (ch === "r") {
      bufAux[k] = pt.resistanceOhm !== null ? Math.min(pt.resistanceOhm, 200) : null;
    } else if (ch === "p") {
      bufAux[k] = pt.powerW;
    } else {
      bufAux[k] = pt.tempC;
    }
  }
}

function getPrimaryAlignedData(): uPlot.AlignedData {
  return trackLayout.value === "split" ? [bufX, bufV] : [bufX, bufV, bufI];
}

function getCurrentAlignedData(): uPlot.AlignedData {
  return [bufX, bufI];
}

function getAuxAlignedData(): uPlot.AlignedData {
  return [bufX, bufAux];
}

function computeSelectionStats(minT: number, maxT: number): SelectionStats | null {
  const pts = tel.history.filter((p) => p.tSec >= minT && p.tSec <= maxT);
  if (pts.length < 2) return null;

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

function niceCeil(val: number, minFloor: number): number {
  const target = Math.max(val, minFloor);
  if (!Number.isFinite(target) || target <= 0) return minFloor;
  const exp = Math.floor(Math.log10(target));
  const base = Math.pow(10, exp);
  const norm = target / base;
  let nice: number;
  if (norm <= 1) nice = 1;
  else if (norm <= 1.2) nice = 1.2;
  else if (norm <= 1.5) nice = 1.5;
  else if (norm <= 2) nice = 2;
  else if (norm <= 2.5) nice = 2.5;
  else if (norm <= 3) nice = 3;
  else if (norm <= 4) nice = 4;
  else if (norm <= 5) nice = 5;
  else if (norm <= 6) nice = 6;
  else if (norm <= 8) nice = 8;
  else nice = 10;
  return Number((nice * base).toPrecision(6));
}

function calcAdaptiveRange(
  dataMin: number,
  dataMax: number,
  opts: {
    idleRange: [number, number];
    zeroMinFloor: number;
    tightMinHalfSpan: number;
    headroom?: number;
    /** 叠图紧贴波动时可轻微上下错位（upper / lower），防止两条稳态直线完全重合 */
    tightBias?: "center" | "upper" | "lower";
  }
): [number, number] {
  const hasData = Number.isFinite(dataMin) && Number.isFinite(dataMax);
  if (!hasData) return opts.idleRange;

  const headroom = opts.headroom ?? 1.18;
  if (yScaleMode.value === "zero") {
    const hi = niceCeil(Math.max(0, dataMax) * headroom, opts.zeroMinFloor);
    return [0, hi];
  }

  const span = Math.max(0, dataMax - dataMin);
  const basePad = Math.max(span * 0.25, opts.tightMinHalfSpan);
  const bias = opts.tightBias ?? "center";
  const lowerPad = bias === "upper" ? basePad * 1.65 : bias === "lower" ? basePad * 0.65 : basePad;
  const upperPad = bias === "upper" ? basePad * 0.65 : bias === "lower" ? basePad * 1.65 : basePad;

  const lo = Math.max(0, dataMin - lowerPad);
  const hi = dataMax + upperPad;
  if (hi - lo < opts.tightMinHalfSpan) {
    return [lo, lo + opts.tightMinHalfSpan * 2];
  }
  return [lo, hi];
}

function computeXRange(): [number, number] {
  if (zoomRange.value) {
    return [zoomRange.value.min, zoomRange.value.max];
  }
  if (windowSec.value > 0) {
    // 固定相对刻度 [-windowSec, 0]，X 轴刻度与竖线网格彻底静止不抖动
    return [-windowSec.value, 0];
  }
  const all = tel.history;
  if (all.length === 0) return [0, 10];
  const lo = Math.min(all[0].tSec, 0);
  const hi = Math.max(all[all.length - 1].tSec, lo + 5);
  return [lo, hi];
}

function getRelativeXAxisSpec(u: uPlot): { gridStep: number; labelStep: number } {
  const dpr = uPlot.pxRatio || window.devicePixelRatio || 1;
  const plotWidCss = u.bbox.width > 0 ? u.bbox.width / dpr : 960;
  const narrow = plotWidCss < 640;

  if (windowSec.value === 30) {
    // 1 格 = 1s（30 格加密网格），每 2s 标注主刻度（极窄窗口自动退避至 5s 避免文字重叠）
    return { gridStep: 1, labelStep: narrow ? 5 : 2 };
  }
  if (windowSec.value === 120) {
    // 1 格 = 5s（24 格加密网格），每 10s 标注主刻度
    return { gridStep: 5, labelStep: narrow ? 20 : 10 };
  }
  if (windowSec.value === 600) {
    // 1 格 = 30s（20 格加密网格），每 1m 标注主刻度
    return { gridStep: 30, labelStep: narrow ? 120 : 60 };
  }
  const gridStep = Math.max(1, windowSec.value / 20);
  return { gridStep, labelStep: gridStep * 2 };
}

function computeXAxisSplits(
  u: uPlot,
  _axisIdx: number,
  scaleMin: number,
  scaleMax: number,
  foundIncr: number
): number[] {
  if (isRelativeRollingMode()) {
    const { gridStep } = getRelativeXAxisSpec(u);
    const total = windowSec.value;
    const count = Math.round(total / gridStep);
    const out: number[] = [];
    for (let k = 0; k <= count; k++) {
      const val = k === count ? 0 : -total + k * gridStep;
      out.push(Math.abs(val) < 1e-9 ? 0 : Number(val.toPrecision(10)));
    }
    return out;
  }
  if (!Number.isFinite(foundIncr) || foundIncr <= 0 || !Number.isFinite(scaleMin) || !Number.isFinite(scaleMax)) {
    return [];
  }
  const start = Math.ceil(scaleMin / foundIncr - 1e-9) * foundIncr;
  const out: number[] = [];
  for (let v = start; v <= scaleMax + foundIncr * 1e-6; v += foundIncr) {
    out.push(Math.abs(v) < 1e-9 ? 0 : Number(v.toPrecision(10)));
  }
  return out;
}

function formatXAxisTicks(u: uPlot, ticks: number[]): string[] {
  if (isRelativeRollingMode()) {
    const { labelStep } = getRelativeXAxisSpec(u);
    if (windowSec.value >= 600) {
      return ticks.map((t) => {
        const rounded = Math.round(t);
        if (rounded === 0) return "0s";
        if (Math.abs(rounded) % labelStep !== 0) return "";
        if (rounded % 60 === 0) return `${rounded / 60}m`;
        return `${rounded}s`;
      });
    }
    return ticks.map((t) => {
      const rounded = Math.round(t);
      if (rounded === 0) return "0s";
      if (Math.abs(rounded) % labelStep !== 0) return "";
      return `${rounded}s`;
    });
  }
  const all = tel.history;
  const span = zoomRange.value
    ? zoomRange.value.max - zoomRange.value.min
    : Math.max(1, all.length > 0 ? all[all.length - 1].tSec : 10);
  return ticks.map((t) => (span < 10 ? `${t.toFixed(1)}s` : `${t.toFixed(0)}s`));
}

function formatVoltageTicks(_u: uPlot, ticks: number[]): string[] {
  if (ticks.length < 2) return ticks.map((v) => `${v.toFixed(2)}V`);
  const span = Math.abs(ticks[ticks.length - 1] - ticks[0]);
  const dec = span < 0.5 ? 3 : span < 10 ? 2 : 1;
  return ticks.map((v) => `${v.toFixed(dec)}V`);
}

function formatCurrentTicks(_u: uPlot, ticks: number[]): string[] {
  if (ticks.length === 0) return [];
  const maxVal = Math.max(...ticks.map((v) => Math.abs(v)));
  if (maxVal > 0 && maxVal < 0.25) {
    return ticks.map((v) => `${Math.round(v * 1000)}mA`);
  }
  const span = ticks.length >= 2 ? Math.abs(ticks[ticks.length - 1] - ticks[0]) : maxVal;
  const dec = span < 0.6 ? 3 : 2;
  return ticks.map((v) => `${v.toFixed(dec)}A`);
}

function formatAuxTicks(_u: uPlot, ticks: number[]): string[] {
  if (ticks.length === 0) return [];
  const maxVal = Math.max(...ticks.map((v) => Math.abs(v)));
  const ch = auxChannel.value;
  if (ch === "r") {
    const dec = maxVal < 10 ? 2 : maxVal < 100 ? 1 : 0;
    return ticks.map((v) => `${v.toFixed(dec)}Ω`);
  }
  if (ch === "p") {
    const dec = maxVal < 1 ? 3 : maxVal < 20 ? 2 : 1;
    return ticks.map((v) => `${v.toFixed(dec)}W`);
  }
  return ticks.map((v) => `${v.toFixed(1)}℃`);
}

function computeContainerSize(el: HTMLDivElement | null, minH: number) {
  if (!el) return { width: 480, height: minH };
  const width = Math.max(300, Math.floor(el.clientWidth));
  const height = Math.max(minH, Math.floor(el.clientHeight));
  return { width, height };
}

function clearSelectBox(u: uPlot | null) {
  if (!u) return;
  u.setSelect({ left: 0, top: 0, width: 0, height: 0 }, false);
}

interface CursorBracket {
  cursorCanX: number;
  cursorXVal: number;
  lo: number;
  hi: number;
  dpr: number;
}

/**
 * 将悬停点严格锁定在 uPlot 纵向十字线 `.u-cursor-x` 的中心 X 坐标上，
 * 并二分查找跨越该十字线的相邻采样线段 [lo, hi]，彻底消除实时滚动时因吸附离散采样点造成的左右漂移抖动。
 */
function resolveCursorBracket(u: uPlot): CursorBracket | null {
  const left = u.cursor.left;
  if (left == null || left < 0) return null;

  const { left: bLeft, width: bWid, height: bHgt } = u.bbox;
  if (bWid <= 0 || bHgt <= 0) return null;

  const xArr = u.data[0];
  if (!xArr || xArr.length === 0) return null;

  const dpr = uPlot.pxRatio || window.devicePixelRatio || 1;
  // uPlot 通过 elTrans(vCursor, Math.round(cursor.left), 0) + border-right: 1px dashed 渲染竖线，
  // 其视觉中心精确位于 plot 左边界 + (Math.round(left) + 0.5) * dpr
  const cursorCanX = bLeft + (Math.round(left) + 0.5) * dpr;
  if (cursorCanX < bLeft - 1 || cursorCanX > bLeft + bWid + 1) return null;

  const lastIdx = xArr.length - 1;
  const firstPx = u.valToPos(xArr[0], "x", true);
  const lastPx = u.valToPos(xArr[lastIdx], "x", true);
  if (!Number.isFinite(firstPx) || !Number.isFinite(lastPx)) return null;

  // 鼠标位于尚无数据的左侧空白区或超出右边界时不绘制虚影圆点
  const edgeTol = 1.5 * dpr;
  if (cursorCanX < firstPx - edgeTol || cursorCanX > lastPx + edgeTol) {
    return null;
  }

  const cursorXVal = u.posToVal(cursorCanX, "x", true);
  if (!Number.isFinite(cursorXVal)) return null;

  if (lastIdx === 0) {
    return { cursorCanX, cursorXVal, lo: 0, hi: 0, dpr };
  }

  const clampedX = Math.max(xArr[0], Math.min(xArr[lastIdx], cursorXVal));
  let lo = 0;
  let hi = lastIdx;
  while (hi - lo > 1) {
    const mid = (lo + hi) >>> 1;
    if (xArr[mid] <= clampedX) lo = mid;
    else hi = mid;
  }

  return { cursorCanX, cursorXVal, lo, hi, dpr };
}

function syncHoveredPoint(u: uPlot) {
  if (renderedPoints.length === 0) {
    hoveredPoint.value = null;
    hoveredCursorXVal.value = null;
    return;
  }
  const bracket = resolveCursorBracket(u);
  if (!bracket) {
    hoveredPoint.value = null;
    hoveredCursorXVal.value = null;
    return;
  }
  const xArr = u.data[0];
  const { lo, hi, cursorXVal } = bracket;
  const nearestIdx =
    lo === hi || Math.abs(cursorXVal - xArr[lo]) <= Math.abs(xArr[hi] - cursorXVal)
      ? lo
      : hi;
  if (nearestIdx < 0 || nearestIdx >= renderedPoints.length) {
    hoveredPoint.value = null;
    hoveredCursorXVal.value = null;
    return;
  }
  hoveredPoint.value = renderedPoints[nearestIdx];
  hoveredCursorXVal.value = cursorXVal;
}

/**
 * 与 uPlot 主画布共享物理像素坐标系绘制悬停圆点：
 * - X 坐标死锁在十字光标竖线中心（0px 左右漂移）；
 * - Y 坐标沿实际绘制折线段精确线性插值（与曲线像素零错位）；
 * - 叠图模式下两线纵坐标重合（距离 < 4px）时绘制同心双色靶点。
 */
function drawCursorDots(u: uPlot, overlay: HTMLCanvasElement | null) {
  if (!overlay) return;
  const mainCan = u.ctx.canvas;
  if (overlay.width !== mainCan.width || overlay.height !== mainCan.height) {
    overlay.width = mainCan.width;
    overlay.height = mainCan.height;
  }
  const ctx = overlay.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, overlay.width, overlay.height);

  const bracket = resolveCursorBracket(u);
  if (!bracket) return;

  const { cursorCanX, cursorXVal, lo, hi, dpr } = bracket;
  const xArr = u.data[0];
  const { left: bLeft, top: bTop, width: bWid, height: bHgt } = u.bbox;

  const haloColor = props.darkMode ? "#111318" : "#ffffff";
  const innerR = 2.5 * dpr;
  const outerR = 3.75 * dpr;

  const ptsToDraw: Array<{ canX: number; canY: number; color: string }> = [];

  for (let si = 1; si < u.series.length; si++) {
    const s = u.series[si];
    if (!s.show || !s.scale) continue;

    const yArr = u.data[si];
    if (!yArr) continue;

    const y0 = yArr[lo];
    const y1 = yArr[hi];
    if (y0 == null || y1 == null || !Number.isFinite(y0) || !Number.isFinite(y1)) {
      continue;
    }

    const lineW = Math.round((s.width ?? 1) * dpr * 1000) / 1000;
    const off = (lineW % 2) / 2;
    const alignOff = Number(s.pxAlign ?? 1) === 1 && off > 0 ? off : 0;

    const px0 = Math.round(u.valToPos(xArr[lo], "x", true)) + alignOff;
    const py0 = Math.round(u.valToPos(y0, s.scale, true)) + alignOff;
    let canY = py0;

    if (hi !== lo) {
      const px1 = Math.round(u.valToPos(xArr[hi], "x", true)) + alignOff;
      const py1 = Math.round(u.valToPos(y1, s.scale, true)) + alignOff;
      const spanPx = px1 - px0;
      let frac: number;
      if (Math.abs(spanPx) > 1e-4) {
        frac = Math.max(0, Math.min(1, (cursorCanX - px0) / spanPx));
      } else {
        const spanX = xArr[hi] - xArr[lo];
        frac = spanX > 1e-9 ? Math.max(0, Math.min(1, (cursorXVal - xArr[lo]) / spanX)) : 0;
      }
      canY = py0 + (py1 - py0) * frac;
    }

    if (canY < bTop - 1 || canY > bTop + bHgt + 1) {
      continue;
    }

    const strokeStyle =
      typeof s.stroke === "function" ? s.stroke(u, si) : s.stroke;
    const color = typeof strokeStyle === "string" ? strokeStyle : "#18181b";
    ptsToDraw.push({ canX: cursorCanX, canY, color });
  }

  if (ptsToDraw.length === 0) return;

  ctx.save();
  const pad = Math.ceil(outerR + 3 * dpr);
  ctx.beginPath();
  ctx.rect(bLeft - pad, bTop - pad, bWid + pad * 2, bHgt + pad * 2);
  ctx.clip();

  // 若叠图两条线在当前十字线处几乎重合，绘制双色同心环以清晰提示两路信号均存在
  if (
    ptsToDraw.length === 2 &&
    Math.abs(ptsToDraw[0].canY - ptsToDraw[1].canY) < 4 * dpr
  ) {
    const cx = cursorCanX;
    const cy = (ptsToDraw[0].canY + ptsToDraw[1].canY) / 2;
    ctx.beginPath();
    ctx.arc(cx, cy, outerR + 1.5 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = haloColor;
    ctx.fill();

    ctx.beginPath();
    ctx.arc(cx, cy, outerR + 0.4 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = ptsToDraw[0].color;
    ctx.fill();

    ctx.beginPath();
    ctx.arc(cx, cy, innerR + 0.4 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = haloColor;
    ctx.fill();

    ctx.beginPath();
    ctx.arc(cx, cy, innerR - 0.5 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = ptsToDraw[1].color;
    ctx.fill();
  } else {
    for (const pt of ptsToDraw) {
      ctx.beginPath();
      ctx.arc(pt.canX, pt.canY, outerR, 0, Math.PI * 2);
      ctx.fillStyle = haloColor;
      ctx.fill();

      ctx.beginPath();
      ctx.arc(pt.canX, pt.canY, innerR, 0, Math.PI * 2);
      ctx.fillStyle = pt.color;
      ctx.fill();
    }
  }

  ctx.restore();
}

function mountCursorOverlay(u: uPlot): HTMLCanvasElement | null {
  const wrapEl = u.root.querySelector<HTMLDivElement>(".u-wrap");
  if (!wrapEl) return null;
  const can = document.createElement("canvas");
  can.width = u.ctx.canvas.width;
  can.height = u.ctx.canvas.height;
  can.style.position = "absolute";
  can.style.top = "0";
  can.style.left = "0";
  can.style.width = "100%";
  can.style.height = "100%";
  can.style.pointerEvents = "none";
  can.style.zIndex = "2";
  wrapEl.appendChild(can);
  return can;
}

function handleTrackSelect(u: uPlot) {
  if (handlingSelect) return;
  const left = u.select.left;
  const selWidth = u.select.width;

  handlingSelect = true;
  try {
    clearSelectBox(plotPrimary);
    clearSelectBox(plotCurrent);
    clearSelectBox(plotAux);

    if (selWidth < 8) return;
    if (tel.history.length < 2) return;

    const rawMin = u.posToVal(left, "x");
    const rawMax = u.posToVal(left + selWidth, "x");
    const offset = isRelativeRollingMode() ? displayOriginT : 0;
    const minT = Math.min(rawMin, rawMax) + offset;
    const maxT = Math.max(rawMin, rawMax) + offset;
    if (!Number.isFinite(minT) || !Number.isFinite(maxT) || maxT - minT < 0.05) {
      return;
    }

    const stats = computeSelectionStats(minT, maxT);
    if (!stats) {
      ctrl.notify("框选区间内不足 2 个采样点，已保持当前视图", "warn");
      return;
    }

    stopSmoothLoop();
    zoomRange.value = { min: minT, max: maxT };
    selectionStats.value = stats;
    statsCollapsed.value = false;
    paintNow();
  } finally {
    handlingSelect = false;
  }
}

function attachOverListeners(u: uPlot) {
  u.over.addEventListener("mousedown", () => {
    if (tel.history.length < 2) return;
    isDraggingSelect = true;
  });
  u.over.addEventListener("dblclick", () => {
    if (zoomRange.value) {
      resetZoom();
    }
  });
}

function getThemeColors() {
  const isDark = props.darkMode;
  return {
    axisStroke: "#71717a",
    gridStroke: isDark ? "rgba(255,255,255,0.06)" : "rgba(24,24,27,0.07)",
    colV: isDark ? "#f4f4f5" : "#18181b",
    colI: isDark ? "#38bdf8" : "#2563eb",
    fillI: isDark ? "rgba(56,189,248,0.08)" : "rgba(37,99,235,0.07)",
    colR: isDark ? "#f87171" : "#dc2626",
    colP: isDark ? "#fbbf24" : "#d97706",
    colT: isDark ? "#34d399" : "#059669",
  };
}

function destroyPrimaryPlot() {
  if (plotPrimary) {
    plotPrimary.destroy();
    plotPrimary = null;
  }
  cursorCanvasPrimary = null;
}

function destroyCurrentPlot() {
  if (plotCurrent) {
    plotCurrent.destroy();
    plotCurrent = null;
  }
  cursorCanvasCurrent = null;
}

function destroyAuxPlot() {
  if (plotAux) {
    plotAux.destroy();
    plotAux = null;
  }
  cursorCanvasAux = null;
}

function createPrimaryPlot() {
  destroyPrimaryPlot();
  if (!primaryContainer.value) return;

  const isSplit = trackLayout.value === "split";
  const hasBottomAxis = !isSplit && !showAuxTrack.value;
  const { width, height } = computeContainerSize(primaryContainer.value, 72);
  const c = getThemeColors();

  const opts: uPlot.Options = {
    width,
    height,
    padding: isSplit ? [6, 12, 4, 6] : [8, 8, 4, 6],
    legend: { show: false },
    cursor: {
      drag: { x: true, y: false, setScale: false, dist: 8 },
      points: { show: false },
      sync: {
        key: SYNC_KEY,
        setSeries: false,
        scales: ["x", "v"],
        match: [(own, ext) => own === ext, (own, ext) => own === ext],
      },
    },
    scales: isSplit
      ? {
          x: { time: false, range: computeXRange },
          v: {
            range: (_u, dataMin, dataMax) =>
              calcAdaptiveRange(dataMin, dataMax, {
                idleRange: [0, 5],
                zeroMinFloor: 0.5,
                tightMinHalfSpan: 0.05,
                headroom: 1.18,
              }),
          },
        }
      : {
          x: { time: false, range: computeXRange },
          v: {
            range: (_u, dataMin, dataMax) =>
              calcAdaptiveRange(dataMin, dataMax, {
                idleRange: [0, 5],
                zeroMinFloor: 0.5,
                tightMinHalfSpan: 0.05,
                headroom: 1.15,
                tightBias: "upper",
              }),
          },
          i: {
            range: (_u, dataMin, dataMax) =>
              calcAdaptiveRange(dataMin, dataMax, {
                idleRange: [0, 0.5],
                zeroMinFloor: 0.05,
                tightMinHalfSpan: 0.005,
                headroom: 1.32,
                tightBias: "lower",
              }),
          },
        },
    axes: isSplit
      ? [
          {
            show: true,
            stroke: c.axisStroke,
            font: '11px "JetBrains Mono", Consolas, monospace',
            space: 44,
            size: 0,
            gap: 0,
            splits: computeXAxisSplits,
            grid: { stroke: c.gridStroke, width: 1 },
            ticks: { show: false },
            values: () => [],
          },
          {
            scale: "v",
            stroke: c.colV,
            font: '11px "JetBrains Mono", Consolas, monospace',
            grid: { stroke: c.gridStroke, width: 1 },
            ticks: { stroke: c.gridStroke, size: 4 },
            size: Y_AXIS_SIZE,
            values: formatVoltageTicks,
          },
        ]
      : [
          {
            show: true,
            stroke: c.axisStroke,
            font: '11px "JetBrains Mono", Consolas, monospace',
            space: 44,
            size: hasBottomAxis ? 24 : 0,
            gap: hasBottomAxis ? 4 : 0,
            splits: computeXAxisSplits,
            grid: { stroke: c.gridStroke, width: 1 },
            ticks: { show: hasBottomAxis, stroke: c.gridStroke, size: 4 },
            values: hasBottomAxis ? formatXAxisTicks : () => [],
          },
          {
            scale: "v",
            stroke: c.colV,
            font: '11px "JetBrains Mono", Consolas, monospace',
            grid: { stroke: c.gridStroke, width: 1 },
            ticks: { stroke: c.gridStroke, size: 4 },
            size: Y_AXIS_SIZE,
            values: formatVoltageTicks,
          },
          {
            side: 1,
            scale: "i",
            stroke: c.colI,
            font: '11px "JetBrains Mono", Consolas, monospace',
            grid: { show: false },
            ticks: { stroke: c.gridStroke, size: 4 },
            size: Y_AXIS_SIZE,
            values: formatCurrentTicks,
          },
        ],
    series: isSplit
      ? [
          { label: "时间" },
          {
            label: "V",
            scale: "v",
            stroke: c.colV,
            width: 1.25,
            show: true,
          },
        ]
      : [
          { label: "时间" },
          // 叠图模式下电流带淡色面积填充，即使与电压线相交/重合也能清晰分辨两路曲线
          {
            label: "V",
            scale: "v",
            stroke: c.colV,
            width: 1.25,
            show: showV.value,
          },
          {
            label: "I",
            scale: "i",
            stroke: c.colI,
            fill: c.fillI,
            width: 1.25,
            show: showI.value,
          },
        ],
    hooks: {
      draw: [(u) => drawCursorDots(u, cursorCanvasPrimary)],
      setSize: [(u) => drawCursorDots(u, cursorCanvasPrimary)],
      setCursor: [
        (u) => {
          syncHoveredPoint(u);
          drawCursorDots(u, cursorCanvasPrimary);
        },
      ],
      setSelect: [(u) => handleTrackSelect(u)],
    },
  };

  plotPrimary = new uPlot(opts, getPrimaryAlignedData(), primaryContainer.value);
  cursorCanvasPrimary = mountCursorOverlay(plotPrimary);
  attachOverListeners(plotPrimary);
}

function createCurrentPlot() {
  destroyCurrentPlot();
  if (trackLayout.value !== "split" || !currentContainer.value) return;

  const hasBottomAxis = !showAuxTrack.value;
  const { width, height } = computeContainerSize(currentContainer.value, 72);
  const c = getThemeColors();

  const opts: uPlot.Options = {
    width,
    height,
    padding: [6, 12, 4, 6],
    legend: { show: false },
    cursor: {
      drag: { x: true, y: false, setScale: false, dist: 8 },
      points: { show: false },
      sync: {
        key: SYNC_KEY,
        setSeries: false,
        scales: ["x", "i"],
        match: [(own, ext) => own === ext, (own, ext) => own === ext],
      },
    },
    scales: {
      x: { time: false, range: computeXRange },
      i: {
        range: (_u, dataMin, dataMax) =>
          calcAdaptiveRange(dataMin, dataMax, {
            idleRange: [0, 0.5],
            zeroMinFloor: 0.05,
            tightMinHalfSpan: 0.005,
            headroom: 1.2,
          }),
      },
    },
    axes: [
      {
        show: true,
        stroke: c.axisStroke,
        font: '11px "JetBrains Mono", Consolas, monospace',
        space: 44,
        size: hasBottomAxis ? 24 : 0,
        gap: hasBottomAxis ? 4 : 0,
        splits: computeXAxisSplits,
        grid: { stroke: c.gridStroke, width: 1 },
        ticks: { show: hasBottomAxis, stroke: c.gridStroke, size: 4 },
        values: hasBottomAxis ? formatXAxisTicks : () => [],
      },
      {
        scale: "i",
        stroke: c.colI,
        font: '11px "JetBrains Mono", Consolas, monospace',
        grid: { stroke: c.gridStroke, width: 1 },
        ticks: { stroke: c.gridStroke, size: 4 },
        size: Y_AXIS_SIZE,
        values: formatCurrentTicks,
      },
    ],
    series: [
      { label: "时间" },
      {
        label: "I",
        scale: "i",
        stroke: c.colI,
        fill: c.fillI,
        width: 1.25,
        show: true,
      },
    ],
    hooks: {
      draw: [(u) => drawCursorDots(u, cursorCanvasCurrent)],
      setSize: [(u) => drawCursorDots(u, cursorCanvasCurrent)],
      setCursor: [
        (u) => {
          syncHoveredPoint(u);
          drawCursorDots(u, cursorCanvasCurrent);
        },
      ],
      setSelect: [(u) => handleTrackSelect(u)],
    },
  };

  plotCurrent = new uPlot(opts, getCurrentAlignedData(), currentContainer.value);
  cursorCanvasCurrent = mountCursorOverlay(plotCurrent);
  attachOverListeners(plotCurrent);
}

function createAuxPlot() {
  destroyAuxPlot();
  if (!showAuxTrack.value || !auxContainer.value) return;

  const isSplit = trackLayout.value === "split";
  const { width, height } = computeContainerSize(auxContainer.value, 72);
  const c = getThemeColors();
  const ch = auxChannel.value;
  const strokeColor = ch === "r" ? c.colR : ch === "p" ? c.colP : c.colT;
  const label = ch === "r" ? "R" : ch === "p" ? "P" : "T";

  const axes: uPlot.Axis[] = [
    {
      stroke: c.axisStroke,
      font: '11px "JetBrains Mono", Consolas, monospace',
      space: 44,
      size: 24,
      gap: 4,
      splits: computeXAxisSplits,
      grid: { stroke: c.gridStroke, width: 1 },
      ticks: { stroke: c.gridStroke, size: 4 },
      values: formatXAxisTicks,
    },
    {
      scale: "aux",
      stroke: strokeColor,
      font: '11px "JetBrains Mono", Consolas, monospace',
      grid: { stroke: c.gridStroke, width: 1 },
      ticks: { stroke: c.gridStroke, size: 4 },
      size: Y_AXIS_SIZE,
      values: formatAuxTicks,
    },
  ];

  // 叠图模式下 CH1 右侧存在 58px 电流轴，副轨右侧补等宽透明占位轴保持全轨垂直网格对齐
  if (!isSplit) {
    axes.push({
      side: 1,
      scale: "aux",
      size: Y_AXIS_SIZE,
      stroke: "transparent",
      grid: { show: false },
      ticks: { show: false },
      values: () => [],
    });
  }

  const opts: uPlot.Options = {
    width,
    height,
    padding: isSplit ? [6, 12, 4, 6] : [8, 8, 4, 6],
    legend: { show: false },
    cursor: {
      drag: { x: true, y: false, setScale: false, dist: 8 },
      points: { show: false },
      sync: {
        key: SYNC_KEY,
        setSeries: false,
        scales: ["x", "aux"],
        match: [(own, ext) => own === ext, (own, ext) => own === ext],
      },
    },
    scales: {
      x: { time: false, range: computeXRange },
      aux: {
        range: (_u, dataMin, dataMax) => {
          if (ch === "r") {
            return calcAdaptiveRange(dataMin, dataMax, {
              idleRange: [0, 20],
              zeroMinFloor: 2,
              tightMinHalfSpan: 0.2,
              headroom: 1.2,
            });
          }
          if (ch === "p") {
            return calcAdaptiveRange(dataMin, dataMax, {
              idleRange: [0, 5],
              zeroMinFloor: 0.5,
              tightMinHalfSpan: 0.05,
              headroom: 1.2,
            });
          }
          return calcAdaptiveRange(dataMin, dataMax, {
            idleRange: [0, 60],
            zeroMinFloor: 50,
            tightMinHalfSpan: 0.5,
            headroom: 1.15,
          });
        },
      },
    },
    axes,
    series: [
      { label: "时间" },
      {
        label,
        scale: "aux",
        stroke: strokeColor,
        width: 1.15,
        show: true,
      },
    ],
    hooks: {
      draw: [(u) => drawCursorDots(u, cursorCanvasAux)],
      setSize: [(u) => drawCursorDots(u, cursorCanvasAux)],
      setCursor: [
        (u) => {
          syncHoveredPoint(u);
          drawCursorDots(u, cursorCanvasAux);
        },
      ],
      setSelect: [(u) => handleTrackSelect(u)],
    },
  };

  plotAux = new uPlot(opts, getAuxAlignedData(), auxContainer.value);
  cursorCanvasAux = mountCursorOverlay(plotAux);
  attachOverListeners(plotAux);
}

function recreatePlots() {
  const all = tel.history;
  displayOriginT = all.length > 0 ? all[all.length - 1].tSec : 0;
  populateFrameBuffers(displayOriginT);
  createPrimaryPlot();
  createCurrentPlot();
  createAuxPlot();
  if (zoomRange.value) {
    applyZoomScales();
  }
}

function applyZoomScales() {
  if (!zoomRange.value) return;
  const r = { min: zoomRange.value.min, max: zoomRange.value.max };
  plotPrimary?.setScale("x", r);
  plotCurrent?.setScale("x", r);
  plotAux?.setScale("x", r);
}

function stopSmoothLoop() {
  if (rafId !== null) {
    cancelAnimationFrame(rafId);
    rafId = null;
  }
  if (singlePaintRafId !== null) {
    cancelAnimationFrame(singlePaintRafId);
    singlePaintRafId = null;
  }
  lastRafWallMs = 0;
}

function paintNow() {
  if (isDraggingSelect) {
    pendingDataRefresh = true;
    return;
  }
  populateFrameBuffers(displayOriginT);
  if (plotPrimary) {
    plotPrimary.setData(getPrimaryAlignedData(), true);
  }
  if (plotCurrent) {
    plotCurrent.setData(getCurrentAlignedData(), true);
  }
  if (plotAux) {
    plotAux.setData(getAuxAlignedData(), true);
  }
  if (zoomRange.value) {
    applyZoomScales();
  }
}

function scheduleSinglePaint() {
  if (singlePaintRafId !== null) return;
  singlePaintRafId = requestAnimationFrame(() => {
    singlePaintRafId = null;
    paintNow();
  });
}

function smoothTick(nowMs: number) {
  rafId = null;
  if (document.hidden || tel.paused || !isRelativeRollingMode() || isDraggingSelect) {
    lastRafWallMs = 0;
    return;
  }

  const all = tel.history;
  if (all.length === 0) {
    displayOriginT = 0;
    paintNow();
    return;
  }

  const latestT = all[all.length - 1].tSec;
  const firstT = all[0].tSec;
  const dt = lastRafWallMs > 0 ? Math.min(0.05, Math.max(0.001, (nowMs - lastRafWallMs) / 1000)) : 0.016;
  lastRafWallMs = nowMs;

  // 根据采样率保留约 1 帧微小抖动缓冲（10Hz≈110ms），实现 60fps 匀速平滑滚屏且右缘绝不断档
  const streaming = nowMs - lastPacketWallMs < 650 && all.length >= 2;
  const lagSec = streaming ? Math.min(0.24, Math.max(0.055, 1.15 / Math.max(5, conn.status.poll_hz))) : 0;
  const targetT = Math.max(firstT, latestT - lagSec);

  if (Math.abs(targetT - displayOriginT) > 1.5 || all.length < 2) {
    displayOriginT = targetT;
  } else if (streaming) {
    // 1.0x 匀速时钟推进 + 轻柔锁相纠偏，消除 10Hz 锯齿卡顿感
    const nextBase = displayOriginT + dt;
    const phaseCorrection = (targetT - nextBase) * Math.min(1, 5 * dt);
    displayOriginT = Math.min(latestT, Math.max(firstT, nextBase + phaseCorrection));
  } else {
    // 停止推流后平滑追平至最新点，追平即自动休眠（空闲 0% CPU）
    const diff = latestT - displayOriginT;
    if (Math.abs(diff) < 0.004) {
      displayOriginT = latestT;
      paintNow();
      return;
    }
    displayOriginT += diff * Math.min(1, 12 * dt);
  }

  paintNow();
  rafId = requestAnimationFrame(smoothTick);
}

function ensureSmoothLoop() {
  if (document.hidden || tel.paused || !isRelativeRollingMode() || isDraggingSelect) {
    return;
  }
  if (rafId === null) {
    lastRafWallMs = 0;
    rafId = requestAnimationFrame(smoothTick);
  }
}

function handleVisibilityChange() {
  if (document.hidden) {
    stopSmoothLoop();
  } else if (tel.history.length > 0 && !tel.paused) {
    const all = tel.history;
    displayOriginT = all[all.length - 1].tSec;
    paintNow();
    if (isRelativeRollingMode() && performance.now() - lastPacketWallMs < 650) {
      ensureSmoothLoop();
    }
  }
}

function handleWindowMouseUp() {
  if (!isDraggingSelect) return;
  isDraggingSelect = false;
  if (pendingDataRefresh) {
    pendingDataRefresh = false;
    paintNow();
    if (isRelativeRollingMode() && performance.now() - lastPacketWallMs < 650) {
      ensureSmoothLoop();
    }
  }
}

function resetZoom() {
  zoomRange.value = null;
  selectionStats.value = null;
  statsCollapsed.value = false;
  clearSelectBox(plotPrimary);
  clearSelectBox(plotCurrent);
  clearSelectBox(plotAux);
  const all = tel.history;
  displayOriginT = all.length > 0 ? all[all.length - 1].tSec : 0;
  paintNow();
  if (isRelativeRollingMode() && performance.now() - lastPacketWallMs < 650) {
    ensureSmoothLoop();
  }
}

function bindResizeObservers() {
  resizeObserverPrimary?.disconnect();
  resizeObserverCurrent?.disconnect();
  resizeObserverAux?.disconnect();

  const observeEl = (
    el: HTMLDivElement | null,
    getPlot: () => uPlot | null,
    minH: number
  ): ResizeObserver | null => {
    if (!el) return null;
    let lastW = 0;
    let lastH = 0;
    const ro = new ResizeObserver(() => {
      const p = getPlot();
      if (!p) return;
      const { width, height } = computeContainerSize(el, minH);
      if (Math.abs(width - lastW) > 1 || Math.abs(height - lastH) > 1) {
        lastW = width;
        lastH = height;
        p.setSize({ width, height });
      }
    });
    ro.observe(el);
    return ro;
  };

  resizeObserverPrimary = observeEl(primaryContainer.value, () => plotPrimary, 72);
  if (trackLayout.value === "split") {
    resizeObserverCurrent = observeEl(currentContainer.value, () => plotCurrent, 72);
  }
  if (showAuxTrack.value) {
    resizeObserverAux = observeEl(auxContainer.value, () => plotAux, 72);
  }
}

watch(
  () => tel.historyVersion,
  () => {
    const pts = tel.history;
    if (pts.length === 0) {
      stopSmoothLoop();
      displayOriginT = 0;
      paintNow();
      return;
    }
    lastPacketWallMs = performance.now();
    if (isRelativeRollingMode() && !tel.paused && pts.length >= 2) {
      ensureSmoothLoop();
    } else {
      displayOriginT = pts[pts.length - 1].tSec;
      scheduleSinglePaint();
    }
  }
);

watch(
  () => tel.paused,
  (paused) => {
    if (paused) {
      stopSmoothLoop();
    } else if (tel.history.length > 0) {
      displayOriginT = tel.history[tel.history.length - 1].tSec;
      paintNow();
      if (isRelativeRollingMode() && performance.now() - lastPacketWallMs < 650) {
        ensureSmoothLoop();
      }
    }
  }
);

watch(windowSec, () => {
  zoomRange.value = null;
  selectionStats.value = null;
  stopSmoothLoop();
  const all = tel.history;
  displayOriginT = all.length > 0 ? all[all.length - 1].tSec : 0;
  paintNow();
  if (isRelativeRollingMode() && !tel.paused && performance.now() - lastPacketWallMs < 650) {
    ensureSmoothLoop();
  }
});

watch(yScaleMode, () => {
  paintNow();
});

watch([showV, showI], () => {
  if (trackLayout.value !== "overlay" || !plotPrimary) return;
  plotPrimary.setSeries(1, { show: showV.value });
  plotPrimary.setSeries(2, { show: showI.value });
});

watch(auxChannel, () => {
  if (!showAuxTrack.value) return;
  populateFrameBuffers(displayOriginT);
  createAuxPlot();
  bindResizeObservers();
});

watch([showAuxTrack, trackLayout], async () => {
  await nextTick();
  recreatePlots();
  bindResizeObservers();
});

watch(
  () => props.darkMode,
  () => {
    recreatePlots();
  }
);

onMounted(() => {
  window.addEventListener("mouseup", handleWindowMouseUp);
  window.addEventListener("resize", handleDisplayMenuResize);
  document.addEventListener("mousedown", handleDocumentMouseDown, true);
  document.addEventListener("visibilitychange", handleVisibilityChange);
  recreatePlots();
  bindResizeObservers();
});

onBeforeUnmount(() => {
  stopSmoothLoop();
  window.removeEventListener("mouseup", handleWindowMouseUp);
  window.removeEventListener("resize", handleDisplayMenuResize);
  document.removeEventListener("mousedown", handleDocumentMouseDown, true);
  document.removeEventListener("visibilitychange", handleVisibilityChange);
  resizeObserverPrimary?.disconnect();
  resizeObserverCurrent?.disconnect();
  resizeObserverAux?.disconnect();
  destroyPrimaryPlot();
  destroyCurrentPlot();
  destroyAuxPlot();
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
  const canvases: HTMLCanvasElement[] = [];
  if (plotPrimary?.ctx.canvas) canvases.push(plotPrimary.ctx.canvas);
  if (trackLayout.value === "split" && plotCurrent?.ctx.canvas) {
    canvases.push(plotCurrent.ctx.canvas);
  }
  if (showAuxTrack.value && plotAux?.ctx.canvas) {
    canvases.push(plotAux.ctx.canvas);
  }
  if (canvases.length === 0) return;

  const gap = 2;
  const maxW = Math.max(...canvases.map((c) => c.width));
  const totalH = canvases.reduce((sum, c) => sum + c.height, 0) + gap * (canvases.length - 1);

  const out = document.createElement("canvas");
  out.width = maxW;
  out.height = totalH;
  const ctx = out.getContext("2d");
  if (!ctx) return;

  ctx.fillStyle = props.darkMode ? "#111318" : "#ffffff";
  ctx.fillRect(0, 0, out.width, out.height);

  let y = 0;
  canvases.forEach((can, idx) => {
    ctx.drawImage(can, 0, y);
    y += can.height;
    if (idx < canvases.length - 1) {
      ctx.fillStyle = props.darkMode ? "#27272a" : "#e4e4e7";
      ctx.fillRect(0, y, out.width, gap);
      y += gap;
    }
  });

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
    <!-- 顶栏：标题状态 + 统一高度 (h-7) 仪器工具条 -->
    <div
      class="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-zinc-100 px-3.5 dark:border-zinc-800/80"
    >
      <div class="flex min-w-0 items-center gap-2">
        <div class="h-3.5 w-1 shrink-0 rounded-full bg-zinc-900 dark:bg-zinc-100" />
        <span class="shrink-0 text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          实时遥测曲线
        </span>
        <HelpTip
          text="默认「分轨」模式将电压、电流与副通道（阻抗/功率/温度）物理隔离在独立联动轨道中，彻底避免电流电压重叠遮挡；也可一键切「叠图」同屏对比，且支持 0基线 / 紧贴波动 缩放与框选测量。"
        />

        <span
          v-if="zoomRange"
          class="inline-flex h-5 shrink-0 items-center gap-1 rounded border border-zinc-300 bg-zinc-100 px-1.5 font-mono-num text-[10px] font-semibold text-zinc-700 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-200"
        >
          <span class="translate-y-[0.5px] leading-none">ZOOMED</span>
        </span>
        <span
          v-else-if="tel.paused"
          class="inline-flex h-5 shrink-0 items-center gap-1 rounded border border-amber-300/80 bg-amber-50 px-1.5 font-mono-num text-[10px] font-semibold text-amber-700 dark:border-amber-500/40 dark:bg-amber-500/10 dark:text-amber-400"
        >
          <span class="translate-y-[0.5px] leading-none">PAUSED</span>
        </span>
        <span
          v-else-if="tel.history.length > 0"
          class="inline-flex h-5 shrink-0 items-center gap-1 rounded border border-emerald-300/70 bg-emerald-50/70 px-1.5 font-mono-num text-[10px] font-semibold text-emerald-700 dark:border-emerald-500/35 dark:bg-emerald-500/10 dark:text-emerald-400"
        >
          <span class="h-1.5 w-1.5 rounded-full bg-emerald-500" />
          <span class="translate-y-[0.5px] leading-none">LIVE</span>
        </span>
      </div>

      <!-- 右侧操作组 -->
      <div class="flex shrink-0 items-center gap-1.5">
        <!-- 时间窗口分段控件 -->
        <div
          class="inline-flex h-7 items-center gap-0.5 rounded-md border border-zinc-200 bg-zinc-100 px-1 text-[11px] dark:border-zinc-800 dark:bg-[#090a0d]"
        >
          <button
            v-for="opt in WINDOW_OPTIONS"
            :key="opt.val"
            class="inline-flex h-5 items-center justify-center rounded px-1.5 font-medium transition"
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

        <!-- 紧凑型图表显示设置入口（收纳 分轨/叠图、0基线/紧贴波动、副轨开关） -->
        <button
          ref="displayBtnRef"
          type="button"
          :title="displaySummaryText"
          :aria-expanded="displayMenuOpen"
          class="inline-flex h-7 items-center gap-1 rounded-md border px-2 text-[11px] font-medium transition"
          :class="
            displayMenuOpen
              ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#232a38] dark:text-zinc-50'
              : 'border-zinc-200 bg-white text-zinc-700 hover:border-zinc-400 hover:bg-zinc-50 hover:text-zinc-950 dark:border-zinc-700/90 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-500 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100'
          "
          @click="toggleDisplayMenu"
        >
          <SlidersHorizontal class="h-3 w-3 shrink-0" />
          <span>显示</span>
        </button>

        <div class="h-4 w-px bg-zinc-200 dark:bg-zinc-800" />

        <!-- 返回实时（缩放态出现） + 暂停/继续 -->
        <Transition name="inline-pop">
          <button
            v-if="zoomRange"
            title="退出框选缩放，恢复实时滚动（亦可双击画布）"
            class="inline-flex h-7 items-center gap-1 rounded-md bg-zinc-900 px-2 text-[11px] font-medium text-white transition hover:bg-zinc-700 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:hover:border-zinc-400 dark:hover:bg-[#333d52] dark:hover:text-white"
            @click="resetZoom"
          >
            <RotateCcw class="h-3 w-3 shrink-0" />
            <span>返回实时</span>
          </button>
        </Transition>

        <button
          class="inline-flex h-7 items-center gap-1 rounded-md border border-zinc-200 bg-white px-2 text-[11px] font-medium text-zinc-700 transition hover:border-zinc-400 hover:bg-zinc-50 hover:text-zinc-950 dark:border-zinc-700/90 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-500 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100"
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
            title="保存波形截图 PNG（包含全部活动轨道拼接）"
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
              hoveredCursorXVal = null;
            "
          >
            <Trash2 class="h-3.5 w-3.5 shrink-0" />
          </button>
        </div>
      </div>
    </div>

    <!-- 主体波形区（多轨同步共享时间轴与纵向十字光标） -->
    <div class="relative flex min-h-0 flex-1 flex-col overflow-hidden">
      <!-- 鼠标框选区间测量浮卡 -->
      <Transition name="stats-fade">
        <div
          v-if="selectionStats"
          class="absolute top-8 left-1/2 z-20 w-[min(640px,calc(100%-132px))] -translate-x-1/2 overflow-hidden rounded-lg border border-zinc-200/95 bg-white/95 shadow-lg backdrop-blur-md dark:border-zinc-700/90 dark:bg-[#14171f]/95"
        >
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
                <ChevronDown
                  class="h-3.5 w-3.5 transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)]"
                  :class="statsCollapsed ? 'rotate-0' : 'rotate-180'"
                />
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

          <div class="collapse-wrap" :class="{ 'is-open': !statsCollapsed }">
            <div class="collapse-inner">
              <div class="grid grid-cols-5 divide-x divide-zinc-100 dark:divide-zinc-800/80">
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

                <div class="px-2.5 py-2">
                  <div class="flex items-center gap-1 text-[10px] text-zinc-500 dark:text-zinc-400">
                    <span class="h-1.5 w-1.5 rounded-full bg-amber-600 dark:bg-amber-400" />
                    <span>平均功率</span>
                  </div>
                  <div class="mt-0.5 font-mono-num text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                    {{ selectionStats.pAvg.toFixed(2) }} W
                  </div>
                  <div class="mt-0.5 truncate font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
                    峰值 {{ selectionStats.pMax.toFixed(2) }}W
                  </div>
                </div>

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
          </div>
        </div>
      </Transition>

      <!-- ======================== 轨 1：分轨时为「电压 V 独立轨」；叠图时为「电压+电流主轨」 ======================== -->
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
        <div
          class="flex h-6 shrink-0 items-center justify-between gap-2 border-b border-zinc-100 bg-zinc-50/60 px-3.5 dark:border-zinc-800/70 dark:bg-[#0d0f14]"
        >
          <!-- 分轨模式：CH1 电压 -->
          <div v-if="trackLayout === 'split'" class="flex items-center gap-2 text-[11px]">
            <span class="font-mono-num text-[9.5px] font-semibold tracking-[0.1em] text-zinc-400 uppercase dark:text-zinc-500">
              CH1
            </span>
            <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-zinc-900 dark:bg-zinc-100" />
            <span class="font-medium text-zinc-800 dark:text-zinc-200">输出电压</span>
            <span class="font-mono-num text-[11px] font-semibold text-zinc-950 dark:text-zinc-50">
              {{ voltageReadout }}
            </span>
          </div>

          <!-- 叠图模式：CH1 电压 + 电流 可开关芯片 -->
          <div v-else class="flex items-center gap-1.5">
            <span class="font-mono-num text-[9.5px] font-semibold tracking-[0.1em] text-zinc-400 uppercase dark:text-zinc-500">
              CH1
            </span>
            <button
              v-for="ch in overlayMainChannelItems"
              :key="ch.key"
              :title="`${ch.active ? '点击隐藏' : '点击显示'}${ch.label}曲线（${ch.axisHint}）`"
              class="inline-flex h-4.5 items-center gap-1.5 rounded border px-1.5 text-[10.5px] transition"
              :class="
                ch.active
                  ? 'border-zinc-200 bg-white text-zinc-800 hover:border-zinc-400 dark:border-zinc-700/90 dark:bg-[#14171f] dark:text-zinc-100 dark:hover:border-zinc-500'
                  : 'border-transparent bg-transparent text-zinc-400 hover:text-zinc-700 dark:text-zinc-500 dark:hover:text-zinc-300'
              "
              @click="ch.toggle()"
            >
              <span
                class="h-1.5 w-1.5 shrink-0 rounded-full"
                :class="ch.active ? ch.dotClass : 'bg-zinc-300 dark:bg-zinc-700'"
              />
              <span class="font-medium">{{ ch.label }}</span>
              <span
                class="font-mono-num text-[10px] font-semibold"
                :class="ch.active ? 'text-zinc-900 dark:text-zinc-100' : 'text-zinc-400 dark:text-zinc-600'"
              >
                {{ ch.value }}
              </span>
            </button>
          </div>

          <div class="flex min-w-0 shrink items-center gap-2 font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
            <span v-if="hoveredPoint" class="truncate text-zinc-600 dark:text-zinc-300">
              {{ hoveredTimeLabel }}
            </span>
            <span v-else-if="zoomRange" class="truncate font-sans">
              双击画布重置
            </span>
            <span v-else-if="tel.history.length >= 2" class="truncate font-sans">
              拖拽框选缩放
            </span>
            <span v-else>
              VOUT · V
            </span>
          </div>
        </div>

        <div
          ref="primaryContainer"
          class="relative min-h-0 flex-1 overflow-hidden"
          :class="
            tel.history.length < 2
              ? '[&_.u-over]:!cursor-default [&_.u-select]:!hidden'
              : '[&_.u-over]:cursor-crosshair'
          "
        >
          <div
            v-if="tel.history.length === 0 && trackLayout === 'overlay'"
            class="pointer-events-none absolute inset-0 flex items-center justify-center text-xs text-zinc-400 dark:text-zinc-600"
          >
            <span>连接串口或在「设置」中启用模拟电源后开始实时遥测绘图</span>
          </div>
        </div>
      </div>

      <!-- ======================== 轨 2（仅分轨模式）：电流 I 独立轨（永不与电压重叠） ======================== -->
      <div
        v-if="trackLayout === 'split'"
        class="flex min-h-0 flex-col overflow-hidden border-t border-zinc-200 dark:border-zinc-800/90"
        :class="showAuxTrack ? 'flex-[36]' : 'flex-1'"
      >
        <div
          class="flex h-6 shrink-0 items-center justify-between gap-2 border-b border-zinc-100 bg-zinc-50/60 px-3.5 dark:border-zinc-800/70 dark:bg-[#0d0f14]"
        >
          <div class="flex items-center gap-2 text-[11px]">
            <span class="font-mono-num text-[9.5px] font-semibold tracking-[0.1em] text-zinc-400 uppercase dark:text-zinc-500">
              CH2
            </span>
            <span class="h-1.5 w-1.5 shrink-0 rounded-full bg-blue-600 dark:bg-sky-400" />
            <span class="font-medium text-zinc-800 dark:text-zinc-200">输出电流</span>
            <span class="font-mono-num text-[11px] font-semibold text-blue-600 dark:text-sky-400">
              {{ currentReadout }}
            </span>
          </div>

          <span class="font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
            IOUT · A
          </span>
        </div>

        <div
          ref="currentContainer"
          class="relative min-h-0 flex-1 overflow-hidden"
          :class="
            tel.history.length < 2
              ? '[&_.u-over]:!cursor-default [&_.u-select]:!hidden'
              : '[&_.u-over]:cursor-crosshair'
          "
        >
          <div
            v-if="tel.history.length === 0"
            class="pointer-events-none absolute inset-0 flex items-center justify-center text-xs text-zinc-400 dark:text-zinc-600"
          >
            <span>连接串口或在「设置」中启用模拟电源后开始实时遥测绘图</span>
          </div>
        </div>
      </div>

      <!-- ======================== 底部副轨：阻抗 / 功率 / 温度独立实轴 ======================== -->
      <div
        v-if="showAuxTrack"
        class="aux-track-in flex min-h-0 flex-col overflow-hidden border-t border-zinc-200 dark:border-zinc-800/90"
        :class="trackLayout === 'split' ? 'flex-[28]' : 'flex-[42]'"
      >
          <div
            class="flex h-6 shrink-0 items-center justify-between gap-2 border-b border-zinc-100 bg-zinc-50/60 px-3.5 dark:border-zinc-800/70 dark:bg-[#0d0f14]"
          >
            <div class="flex items-center gap-1.5">
              <span class="font-mono-num text-[9.5px] font-semibold tracking-[0.1em] text-zinc-400 uppercase dark:text-zinc-500">
                {{ trackLayout === "split" ? "CH3" : "CH2" }}
              </span>
              <button
                v-for="ch in auxChannelItems"
                :key="ch.key"
                :title="`切换副轨道至${ch.label}（${ch.unit}）独立纵轴`"
                class="inline-flex h-4.5 items-center gap-1.5 rounded border px-1.5 text-[10.5px] transition"
                :class="
                  auxChannel === ch.key
                    ? 'border-zinc-300 bg-white text-zinc-900 shadow-[0_1px_1px_rgba(0,0,0,0.02)] dark:border-zinc-600/80 dark:bg-[#1e2533] dark:text-zinc-50'
                    : 'border-transparent bg-transparent text-zinc-500 hover:bg-zinc-100/80 hover:text-zinc-800 dark:text-zinc-400 dark:hover:bg-zinc-800/60 dark:hover:text-zinc-200'
                "
                @click="auxChannel = ch.key"
              >
                <span
                  class="h-1.5 w-1.5 shrink-0 rounded-full"
                  :class="auxChannel === ch.key ? ch.dotClass : 'bg-zinc-300 dark:bg-zinc-600'"
                />
                <span class="font-medium">{{ ch.label }}</span>
                <span
                  class="font-mono-num text-[10px] font-semibold"
                  :class="auxChannel === ch.key ? 'text-zinc-900 dark:text-zinc-100' : 'text-zinc-400 dark:text-zinc-500'"
                >
                  {{ ch.value }}
                </span>
              </button>
            </div>

            <span class="font-mono-num text-[10px] text-zinc-400 dark:text-zinc-500">
              {{
                auxChannel === "r"
                  ? "R_EQ · Ω"
                  : auxChannel === "p"
                    ? "POUT · W"
                    : "TEMP · ℃"
              }}
            </span>
          </div>

          <div
            ref="auxContainer"
            class="relative min-h-0 flex-1 overflow-hidden"
            :class="
              tel.history.length < 2
                ? '[&_.u-over]:!cursor-default [&_.u-select]:!hidden'
                : '[&_.u-over]:cursor-crosshair'
            "
          />
      </div>
    </div>

    <!-- 紧凑型图表显示设置浮层（Teleport 至 body，不挤压画布） -->
    <Teleport to="body">
      <Transition name="popover-pop">
        <div
          v-if="displayMenuOpen"
          ref="displayMenuRef"
          :style="displayMenuPos"
          class="fixed z-[70] w-[236px] space-y-2.5 rounded-lg border border-zinc-200 bg-white bg-clip-padding p-3 text-xs shadow-xl dark:border-zinc-700/90 dark:bg-[#14171f]"
        >
          <div class="flex items-center justify-between">
            <span class="text-[11px] font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
              波形显示设置
            </span>
            <span class="font-mono-num text-[10px] text-zinc-400">DISPLAY</span>
          </div>

          <!-- 1. 轨道布局 -->
          <div class="space-y-1">
            <div class="flex items-center justify-between text-[11px]">
              <span class="font-medium text-zinc-600 dark:text-zinc-400">电压 / 电流布局</span>
              <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
                {{ trackLayout === "split" ? "独立不重叠" : "同屏对比" }}
              </span>
            </div>
            <div
              class="grid grid-cols-2 gap-1 rounded-md border border-zinc-200 bg-zinc-100 p-0.5 text-[11px] dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              <button
                class="inline-flex h-6 items-center justify-center rounded font-medium transition"
                :class="
                  trackLayout === 'split'
                    ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                    : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                "
                @click="trackLayout = 'split'"
              >
                <span>分轨</span>
              </button>
              <button
                class="inline-flex h-6 items-center justify-center rounded font-medium transition"
                :class="
                  trackLayout === 'overlay'
                    ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                    : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                "
                @click="trackLayout = 'overlay'"
              >
                <span>叠图</span>
              </button>
            </div>
          </div>

          <!-- 2. 纵轴量程 -->
          <div class="space-y-1">
            <div class="flex items-center justify-between text-[11px]">
              <span class="font-medium text-zinc-600 dark:text-zinc-400">纵轴缩放模式</span>
              <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
                {{ yScaleMode === "zero" ? "绝对幅值" : "放大细节" }}
              </span>
            </div>
            <div
              class="grid grid-cols-2 gap-1 rounded-md border border-zinc-200 bg-zinc-100 p-0.5 text-[11px] dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              <button
                class="inline-flex h-6 items-center justify-center rounded font-medium transition"
                :class="
                  yScaleMode === 'zero'
                    ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                    : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                "
                @click="yScaleMode = 'zero'"
              >
                <span>0基线</span>
              </button>
              <button
                class="inline-flex h-6 items-center justify-center rounded font-medium transition"
                :class="
                  yScaleMode === 'tight'
                    ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                    : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                "
                @click="yScaleMode = 'tight'"
              >
                <span>紧贴波动</span>
              </button>
            </div>
          </div>

          <!-- 3. 底部副轨道开关与快捷通道 -->
          <div class="space-y-1.5 border-t border-zinc-100 pt-2 dark:border-zinc-800/80">
            <div class="flex items-center justify-between gap-2">
              <div class="min-w-0">
                <div class="text-[11px] font-medium text-zinc-800 dark:text-zinc-200">底部副通道</div>
                <div class="text-[10px] text-zinc-400 dark:text-zinc-500">阻抗 / 功率 / 温度独立轴</div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="showAuxTrack"
                class="relative inline-flex h-4 w-7 shrink-0 items-center rounded-full transition-colors"
                :class="showAuxTrack ? 'bg-emerald-500' : 'bg-zinc-300 dark:bg-zinc-700'"
                @click="showAuxTrack = !showAuxTrack"
              >
                <span
                  class="h-3 w-3 !translate-y-0 rounded-full bg-white shadow-sm transition-transform"
                  :class="showAuxTrack ? 'translate-x-3.5' : 'translate-x-0.5'"
                />
              </button>
            </div>

            <div class="collapse-wrap" :class="{ 'is-open': showAuxTrack }">
              <div class="collapse-inner">
                <div
                  class="grid grid-cols-3 gap-1 rounded-md border border-zinc-200 bg-zinc-100 p-0.5 text-[11px] dark:border-zinc-800 dark:bg-[#0d0f14]"
                >
                  <button
                    v-for="ch in auxChannelItems"
                    :key="ch.key"
                    class="inline-flex h-6 items-center justify-center gap-1 rounded font-medium transition"
                    :class="
                      auxChannel === ch.key
                        ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                        : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                    "
                    @click="auxChannel = ch.key"
                  >
                    <span class="h-1.5 w-1.5 shrink-0 rounded-full" :class="ch.dotClass" />
                    <span>{{ ch.label }}</span>
                  </button>
                </div>
              </div>
            </div>
          </div>
        </div>
      </Transition>
    </Teleport>
  </div>
</template>

<style scoped>
.stats-fade-enter-active,
.stats-fade-leave-active {
  transition:
    opacity 0.18s cubic-bezier(0.22, 1, 0.36, 1),
    transform 0.2s cubic-bezier(0.22, 1, 0.36, 1);
}
.stats-fade-enter-from,
.stats-fade-leave-to {
  opacity: 0;
  transform: translate(-50%, -6px) scale(0.985);
}

.inline-pop-enter-active,
.inline-pop-leave-active {
  transition:
    opacity 0.16s cubic-bezier(0.22, 1, 0.36, 1),
    transform 0.18s cubic-bezier(0.22, 1, 0.36, 1);
}
.inline-pop-enter-from,
.inline-pop-leave-to {
  opacity: 0;
  transform: scale(0.92);
}

.popover-pop-enter-active {
  transition:
    opacity 0.15s cubic-bezier(0.22, 1, 0.36, 1),
    transform 0.17s cubic-bezier(0.22, 1, 0.36, 1);
  transform-origin: top right;
}
.popover-pop-leave-active {
  transition: opacity 0.1s ease-in, transform 0.1s ease-in;
  transform-origin: top right;
}
.popover-pop-enter-from,
.popover-pop-leave-to {
  opacity: 0;
  transform: translateY(-4px) scale(0.97);
}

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
