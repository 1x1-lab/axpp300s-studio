import type uPlot from "uplot";
import type { TelemetryPoint } from "../../stores/telemetry";
import type { ChartAuxChannel, ChartTrackLayout } from "../../types/power";

/**
 * 零分配复用的多轨遥测数据缓冲区。
 * X 轴始终保存绝对采样秒数 tSec，滚屏插值帧无需逐点重写数组。
 */
export class PlotFrameBuffer {
  readonly bufX: number[] = [0];
  readonly bufV: (number | null)[] = [null];
  readonly bufI: (number | null)[] = [null];
  readonly bufAux: (number | null)[] = [null];
  renderedPoints: TelemetryPoint[] = [];

  dirty = true;
  loadedMinT = Infinity;
  loadedEndIdx = -1;

  markDirty() {
    this.dirty = true;
  }

  private resetEmpty() {
    this.bufX.length = 1;
    this.bufV.length = 1;
    this.bufI.length = 1;
    this.bufAux.length = 1;
    this.bufX[0] = 0;
    this.bufV[0] = null;
    this.bufI[0] = null;
    this.bufAux[0] = null;
    this.renderedPoints = [];
    this.loadedMinT = Infinity;
    this.loadedEndIdx = -1;
  }

  needsRebuild(
    all: TelemetryPoint[],
    relative: boolean,
    windowSec: number,
    originT: number,
    force: boolean
  ): boolean {
    return (
      force ||
      this.dirty ||
      (all.length > 0 && this.loadedEndIdx !== all.length - 1) ||
      (relative &&
        all.length > 0 &&
        this.loadedMinT > all[0].tSec &&
        originT - windowSec - 1 < this.loadedMinT)
    );
  }

  populate(
    all: TelemetryPoint[],
    originT: number,
    relative: boolean,
    windowSec: number,
    auxChannel: ChartAuxChannel
  ) {
    this.dirty = false;
    if (all.length === 0) {
      this.resetEmpty();
      return;
    }

    let startIdx = 0;
    const endIdx = all.length - 1;

    if (relative) {
      // 左侧多保留 4s 裕量（覆盖完整世界时间桶与边界锚点），右侧保留到最新包，减少缓冲重建频率
      const minT = originT - windowSec - 4;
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
      this.resetEmpty();
      return;
    }

    this.bufX.length = count;
    this.bufV.length = count;
    this.bufI.length = count;
    this.bufAux.length = count;
    this.renderedPoints.length = count;

    for (let k = 0; k < count; k++) {
      const pt = all[startIdx + k];
      this.renderedPoints[k] = pt;
      this.bufX[k] = pt.tSec;
      this.bufV[k] = pt.voltageV;
      this.bufI[k] = pt.currentA;
      if (auxChannel === "r") {
        this.bufAux[k] = pt.resistanceOhm !== null ? Math.min(pt.resistanceOhm, 200) : null;
      } else if (auxChannel === "p") {
        this.bufAux[k] = pt.powerW;
      } else {
        this.bufAux[k] = pt.tempC;
      }
    }

    this.loadedMinT = all[startIdx].tSec;
    this.loadedEndIdx = endIdx;
  }

  getPrimaryData(trackLayout: ChartTrackLayout): uPlot.AlignedData {
    return trackLayout === "split" ? [this.bufX, this.bufV] : [this.bufX, this.bufV, this.bufI];
  }

  getCurrentData(): uPlot.AlignedData {
    return [this.bufX, this.bufI];
  }

  getAuxData(): uPlot.AlignedData {
    return [this.bufX, this.bufAux];
  }
}
