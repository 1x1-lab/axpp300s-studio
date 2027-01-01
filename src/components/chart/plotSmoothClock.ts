import type { TelemetryPoint } from "../../stores/telemetry";

export interface SmoothClockHost {
  getHistory: () => TelemetryPoint[];
  getPollHz: () => number;
  canRunLoop: () => boolean;
  onPaint: (forceDataRefresh: boolean) => void;
}

/**
 * 60fps 平滑滚屏时间轴控制器（非响应式纯数值状态，零 Vue 响应式开销）。
 * 采用连续墙钟外推 + 1.6× 采样周期阻尼锁相环，消除低频采样包间隙的速度脉动。
 */
export class SmoothTimelineClock {
  displayOriginT = 0;
  private lastPacketWallMs = 0;
  private lastRafWallMs = 0;
  private rafId: number | null = null;
  private singlePaintRafId: number | null = null;

  constructor(private readonly host: SmoothClockHost) {}

  getStreamTimeoutMs(): number {
    const pollPeriodMs = 1000 / Math.max(2, this.host.getPollHz() || 10);
    return Math.max(850, pollPeriodMs * 2.6);
  }

  isRecentlyStreaming(nowMs = performance.now()): boolean {
    return nowMs - this.lastPacketWallMs < this.getStreamTimeoutMs();
  }

  markPacketReceived(nowMs = performance.now()) {
    this.lastPacketWallMs = nowMs;
  }

  syncToLatest() {
    const all = this.host.getHistory();
    this.displayOriginT = all.length > 0 ? all[all.length - 1].tSec : 0;
  }

  stop() {
    if (this.rafId !== null) {
      cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
    if (this.singlePaintRafId !== null) {
      cancelAnimationFrame(this.singlePaintRafId);
      this.singlePaintRafId = null;
    }
    this.lastRafWallMs = 0;
  }

  scheduleSinglePaint() {
    if (this.singlePaintRafId !== null) return;
    this.singlePaintRafId = requestAnimationFrame(() => {
      this.singlePaintRafId = null;
      this.host.onPaint(true);
    });
  }

  ensureLoop() {
    if (!this.host.canRunLoop()) return;
    if (this.rafId === null) {
      this.lastRafWallMs = 0;
      this.rafId = requestAnimationFrame(this.tick);
    }
  }

  /** 将时间轴重置到最新采样点、强制重绘，若数据流仍在活跃则恢复 60fps 滚屏 */
  resyncAndResume(beforePaint?: () => void) {
    this.syncToLatest();
    beforePaint?.();
    this.host.onPaint(true);
    if (this.isRecentlyStreaming()) {
      this.ensureLoop();
    }
  }

  private tick = (nowMs: number) => {
    this.rafId = null;
    if (!this.host.canRunLoop()) {
      this.lastRafWallMs = 0;
      return;
    }

    const all = this.host.getHistory();
    if (all.length === 0) {
      this.displayOriginT = 0;
      this.host.onPaint(true);
      return;
    }

    const latestT = all[all.length - 1].tSec;
    const firstT = all[0].tSec;
    const dt =
      this.lastRafWallMs > 0
        ? Math.min(0.05, Math.max(0.001, (nowMs - this.lastRafWallMs) / 1000))
        : 0.016;
    this.lastRafWallMs = nowMs;

    const pollHz = Math.max(2, this.host.getPollHz() || 10);
    const pollPeriod = 1 / pollHz;
    const sincePacketSec = Math.max(0, (nowMs - this.lastPacketWallMs) / 1000);
    const streaming = this.isRecentlyStreaming(nowMs) && all.length >= 2;

    const lagSec = streaming ? Math.min(0.5, Math.max(0.12, pollPeriod * 1.6)) : 0;
    const estimatedLiveT = streaming
      ? latestT + Math.min(sincePacketSec, pollPeriod * 1.5)
      : latestT;
    const targetT = Math.max(firstT, estimatedLiveT - lagSec);

    if (Math.abs(targetT - this.displayOriginT) > 1.5 || all.length < 2) {
      this.displayOriginT = targetT;
    } else if (streaming) {
      const nextBase = this.displayOriginT + dt;
      const phaseCorrection = (targetT - nextBase) * Math.min(1, 2.5 * dt);
      this.displayOriginT = Math.min(latestT, Math.max(firstT, nextBase + phaseCorrection));
    } else {
      const diff = latestT - this.displayOriginT;
      if (Math.abs(diff) < 0.003) {
        this.displayOriginT = latestT;
        this.host.onPaint(false);
        return;
      }
      this.displayOriginT += diff * Math.min(1, 10 * dt);
    }

    this.host.onPaint(false);
    this.rafId = requestAnimationFrame(this.tick);
  };
}
