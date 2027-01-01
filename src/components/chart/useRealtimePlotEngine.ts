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

export interface PlotContainerRefs {
  primaryContainer: Ref<HTMLDivElement | null>;
  currentContainer: Ref<HTMLDivElement | null>;
  auxContainer: Ref<HTMLDivElement | null>;
}

/**
 * 托管多轨 uPlot 实例、60fps 平滑滚屏、零分配数据缓冲、框选缩放统计及同步十字光标。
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

  let plotPrimary: uPlot | null = null;
  let plotCurrent: uPlot | null = null;
  let plotAux: uPlot | null = null;

  let cursorCanvasPrimary: HTMLCanvasElement | null = null;
  let cursorCanvasCurrent: HTMLCanvasElement | null = null;
  let cursorCanvasAux: HTMLCanvasElement | null = null;

  let isDraggingSelect = false;
  let pendingDataRefresh = false;
  let handlingSelect = false;

  // 60fps 平滑滚屏引擎状态（非响应式纯数值，零 Vue 响应式开销）
  let displayOriginT = 0;
  let lastPacketWallMs = 0;
  let lastRafWallMs = 0;
  let rafId: number | null = null;
  let singlePaintRafId: number | null = null;
  let buffersDirty = true;
  let loadedMinT = Infinity;
  let loadedEndIdx = -1;

  // 复用数据缓冲区（X 始终保存绝对采样秒数 tSec，滚屏插值帧无需逐点重写数组）
  const bufX: number[] = [0];
  const bufV: (number | null)[] = [null];
  const bufI: (number | null)[] = [null];
  const bufAux: (number | null)[] = [null];
  let renderedPoints: TelemetryPoint[] = [];

  function isRelativeRollingMode(): boolean {
    return !zoomRange.value && windowSec.value > 0;
  }

  function getStreamTimeoutMs(): number {
    const pollPeriodMs = 1000 / Math.max(2, conn.status.poll_hz || 10);
    return Math.max(850, pollPeriodMs * 2.6);
  }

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
    const cursorX = hoveredCursorXVal.value;
    const absT = cursorX !== null ? cursorX : pt.tSec;
    if (isRelativeRollingMode()) {
      const delta = absT - displayOriginT;
      return Math.abs(delta) < 0.05 ? "0s (NOW)" : `${delta.toFixed(1)}s`;
    }
    return `T+${absT.toFixed(2)}s`;
  });

  function populateFrameBuffers(originT: number) {
    const all = tel.history;
    const ch = auxChannel.value;
    buffersDirty = false;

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
      loadedMinT = Infinity;
      loadedEndIdx = -1;
      return;
    }

    const relative = isRelativeRollingMode();
    let startIdx = 0;
    let endIdx = all.length - 1;

    if (relative) {
      // 左侧多保留 4s 裕量（覆盖完整世界时间桶与边界锚点），右侧保留到最新包，减少缓冲重建频率
      const minT = originT - windowSec.value - 4;
      let lo = 0;
      let hi = all.length;
      while (lo < hi) {
        const mid = (lo + hi) >>> 1;
        if (all[mid].tSec < minT) lo = mid + 1;
        else hi = mid;
      }
      startIdx = Math.max(0, lo - 1);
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
      loadedMinT = Infinity;
      loadedEndIdx = -1;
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
      bufX[k] = pt.tSec;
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

    loadedMinT = all[startIdx].tSec;
    loadedEndIdx = endIdx;
  }

  function getPrimaryAlignedData(): uPlot.AlignedData {
    return trackLayout.value === "split" ? [bufX, bufV] : [bufX, bufV, bufI];
  }

  function computeXRange(): [number, number] {
    if (zoomRange.value) return [zoomRange.value.min, zoomRange.value.max];
    if (windowSec.value > 0) return [displayOriginT - windowSec.value, displayOriginT];
    const all = tel.history;
    if (all.length === 0) return [0, 10];
    const lo = Math.min(all[0].tSec, 0);
    const hi = Math.max(all[all.length - 1].tSec, lo + 5);
    return [lo, hi];
  }

  function clearSelectBox(u: uPlot | null) {
    u?.setSelect({ left: 0, top: 0, width: 0, height: 0 }, false);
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
      lo === hi || Math.abs(cursorXVal - xArr[lo]) <= Math.abs(xArr[hi] - cursorXVal) ? lo : hi;
    if (nearestIdx < 0 || nearestIdx >= renderedPoints.length) {
      hoveredPoint.value = null;
      hoveredCursorXVal.value = null;
      return;
    }
    hoveredPoint.value = renderedPoints[nearestIdx];
    hoveredCursorXVal.value = cursorXVal;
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

      if (selWidth < 8 || tel.history.length < 2) return;

      const rawMin = u.posToVal(left, "x");
      const rawMax = u.posToVal(left + selWidth, "x");
      const minT = Math.min(rawMin, rawMax);
      const maxT = Math.max(rawMin, rawMax);
      if (!Number.isFinite(minT) || !Number.isFinite(maxT) || maxT - minT < 0.05) {
        return;
      }

      const stats = computeSelectionStats(tel.history, minT, maxT);
      if (!stats) {
        ctrl.notify("框选区间内不足 2 个采样点，已保持当前视图", "warn");
        return;
      }

      stopSmoothLoop();
      zoomRange.value = { min: minT, max: maxT };
      selectionStats.value = stats;
      statsCollapsed.value = false;
      buffersDirty = true;
      paintNow(true);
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
      if (zoomRange.value) resetZoom();
    });
  }

  function makeFactoryCtx(getOverlay: () => HTMLCanvasElement | null): PlotFactoryContext {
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
      onDrawDots: (u) => drawCursorDots(u, getOverlay(), darkMode()),
      onCursorMove: syncHoveredPoint,
      onSelect: handleTrackSelect,
    };
  }

  function destroyPlots() {
    plotPrimary?.destroy();
    plotPrimary = null;
    cursorCanvasPrimary = null;
    plotCurrent?.destroy();
    plotCurrent = null;
    cursorCanvasCurrent = null;
    plotAux?.destroy();
    plotAux = null;
    cursorCanvasAux = null;
  }

  function createPrimaryPlot() {
    plotPrimary?.destroy();
    plotPrimary = null;
    cursorCanvasPrimary = null;
    if (!containers.primaryContainer.value) return;
    const opts = buildPrimaryPlotOptions(
      containers.primaryContainer.value,
      makeFactoryCtx(() => cursorCanvasPrimary)
    );
    plotPrimary = new uPlot(opts, getPrimaryAlignedData(), containers.primaryContainer.value);
    cursorCanvasPrimary = mountCursorOverlay(plotPrimary);
    attachOverListeners(plotPrimary);
  }

  function createCurrentPlot() {
    plotCurrent?.destroy();
    plotCurrent = null;
    cursorCanvasCurrent = null;
    if (trackLayout.value !== "split" || !containers.currentContainer.value) return;
    const opts = buildCurrentPlotOptions(
      containers.currentContainer.value,
      makeFactoryCtx(() => cursorCanvasCurrent)
    );
    plotCurrent = new uPlot(opts, [bufX, bufI], containers.currentContainer.value);
    cursorCanvasCurrent = mountCursorOverlay(plotCurrent);
    attachOverListeners(plotCurrent);
  }

  function createAuxPlot() {
    plotAux?.destroy();
    plotAux = null;
    cursorCanvasAux = null;
    if (!showAuxTrack.value || !containers.auxContainer.value) return;
    const opts = buildAuxPlotOptions(
      containers.auxContainer.value,
      makeFactoryCtx(() => cursorCanvasAux)
    );
    plotAux = new uPlot(opts, [bufX, bufAux], containers.auxContainer.value);
    cursorCanvasAux = mountCursorOverlay(plotAux);
    attachOverListeners(plotAux);
  }

  function applyZoomScales() {
    if (!zoomRange.value) return;
    const r = { min: zoomRange.value.min, max: zoomRange.value.max };
    plotPrimary?.setScale("x", r);
    plotCurrent?.setScale("x", r);
    plotAux?.setScale("x", r);
  }

  function recreatePlots() {
    const all = tel.history;
    displayOriginT = all.length > 0 ? all[all.length - 1].tSec : 0;
    populateFrameBuffers(displayOriginT);
    createPrimaryPlot();
    createCurrentPlot();
    createAuxPlot();
    if (zoomRange.value) applyZoomScales();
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

  function paintNow(forceDataRefresh = false) {
    if (isDraggingSelect) {
      pendingDataRefresh = true;
      return;
    }

    const all = tel.history;
    const relative = isRelativeRollingMode();
    const needBufferRebuild =
      forceDataRefresh ||
      buffersDirty ||
      (all.length > 0 && loadedEndIdx !== all.length - 1) ||
      (relative &&
        all.length > 0 &&
        loadedMinT > all[0].tSec &&
        displayOriginT - windowSec.value - 1 < loadedMinT);

    const [xMin, xMax] = computeXRange();
    const xRange = { min: xMin, max: xMax };

    if (needBufferRebuild) {
      populateFrameBuffers(displayOriginT);
      const primaryData = getPrimaryAlignedData();
      plotPrimary?.batch(() => {
        plotPrimary?.setData(primaryData, false);
        plotPrimary?.setScale("x", xRange);
      });
      plotCurrent?.batch(() => {
        plotCurrent?.setData([bufX, bufI], false);
        plotCurrent?.setScale("x", xRange);
      });
      plotAux?.batch(() => {
        plotAux?.setData([bufX, bufAux], false);
        plotAux?.setScale("x", xRange);
      });
    } else {
      // 插值滚屏帧（5/6 帧）跳过数组拷贝与 setData，直接通过 batch + setScale("x") 同步 vsync 亚像素平移
      plotPrimary?.batch(() => plotPrimary?.setScale("x", xRange));
      plotCurrent?.batch(() => plotCurrent?.setScale("x", xRange));
      plotAux?.batch(() => plotAux?.setScale("x", xRange));
    }
  }

  function scheduleSinglePaint() {
    if (singlePaintRafId !== null) return;
    singlePaintRafId = requestAnimationFrame(() => {
      singlePaintRafId = null;
      paintNow(true);
    });
  }

  function smoothTick(nowMs: number) {
    rafId = null;
    if (visibility.value === "hidden" || tel.paused || !isRelativeRollingMode() || isDraggingSelect) {
      lastRafWallMs = 0;
      return;
    }

    const all = tel.history;
    if (all.length === 0) {
      displayOriginT = 0;
      paintNow(true);
      return;
    }

    const latestT = all[all.length - 1].tSec;
    const firstT = all[0].tSec;
    const dt =
      lastRafWallMs > 0 ? Math.min(0.05, Math.max(0.001, (nowMs - lastRafWallMs) / 1000)) : 0.016;
    lastRafWallMs = nowMs;

    const pollHz = Math.max(2, conn.status.poll_hz || 10);
    const pollPeriod = 1 / pollHz;
    const sincePacketSec = Math.max(0, (nowMs - lastPacketWallMs) / 1000);
    const streaming = nowMs - lastPacketWallMs < getStreamTimeoutMs() && all.length >= 2;

    // 连续墙钟外推 + 1.6× 采样周期防抖缓冲：彻底消除 10Hz 数据包间隙导致的 0.5x~1.5x 速度脉动
    const lagSec = streaming ? Math.min(0.5, Math.max(0.12, pollPeriod * 1.6)) : 0;
    const estimatedLiveT = streaming
      ? latestT + Math.min(sincePacketSec, pollPeriod * 1.5)
      : latestT;
    const targetT = Math.max(firstT, estimatedLiveT - lagSec);

    if (Math.abs(targetT - displayOriginT) > 1.5 || all.length < 2) {
      displayOriginT = targetT;
    } else if (streaming) {
      const nextBase = displayOriginT + dt;
      const phaseCorrection = (targetT - nextBase) * Math.min(1, 2.5 * dt);
      displayOriginT = Math.min(latestT, Math.max(firstT, nextBase + phaseCorrection));
    } else {
      const diff = latestT - displayOriginT;
      if (Math.abs(diff) < 0.003) {
        displayOriginT = latestT;
        paintNow();
        return;
      }
      displayOriginT += diff * Math.min(1, 10 * dt);
    }

    paintNow();
    rafId = requestAnimationFrame(smoothTick);
  }

  function ensureSmoothLoop() {
    if (visibility.value === "hidden" || tel.paused || !isRelativeRollingMode() || isDraggingSelect) {
      return;
    }
    if (rafId === null) {
      lastRafWallMs = 0;
      rafId = requestAnimationFrame(smoothTick);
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
    buffersDirty = true;
    paintNow(true);
    if (isRelativeRollingMode() && performance.now() - lastPacketWallMs < getStreamTimeoutMs()) {
      ensureSmoothLoop();
    }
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
    if (plotPrimary?.ctx.canvas) canvases.push(plotPrimary.ctx.canvas);
    if (trackLayout.value === "split" && plotCurrent?.ctx.canvas) {
      canvases.push(plotCurrent.ctx.canvas);
    }
    if (showAuxTrack.value && plotAux?.ctx.canvas) {
      canvases.push(plotAux.ctx.canvas);
    }
    return canvases;
  }

  function bindAutoResize(target: Ref<HTMLDivElement | null>, getPlot: () => uPlot | null) {
    let lastW = 0;
    let lastH = 0;
    useResizeObserver(target, () => {
      const p = getPlot();
      if (!p || !target.value) return;
      const { width, height } = computeContainerSize(target.value, 72);
      if (Math.abs(width - lastW) > 1 || Math.abs(height - lastH) > 1) {
        lastW = width;
        lastH = height;
        p.setSize({ width, height });
      }
    });
  }

  bindAutoResize(containers.primaryContainer, () => plotPrimary);
  bindAutoResize(containers.currentContainer, () => plotCurrent);
  bindAutoResize(containers.auxContainer, () => plotAux);

  useEventListener(window, "mouseup", () => {
    if (!isDraggingSelect) return;
    isDraggingSelect = false;
    if (pendingDataRefresh) {
      pendingDataRefresh = false;
      paintNow(true);
      if (isRelativeRollingMode() && performance.now() - lastPacketWallMs < getStreamTimeoutMs()) {
        ensureSmoothLoop();
      }
    }
  });

  watch(visibility, (state) => {
    if (state === "hidden") {
      stopSmoothLoop();
    } else if (tel.history.length > 0 && !tel.paused) {
      displayOriginT = tel.history[tel.history.length - 1].tSec;
      buffersDirty = true;
      paintNow(true);
      if (isRelativeRollingMode() && performance.now() - lastPacketWallMs < getStreamTimeoutMs()) {
        ensureSmoothLoop();
      }
    }
  });

  watch(
    () => tel.historyVersion,
    () => {
      buffersDirty = true;
      const pts = tel.history;
      if (pts.length === 0) {
        stopSmoothLoop();
        displayOriginT = 0;
        paintNow(true);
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
        buffersDirty = true;
        paintNow(true);
        if (isRelativeRollingMode() && performance.now() - lastPacketWallMs < getStreamTimeoutMs()) {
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
    buffersDirty = true;
    paintNow(true);
    if (isRelativeRollingMode() && !tel.paused && performance.now() - lastPacketWallMs < getStreamTimeoutMs()) {
      ensureSmoothLoop();
    }
  });

  watch(yScaleMode, () => paintNow(true));

  watch([showV, showI], () => {
    if (trackLayout.value !== "overlay" || !plotPrimary) return;
    plotPrimary.setSeries(1, { show: showV.value });
    plotPrimary.setSeries(2, { show: showI.value });
  });

  watch(auxChannel, () => {
    if (!showAuxTrack.value) return;
    populateFrameBuffers(displayOriginT);
    createAuxPlot();
  });

  watch([showAuxTrack, trackLayout], async () => {
    await nextTick();
    recreatePlots();
  });

  watch(darkMode, () => recreatePlots());

  onMounted(() => {
    recreatePlots();
  });

  onBeforeUnmount(() => {
    stopSmoothLoop();
    destroyPlots();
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
