import uPlot from "uplot";
import type { TelemetryPoint } from "../../stores/telemetry";
import type { ChartAuxChannel, ChartWindowSec, ChartYScaleMode } from "../../types/power";
import type { ChartThemeColors, SelectionStats } from "./chartTypes";

function readCssToken(style: CSSStyleDeclaration | null, name: string, fallback: string): string {
  const val = style?.getPropertyValue(name).trim();
  return val || fallback;
}

/**
 * 统一从 Less 皮肤令牌（src/styles/tokens.less 中的 --chart-* CSS 变量）读取图表与 Canvas 配色及字体，
 * 确保后续定制皮肤时 Canvas 波形、网格、游标光晕与 PNG 导出同步生效。
 */
export function getThemeColors(): ChartThemeColors {
  const style =
    typeof document !== "undefined" ? getComputedStyle(document.documentElement) : null;
  return {
    bg: readCssToken(style, "--chart-bg", "Canvas"),
    divider: readCssToken(style, "--chart-divider", "GrayText"),
    axisFont: readCssToken(style, "--chart-font", "11px monospace"),
    axisStroke: readCssToken(style, "--chart-axis", "GrayText"),
    gridStroke: readCssToken(style, "--chart-grid", "transparent"),
    colV: readCssToken(style, "--chart-v", "CanvasText"),
    colI: readCssToken(style, "--chart-i", "CanvasText"),
    fillI: readCssToken(style, "--chart-i-fill", "transparent"),
    colR: readCssToken(style, "--chart-r", "CanvasText"),
    colP: readCssToken(style, "--chart-p", "CanvasText"),
    colT: readCssToken(style, "--chart-t", "CanvasText"),
  };
}

export function computeContainerSize(el: HTMLDivElement | null, minH: number) {
  if (!el) return { width: 480, height: minH };
  return {
    width: Math.max(300, Math.floor(el.clientWidth)),
    height: Math.max(minH, Math.floor(el.clientHeight)),
  };
}

export function computeSelectionStats(
  history: TelemetryPoint[],
  minT: number,
  maxT: number
): SelectionStats | null {
  const pts = history.filter((p) => p.tSec >= minT && p.tSec <= maxT);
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

export function niceCeil(val: number, minFloor: number): number {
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

export function calcAdaptiveRange(
  yScaleMode: ChartYScaleMode,
  dataMin: number,
  dataMax: number,
  opts: {
    idleRange: [number, number];
    zeroMinFloor: number;
    tightMinHalfSpan: number;
    headroom?: number;
    tightBias?: "center" | "upper" | "lower";
  }
): [number, number] {
  const hasData = Number.isFinite(dataMin) && Number.isFinite(dataMax);
  if (!hasData) return opts.idleRange;

  const headroom = opts.headroom ?? 1.18;
  if (yScaleMode === "zero") {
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

export function getRelativeXAxisSpec(
  u: uPlot,
  windowSec: ChartWindowSec
): { gridStep: number; labelStep: number } {
  const dpr = uPlot.pxRatio || window.devicePixelRatio || 1;
  const plotWidCss = u.bbox.width > 0 ? u.bbox.width / dpr : 960;
  const narrow = plotWidCss < 640;

  if (windowSec === 30) {
    return { gridStep: 1, labelStep: narrow ? 5 : 2 };
  }
  if (windowSec === 120) {
    return { gridStep: 5, labelStep: narrow ? 20 : 10 };
  }
  if (windowSec === 600) {
    return { gridStep: 30, labelStep: narrow ? 120 : 60 };
  }
  const gridStep = Math.max(1, windowSec / 20);
  return { gridStep, labelStep: gridStep * 2 };
}

export function computeXAxisSplits(
  u: uPlot,
  scaleMin: number,
  scaleMax: number,
  foundIncr: number,
  relativeMode: boolean,
  windowSec: ChartWindowSec
): number[] {
  if (relativeMode) {
    const { gridStep } = getRelativeXAxisSpec(u, windowSec);
    const total = windowSec;
    const count = Math.round(total / gridStep);
    const origin = Number.isFinite(scaleMax) ? scaleMax : 0;
    const leftEdge = Number.isFinite(scaleMin) ? scaleMin : origin - total;
    const out: number[] = [];
    for (let k = 0; k <= count; k++) {
      if (k === 0) out.push(leftEdge);
      else if (k === count) out.push(origin);
      else out.push(origin - total + k * gridStep);
    }
    return out;
  }
  if (
    !Number.isFinite(foundIncr) ||
    foundIncr <= 0 ||
    !Number.isFinite(scaleMin) ||
    !Number.isFinite(scaleMax)
  ) {
    return [];
  }
  const start = Math.ceil(scaleMin / foundIncr - 1e-9) * foundIncr;
  const out: number[] = [];
  for (let v = start; v <= scaleMax + foundIncr * 1e-6; v += foundIncr) {
    out.push(Math.abs(v) < 1e-9 ? 0 : Number(v.toPrecision(10)));
  }
  return out;
}

export function formatXAxisTicks(
  u: uPlot,
  ticks: number[],
  relativeMode: boolean,
  windowSec: ChartWindowSec,
  zoomRange: { min: number; max: number } | null,
  history: TelemetryPoint[]
): string[] {
  if (relativeMode) {
    const { labelStep } = getRelativeXAxisSpec(u, windowSec);
    const origin = ticks.length > 0 ? ticks[ticks.length - 1] : (u.scales.x.max ?? 0);
    if (windowSec >= 600) {
      return ticks.map((t) => {
        const rounded = Math.round(t - origin);
        if (rounded === 0) return "0s";
        if (Math.abs(rounded) % labelStep !== 0) return "";
        if (rounded % 60 === 0) return `${rounded / 60}m`;
        return `${rounded}s`;
      });
    }
    return ticks.map((t) => {
      const rounded = Math.round(t - origin);
      if (rounded === 0) return "0s";
      if (Math.abs(rounded) % labelStep !== 0) return "";
      return `${rounded}s`;
    });
  }
  const span = zoomRange
    ? zoomRange.max - zoomRange.min
    : Math.max(1, history.length > 0 ? history[history.length - 1].tSec : 10);
  return ticks.map((t) => (span < 10 ? `${t.toFixed(1)}s` : `${t.toFixed(0)}s`));
}

export function formatVoltageTicks(_u: uPlot, ticks: number[]): string[] {
  if (ticks.length < 2) return ticks.map((v) => `${v.toFixed(2)}V`);
  const span = Math.abs(ticks[ticks.length - 1] - ticks[0]);
  const dec = span < 0.5 ? 3 : span < 10 ? 2 : 1;
  return ticks.map((v) => `${v.toFixed(dec)}V`);
}

export function formatCurrentTicks(_u: uPlot, ticks: number[]): string[] {
  if (ticks.length === 0) return [];
  const maxVal = Math.max(...ticks.map((v) => Math.abs(v)));
  if (maxVal > 0 && maxVal < 0.25) {
    return ticks.map((v) => `${Math.round(v * 1000)}mA`);
  }
  const span = ticks.length >= 2 ? Math.abs(ticks[ticks.length - 1] - ticks[0]) : maxVal;
  const dec = span < 0.6 ? 3 : 2;
  return ticks.map((v) => `${v.toFixed(dec)}A`);
}

export function formatAuxTicks(ch: ChartAuxChannel, ticks: number[]): string[] {
  if (ticks.length === 0) return [];
  const maxVal = Math.max(...ticks.map((v) => Math.abs(v)));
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
