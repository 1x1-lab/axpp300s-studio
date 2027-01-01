import uPlot from "uplot";
import type { ChartAuxChannel, ChartTrackLayout, ChartYScaleMode } from "../../types/power";
import {
  calcAdaptiveRange,
  computeContainerSize,
  formatAuxTicks,
  formatCurrentTicks,
  formatVoltageTicks,
  getThemeColors,
} from "./chartMath";
import { createSmoothLinearPath } from "./chartPaths";
import { SYNC_KEY, Y_AXIS_SIZE } from "./chartTypes";

const MONO_AXIS_FONT = '11px "JetBrains Mono", Consolas, monospace';
const SMOOTH_LINEAR_PATH = createSmoothLinearPath();

export interface PlotFactoryContext {
  darkMode: boolean;
  trackLayout: ChartTrackLayout;
  showAuxTrack: boolean;
  auxChannel: ChartAuxChannel;
  showV: boolean;
  showI: boolean;
  getYScaleMode: () => ChartYScaleMode;
  computeXRange: () => [number, number];
  computeXSplits: (
    u: uPlot,
    axisIdx: number,
    scaleMin: number,
    scaleMax: number,
    foundIncr: number
  ) => number[];
  formatXTicks: (u: uPlot, ticks: number[]) => string[];
  onDrawDots: (u: uPlot) => void;
  onCursorMove: (u: uPlot) => void;
  onSelect: (u: uPlot) => void;
}

function buildXAxis(
  ctx: PlotFactoryContext,
  showBottomLabels: boolean
): uPlot.Axis {
  const c = getThemeColors(ctx.darkMode);
  return {
    show: true,
    stroke: c.axisStroke,
    font: MONO_AXIS_FONT,
    space: 44,
    size: showBottomLabels ? 24 : 0,
    gap: showBottomLabels ? 4 : 0,
    splits: ctx.computeXSplits,
    grid: { stroke: c.gridStroke, width: 1 },
    ticks: { show: showBottomLabels, stroke: c.gridStroke, size: 4 },
    values: showBottomLabels ? ctx.formatXTicks : () => [],
  };
}

function buildSharedHooks(ctx: PlotFactoryContext): uPlot.Hooks.Arrays {
  return {
    draw: [(u) => ctx.onDrawDots(u)],
    setSize: [(u) => ctx.onDrawDots(u)],
    setCursor: [
      (u) => {
        ctx.onCursorMove(u);
        ctx.onDrawDots(u);
      },
    ],
    setSelect: [(u) => ctx.onSelect(u)],
  };
}

function buildCursor(scaleKey: string): uPlot.Cursor {
  return {
    drag: { x: true, y: false, setScale: false, dist: 8 },
    points: { show: false },
    sync: {
      key: SYNC_KEY,
      setSeries: false,
      scales: ["x", scaleKey],
      match: [(own, ext) => own === ext, (own, ext) => own === ext],
    },
  };
}

export function buildPrimaryPlotOptions(
  el: HTMLDivElement,
  ctx: PlotFactoryContext
): uPlot.Options {
  const isSplit = ctx.trackLayout === "split";
  const hasBottomAxis = !isSplit && !ctx.showAuxTrack;
  const { width, height } = computeContainerSize(el, 72);
  const c = getThemeColors(ctx.darkMode);

  return {
    width,
    height,
    padding: isSplit ? [6, 12, 4, 6] : [8, 8, 4, 6],
    legend: { show: false },
    cursor: buildCursor("v"),
    scales: isSplit
      ? {
          x: { time: false, range: ctx.computeXRange },
          v: {
            range: (_u, dataMin, dataMax) =>
              calcAdaptiveRange(ctx.getYScaleMode(), dataMin, dataMax, {
                idleRange: [0, 5],
                zeroMinFloor: 0.5,
                tightMinHalfSpan: 0.05,
                headroom: 1.18,
              }),
          },
        }
      : {
          x: { time: false, range: ctx.computeXRange },
          v: {
            range: (_u, dataMin, dataMax) =>
              calcAdaptiveRange(ctx.getYScaleMode(), dataMin, dataMax, {
                idleRange: [0, 5],
                zeroMinFloor: 0.5,
                tightMinHalfSpan: 0.05,
                headroom: 1.15,
                tightBias: "upper",
              }),
          },
          i: {
            range: (_u, dataMin, dataMax) =>
              calcAdaptiveRange(ctx.getYScaleMode(), dataMin, dataMax, {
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
          buildXAxis(ctx, false),
          {
            scale: "v",
            stroke: c.colV,
            font: MONO_AXIS_FONT,
            grid: { stroke: c.gridStroke, width: 1 },
            ticks: { stroke: c.gridStroke, size: 4 },
            size: Y_AXIS_SIZE,
            values: formatVoltageTicks,
          },
        ]
      : [
          buildXAxis(ctx, hasBottomAxis),
          {
            scale: "v",
            stroke: c.colV,
            font: MONO_AXIS_FONT,
            grid: { stroke: c.gridStroke, width: 1 },
            ticks: { stroke: c.gridStroke, size: 4 },
            size: Y_AXIS_SIZE,
            values: formatVoltageTicks,
          },
          {
            side: 1,
            scale: "i",
            stroke: c.colI,
            font: MONO_AXIS_FONT,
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
            width: 1.5,
            cap: "round",
            pxAlign: 0,
            paths: SMOOTH_LINEAR_PATH,
            show: true,
          },
        ]
      : [
          { label: "时间" },
          {
            label: "V",
            scale: "v",
            stroke: c.colV,
            width: 1.5,
            cap: "round",
            pxAlign: 0,
            paths: SMOOTH_LINEAR_PATH,
            show: ctx.showV,
          },
          {
            label: "I",
            scale: "i",
            stroke: c.colI,
            fill: c.fillI,
            width: 1.5,
            cap: "round",
            pxAlign: 0,
            paths: SMOOTH_LINEAR_PATH,
            show: ctx.showI,
          },
        ],
    hooks: buildSharedHooks(ctx),
  };
}

export function buildCurrentPlotOptions(
  el: HTMLDivElement,
  ctx: PlotFactoryContext
): uPlot.Options {
  const hasBottomAxis = !ctx.showAuxTrack;
  const { width, height } = computeContainerSize(el, 72);
  const c = getThemeColors(ctx.darkMode);

  return {
    width,
    height,
    padding: [6, 12, 4, 6],
    legend: { show: false },
    cursor: buildCursor("i"),
    scales: {
      x: { time: false, range: ctx.computeXRange },
      i: {
        range: (_u, dataMin, dataMax) =>
          calcAdaptiveRange(ctx.getYScaleMode(), dataMin, dataMax, {
            idleRange: [0, 0.5],
            zeroMinFloor: 0.05,
            tightMinHalfSpan: 0.005,
            headroom: 1.2,
          }),
      },
    },
    axes: [
      buildXAxis(ctx, hasBottomAxis),
      {
        scale: "i",
        stroke: c.colI,
        font: MONO_AXIS_FONT,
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
        width: 1.5,
        cap: "round",
        pxAlign: 0,
        paths: SMOOTH_LINEAR_PATH,
        show: true,
      },
    ],
    hooks: buildSharedHooks(ctx),
  };
}

export function buildAuxPlotOptions(
  el: HTMLDivElement,
  ctx: PlotFactoryContext
): uPlot.Options {
  const isSplit = ctx.trackLayout === "split";
  const { width, height } = computeContainerSize(el, 72);
  const c = getThemeColors(ctx.darkMode);
  const ch = ctx.auxChannel;
  const strokeColor = ch === "r" ? c.colR : ch === "p" ? c.colP : c.colT;
  const label = ch === "r" ? "R" : ch === "p" ? "P" : "T";

  const axes: uPlot.Axis[] = [
    buildXAxis(ctx, true),
    {
      scale: "aux",
      stroke: strokeColor,
      font: MONO_AXIS_FONT,
      grid: { stroke: c.gridStroke, width: 1 },
      ticks: { stroke: c.gridStroke, size: 4 },
      size: Y_AXIS_SIZE,
      values: (_u, ticks) => formatAuxTicks(ch, ticks),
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

  return {
    width,
    height,
    padding: isSplit ? [6, 12, 4, 6] : [8, 8, 4, 6],
    legend: { show: false },
    cursor: buildCursor("aux"),
    scales: {
      x: { time: false, range: ctx.computeXRange },
      aux: {
        range: (_u, dataMin, dataMax) => {
          if (ch === "r") {
            return calcAdaptiveRange(ctx.getYScaleMode(), dataMin, dataMax, {
              idleRange: [0, 20],
              zeroMinFloor: 2,
              tightMinHalfSpan: 0.2,
              headroom: 1.2,
            });
          }
          if (ch === "p") {
            return calcAdaptiveRange(ctx.getYScaleMode(), dataMin, dataMax, {
              idleRange: [0, 5],
              zeroMinFloor: 0.5,
              tightMinHalfSpan: 0.05,
              headroom: 1.2,
            });
          }
          return calcAdaptiveRange(ctx.getYScaleMode(), dataMin, dataMax, {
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
        width: 1.35,
        cap: "round",
        pxAlign: 0,
        paths: SMOOTH_LINEAR_PATH,
        show: true,
      },
    ],
    hooks: buildSharedHooks(ctx),
  };
}
