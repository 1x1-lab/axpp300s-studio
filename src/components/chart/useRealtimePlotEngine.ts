import { useDocumentVisibility, useEventListener, useResizeObserver } from "@vueuse/core";
import { storeToRefs } from "pinia";
import uPlot from "uplot";
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Ref } from "vue";
import { useChartDisplayStore } from "../../stores/chartDisplay";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { type TelemetryPoint, useTelemetryStore } from "../../stores/telemetry";
import { drawCursorDots, mountCursorOverlay, resolveCursorBracket } from "./chartCursor";
import {
  computeContainerSize,
  computeSelectionStats,
  computeXAxisSplits,
  formatXAxisTicks,
} from "./chartMath";
import {
  buildAuxPlotOptions,
  buildCurrentPlotOptions,
  buildPrimaryPlotOptions,
  type PlotFactoryContext,
} from "./chartPlotFactory";
import type { SelectionStats } from "./chartTypes";
import { PlotFrameBuffer } from "./plotFrameBuffer";
import { SmoothTimelineClock } from "./plotSmoothClock";

export interface PlotContainerRefs {
  primaryContainer: Ref<HTMLDivElement | null>;
  currentContainer: Ref<HTMLDivElement | null>;
  auxContainer: Ref<HTMLDivElement | null>;
}

interface TrackSlot {
  plot: uPlot | null;
  cursorCanvas: HTMLCanvasElement | null;
}

/**
 * 托管多轨 uPlot 实例、60fps 平滑滚屏、框选缩放统计及同步十字光标。
 */
export function useRealtimePlotEngine(
  containers: PlotContainerRefs,
  darkMode: () => boolean
) {
  const conn = useConnectionStore();
  const tel = useTelemetryStore();
  const ctrl = useControlStore();
  const chartDisplay = useChartDisplayStore();

  const { windowSec, yScaleMode, trackLayout, showV, showI, showAuxTrack, auxChannel } =
    storeToRefs(chartDisplay);

  const visibility = useDocumentVisibility();
  const zoomRange = ref<{ min: number; max: number } | null>(null);
  const hoveredPoint = ref<TelemetryPoint | null>(null);
  const hoveredCursorXVal = ref<number | null>(null);
  const selectionStats = ref<SelectionStats | null>(null);
  const statsCollapsed = ref(false);

  const primarySlot: TrackSlot = { plot: null, cursorCanvas: null };
  const currentSlot: TrackSlot = { plot: null, cursorCanvas: null };
  const auxSlot: TrackSlot = { plot: null, cursorCanvas: null };
  const allSlots = [primarySlot, currentSlot, auxSlot];

  let isDraggingSelect = false;
  let pendingDataRefresh = false;
  let handlingSelect = false;

  const buffer = new PlotFrameBuffer();
  const isRelativeRollingMode = () => !zoomRange.value && windowSec.value > 0;

  const clock = new SmoothTimelineClock({
    getHistory: () => tel.history,
    getPollHz: () => conn.status.poll_hz,
    canRunLoop: () =>
      visibility.value !== "hidden" &&
      !tel.paused &&
      isRelativeRollingMode() &&
      !isDraggingSelect,
    onPaint: (forceDataRefresh) => paintNow(forceDataRefresh),
  });

  const latestPoint = computed<TelemetryPoint | null>(() => {
    void tel.historyVersion;
    const pts = tel.history;
    return pts.length > 0 ? pts[pts.length - 1] : null;
  });

  const readoutPoint = computed<TelemetryPoint | null>(
    () => hoveredPoint.value ?? latestPoint.value
  );

  const hoveredTimeLabel = computed(() => {
    const pt = hoveredPoint.value;
    if (!pt) return "";
    const absT = hoveredCursorXVal.value ?? pt.tSec;
    if (isRelativeRollingMode()) {
      const delta = absT - clock.displayOriginT;
      return Math.abs(delta) < 0.05 ? "0s (NOW)" : `${delta.toFixed(1)}s`;
    }
    return `T+${absT.toFixed(2)}s`;
  });

  function computeXRange(): [number, number] {
    if (zoomRange.value) return [zoomRange.value.min, zoomRange.value.max];
    if (windowSec.value > 0) {
      return [clock.displayOriginT - windowSec.value, clock.displayOriginT];
    }
    const all = tel.history;
    if (all.length === 0) return [0, 10];
    const lo = Math.min(all[0].tSec, 0);
    const hi = Math.max(all[all.length - 1].tSec, lo + 5);
    return [lo, hi];
  }

  function clearAllSelectBoxes() {
    for (const slot of allSlots) {
      slot.plot?.setSelect({ left: 0, top: 0, width: 0, height: 0 }, false);
    }
  }

  function syncHoveredPoint(u: uPlot) {
    const pts = buffer.renderedPoints;
    if (pts.length === 0) {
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
      lo === hi || Math.abs(cursorXVal - xArr[lo]) <= Math.abs(xArr[hi] - cursorXVal) ? lo : hi;
    if (nearestIdx < 0 || nearestIdx >= pts.length) {
      hoveredPoint.value = null;
      hoveredCursorXVal.value = null;
      return;
    }
    hoveredPoint.value = pts[nearestIdx];
    hoveredCursorXVal.value = cursorXVal;
  }

  function handleTrackSelect(u: uPlot) {
    if (handlingSelect) return;
    const { left, width: selWidth } = u.select;

    handlingSelect = true;
    try {
      clearAllSelectBoxes();
      if (selWidth < 8 || tel.history.length < 2) return;

      const rawMin = u.posToVal(left, "x");
      const rawMax = u.posToVal(left + selWidth, "x");
      const minT = Math.min(rawMin, rawMax);
      const maxT = Math.max(rawMin, rawMax);
      if (!Number.isFinite(minT) || !Number.isFinite(maxT) || maxT - minT < 0.05) return;

      const stats = computeSelectionStats(tel.history, minT, maxT);
      if (!stats) {
        ctrl.notify("框选区间内不足 2 个采样点，已保持当前视图", "warn");
        return;
      }

      clock.stop();
      zoomRange.value = { min: minT, max: maxT };
      selectionStats.value = stats;
      statsCollapsed.value = false;
      buffer.markDirty();
      paintNow(true);
    } finally {
      handlingSelect = false;
    }
  }

  function makeFactoryCtx(slot: TrackSlot): PlotFactoryContext {
    return {
      darkMode: darkMode(),
      trackLayout: trackLayout.value,
      showAuxTrack: showAuxTrack.value,
      auxChannel: auxChannel.value,
      showV: showV.value,
      showI: showI.value,
      getYScaleMode: () => yScaleMode.value,
      computeXRange,
      computeXSplits: (u, _idx, scaleMin, scaleMax, foundIncr) =>
        computeXAxisSplits(
          u,
          scaleMin,
          scaleMax,
          foundIncr,
          isRelativeRollingMode(),
          windowSec.value
        ),
      formatXTicks: (u, ticks) =>
        formatXAxisTicks(
          u,
          ticks,
          isRelativeRollingMode(),
          windowSec.value,
          zoomRange.value,
          tel.history
        ),
      onDrawDots: (u) => drawCursorDots(u, slot.cursorCanvas),
      onCursorMove: syncHoveredPoint,
      onSelect: handleTrackSelect,
    };
  }

  function destroySlot(slot: TrackSlot) {
    slot.plot?.destroy();
    slot.plot = null;
    slot.cursorCanvas = null;
  }

  function mountSlot(
    slot: TrackSlot,
    container: HTMLDivElement | null,
    buildOpts: (el: HTMLDivElement, ctx: PlotFactoryContext) => uPlot.Options,
    data: uPlot.AlignedData,
    enabled = true
  ) {
    destroySlot(slot);
    if (!enabled || !container) return;
    const plot = new uPlot(buildOpts(container, makeFactoryCtx(slot)), data, container);
    slot.plot = plot;
    slot.cursorCanvas = mountCursorOverlay(plot);
    plot.over.addEventListener("mousedown", () => {
      if (tel.history.length >= 2) isDraggingSelect = true;
    });
    plot.over.addEventListener("dblclick", () => {
      if (zoomRange.value) resetZoom();
    });
  }

  function createPrimaryPlot() {
    mountSlot(
      primarySlot,
      containers.primaryContainer.value,
      buildPrimaryPlotOptions,
      buffer.getPrimaryData(trackLayout.value)
    );
  }

  function createCurrentPlot() {
    mountSlot(
      currentSlot,
      containers.currentContainer.value,
      buildCurrentPlotOptions,
      buffer.getCurrentData(),
      trackLayout.value === "split"
    );
  }

  function createAuxPlot() {
    mountSlot(
      auxSlot,
      containers.auxContainer.value,
      buildAuxPlotOptions,
      buffer.getAuxData(),
      showAuxTrack.value
    );
  }

  function recreatePlots() {
    clock.syncToLatest();
    buffer.populate(
      tel.history,
      clock.displayOriginT,
      isRelativeRollingMode(),
      windowSec.value,
      auxChannel.value
    );
    createPrimaryPlot();
    createCurrentPlot();
    createAuxPlot();
    if (zoomRange.value) {
      const r = { min: zoomRange.value.min, max: zoomRange.value.max };
      for (const slot of allSlots) slot.plot?.setScale("x", r);
    }
  }

  function paintNow(forceDataRefresh = false) {
    if (isDraggingSelect) {
      pendingDataRefresh = true;
      return;
    }

    const all = tel.history;
    const relative = isRelativeRollingMode();
    const [xMin, xMax] = computeXRange();
    const xRange = { min: xMin, max: xMax };

    if (buffer.needsRebuild(all, relative, windowSec.value, clock.displayOriginT, forceDataRefresh)) {
      buffer.populate(all, clock.displayOriginT, relative, windowSec.value, auxChannel.value);
      const entries: [TrackSlot, uPlot.AlignedData][] = [
        [primarySlot, buffer.getPrimaryData(trackLayout.value)],
        [currentSlot, buffer.getCurrentData()],
        [auxSlot, buffer.getAuxData()],
      ];
      for (const [slot, data] of entries) {
        slot.plot?.batch(() => {
          slot.plot?.setData(data, false);
          slot.plot?.setScale("x", xRange);
        });
      }
    } else {
      // 插值滚屏帧（5/6 帧）跳过数组拷贝与 setData，直接通过 batch + setScale("x") 同步 vsync 亚像素平移
      for (const slot of allSlots) {
        slot.plot?.batch(() => slot.plot?.setScale("x", xRange));
      }
    }
  }

  function resetZoom() {
    zoomRange.value = null;
    selectionStats.value = null;
    statsCollapsed.value = false;
    clearAllSelectBoxes();
    clock.resyncAndResume(() => buffer.markDirty());
  }

  function clearChartHistory() {
    tel.clearHistory();
    zoomRange.value = null;
    selectionStats.value = null;
    hoveredPoint.value = null;
    hoveredCursorXVal.value = null;
  }

  function getActiveCanvases(): HTMLCanvasElement[] {
    const canvases: HTMLCanvasElement[] = [];
    if (primarySlot.plot?.ctx.canvas) canvases.push(primarySlot.plot.ctx.canvas);
    if (trackLayout.value === "split" && currentSlot.plot?.ctx.canvas) {
      canvases.push(currentSlot.plot.ctx.canvas);
    }
    if (showAuxTrack.value && auxSlot.plot?.ctx.canvas) {
      canvases.push(auxSlot.plot.ctx.canvas);
    }
    return canvases;
  }

  const resizeTargets: [Ref<HTMLDivElement | null>, TrackSlot][] = [
    [containers.primaryContainer, primarySlot],
    [containers.currentContainer, currentSlot],
    [containers.auxContainer, auxSlot],
  ];
  for (const [target, slot] of resizeTargets) {
    let lastW = 0;
    let lastH = 0;
    useResizeObserver(target, () => {
      if (!slot.plot || !target.value) return;
      const { width, height } = computeContainerSize(target.value, 72);
      if (Math.abs(width - lastW) > 1 || Math.abs(height - lastH) > 1) {
        lastW = width;
        lastH = height;
        slot.plot.setSize({ width, height });
      }
    });
  }

  useEventListener(window, "mouseup", () => {
    if (!isDraggingSelect) return;
    isDraggingSelect = false;
    if (pendingDataRefresh) {
      pendingDataRefresh = false;
      paintNow(true);
      if (clock.isRecentlyStreaming()) clock.ensureLoop();
    }
  });

  watch(visibility, (state) => {
    if (state === "hidden") {
      clock.stop();
    } else if (tel.history.length > 0 && !tel.paused) {
      clock.resyncAndResume(() => buffer.markDirty());
    }
  });

  watch(
    () => tel.historyVersion,
    () => {
      buffer.markDirty();
      const pts = tel.history;
      if (pts.length === 0) {
        clock.stop();
        clock.displayOriginT = 0;
        paintNow(true);
        return;
      }
      clock.markPacketReceived();
      if (isRelativeRollingMode() && !tel.paused && pts.length >= 2) {
        clock.ensureLoop();
      } else {
        clock.syncToLatest();
        clock.scheduleSinglePaint();
      }
    }
  );

  watch(
    () => tel.paused,
    (paused) => {
      if (paused) {
        clock.stop();
      } else if (tel.history.length > 0) {
        clock.resyncAndResume(() => buffer.markDirty());
      }
    }
  );

  watch(windowSec, () => {
    zoomRange.value = null;
    selectionStats.value = null;
    clock.stop();
    clock.resyncAndResume(() => buffer.markDirty());
  });

  watch(yScaleMode, () => paintNow(true));

  watch([showV, showI], () => {
    if (trackLayout.value !== "overlay" || !primarySlot.plot) return;
    primarySlot.plot.setSeries(1, { show: showV.value });
    primarySlot.plot.setSeries(2, { show: showI.value });
  });

  watch(auxChannel, () => {
    if (!showAuxTrack.value) return;
    buffer.populate(
      tel.history,
      clock.displayOriginT,
      isRelativeRollingMode(),
      windowSec.value,
      auxChannel.value
    );
    createAuxPlot();
  });

  watch([showAuxTrack, trackLayout], async () => {
    await nextTick();
    recreatePlots();
  });

  watch(darkMode, () => recreatePlots(), { flush: "post" });

  onMounted(() => recreatePlots());

  onBeforeUnmount(() => {
    clock.stop();
    for (const slot of allSlots) destroySlot(slot);
  });

  return {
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
  };
}
