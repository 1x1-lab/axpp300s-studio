import type { AlertKind } from "../types/power";

class AudioAlertEngine {
  private ctx: AudioContext | null = null;
  private muted = false;

  private ensureContext(): AudioContext | null {
    if (this.muted || typeof window === "undefined") return null;
    if (!this.ctx) {
      const AudioCtx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
      if (!AudioCtx) return null;
      this.ctx = new AudioCtx();
    }
    if (this.ctx.state === "suspended") {
      void this.ctx.resume();
    }
    return this.ctx;
  }

  setMuted(muted: boolean): void {
    this.muted = muted;
  }

  isMuted(): boolean {
    return this.muted;
  }

  private tone(
    freq: number,
    durationSec: number,
    delaySec = 0,
    type: OscillatorType = "sine",
    gainPeak = 0.14
  ): void {
    const ctx = this.ensureContext();
    if (!ctx) return;

    const now = ctx.currentTime + delaySec;
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = type;
    osc.frequency.setValueAtTime(freq, now);

    gain.gain.setValueAtTime(0.0001, now);
    gain.gain.exponentialRampToValueAtTime(gainPeak, now + 0.012);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + durationSec);

    osc.connect(gain);
    gain.connect(ctx.destination);

    osc.start(now);
    osc.stop(now + durationSec + 0.02);
  }

  /** 进入 CC 恒流限流提示音：低沉短促警示音 */
  playEnteredCc(): void {
    this.tone(440, 0.14, 0, "triangle", 0.16);
    this.tone(370, 0.16, 0.16, "triangle", 0.15);
  }

  /** 短路解除 (CC -> CV)：明快上升双音，提醒显微镜下故障点已消除 */
  playShortCleared(): void {
    this.tone(660, 0.12, 0, "sine", 0.18);
    this.tone(880, 0.14, 0.13, "sine", 0.18);
    this.tone(1174, 0.24, 0.27, "sine", 0.2);
  }

  /** 过温 / 超时 / 掉压 强告警 */
  playWarning(): void {
    this.tone(920, 0.11, 0, "sawtooth", 0.11);
    this.tone(920, 0.11, 0.15, "sawtooth", 0.11);
    this.tone(680, 0.22, 0.3, "sawtooth", 0.12);
  }

  /** 急停确认音 */
  playEmergencyStop(): void {
    this.tone(520, 0.08, 0, "square", 0.12);
    this.tone(260, 0.18, 0.09, "square", 0.12);
  }

  /** 串口连接成功：清脆航天遥测风上行双音 */
  playConnected(): void {
    this.tone(587.33, 0.11, 0, "sine", 0.15);
    this.tone(880.0, 0.2, 0.1, "sine", 0.16);
    this.tone(1174.66, 0.16, 0.1, "triangle", 0.05);
  }

  /** 主动断开连接：轻柔下行双音 */
  playDisconnected(): void {
    this.tone(523.25, 0.1, 0, "sine", 0.11);
    this.tone(392.0, 0.16, 0.09, "sine", 0.1);
  }

  /** 轻微操作确认滴答声 */
  playTick(): void {
    this.tone(1040, 0.045, 0, "sine", 0.08);
  }

  playForAlert(kind: AlertKind): void {
    switch (kind) {
      case "entered_cc":
        this.playEnteredCc();
        break;
      case "short_cleared":
        this.playShortCleared();
        break;
      case "safety_timeout":
      case "over_temp":
      case "vin_drop":
      case "disconnected":
        this.playWarning();
        break;
      case "ack_timeout":
        this.tone(320, 0.18, 0, "sawtooth", 0.09);
        break;
      case "info":
        this.playTick();
        break;
    }
  }
}

export const audioAlert = new AudioAlertEngine();
