import { defineStore } from "pinia";
import { computed, ref, shallowRef, triggerRef } from "vue";
import { toast } from "vue-sonner";
import { audioAlert } from "../services/audioAlert";
import { tauriApi } from "../services/tauriApi";
import type { AlertEvent, AlertKind, TelemetryPacket } from "../types/power";
import { fmtTimeSec } from "../utils/format";

export interface TelemetryPoint {
  tSec: number; // 相对采样起点秒数
  timestampMs: number;
  voltageV: number;
  currentA: number;
  powerW: number;
  resistanceOhm: number | null;
  tempC: number;
  vinV: number;
  mode: "CV" | "CC";
  outputOn: boolean;
}

const MAX_POINTS = 18000; // 10Hz 下可连续缓存 30 分钟

export const useTelemetryStore = defineStore("telemetry", () => {
  const latest = ref<TelemetryPacket | null>(null);
  const history = shallowRef<TelemetryPoint[]>([]);
  const historyVersion = ref(0);
  const paused = ref(false);
  const alerts = ref<AlertEvent[]>([]);
  const muted = ref(false);
  const startTimeMs = ref<number | null>(null);
  const shortClearedFlash = ref(false);
  const peakCurrentA = ref(0);
  const peakPowerW = ref(0);
  const minResistanceOhm = ref<number | null>(null);
  let flashTimer: ReturnType<typeof setTimeout> | null = null;
  let alertToastSeq = 1;
  const lastAlertToastByKind = new Map<AlertKind, { id: string; timestampMs: number }>();

  const voltageV = computed(() => (latest.value ? latest.value.voltage_mv / 1000 : 0));
  const currentA = computed(() => (latest.value ? latest.value.current_ma / 1000 : 0));
  const powerW = computed(() => (latest.value ? latest.value.power_10mw / 100 : 0));
  const inputVoltageV = computed(() => (latest.value ? latest.value.input_voltage_10mv / 100 : 0));
  const tempC = computed(() => (latest.value ? latest.value.temp_01c / 10 : 0));
  const resistanceOhm = computed(() => latest.value?.resistance_ohm ?? null);
  const outputOn = computed(() => latest.value?.output_on ?? false);
  const mode = computed(() => latest.value?.mode ?? "CV");

  const shortDiagnosis = computed(() => {
    if (!latest.value || !latest.value.output_on) {
      return {
        level: "idle" as const,
        label: "输出关闭",
        hint: "就绪，开启输出后自动实时测算等效阻抗",
      };
    }
    const r = latest.value.resistance_ohm;
    if (r === null) {
      return {
        level: "open" as const,
        label: "开路 / 空载 (<5mA)",
        hint: "当前无明显电流回路，板卡未上电或无短路",
      };
    }
    if (r < 1.0) {
      return {
        level: "dead_short" as const,
        label: `死短路 (${r.toFixed(2)} Ω)`,
        hint: "典型 MLCC 击穿 / MOSFET 穿透 / 焊锡连锡，适合脉冲烧机定位热源",
      };
    }
    if (r < 15.0) {
      return {
        level: "partial_short" as const,
        label: `低阻短路 / 严重漏电 (${r.toFixed(2)} Ω)`,
        hint: "疑似芯片引脚击穿、LDO/DC-DC 内部损坏或局部低阻",
      };
    }
    return {
      level: "normal" as const,
      label: `阻值正常 (${r.toFixed(1)} Ω)`,
      hint: latest.value.mode === "CC" ? "处于限流状态，但阻值偏高，可适当提高限流值" : "稳压供电正常",
    };
  });

  function pushTelemetry(pkt: TelemetryPacket) {
    latest.value = pkt;

    if (pkt.output_on) {
      const iA = pkt.current_ma / 1000;
      const pW = pkt.power_10mw / 100;
      if (iA > peakCurrentA.value) peakCurrentA.value = iA;
      if (pW > peakPowerW.value) peakPowerW.value = pW;
      if (pkt.resistance_ohm !== null) {
        if (minResistanceOhm.value === null || pkt.resistance_ohm < minResistanceOhm.value) {
          minResistanceOhm.value = pkt.resistance_ohm;
        }
      }
    }

    if (paused.value) return;

    if (startTimeMs.value === null) {
      startTimeMs.value = pkt.timestamp_ms;
    }

    const pt: TelemetryPoint = {
      tSec: (pkt.timestamp_ms - startTimeMs.value) / 1000,
      timestampMs: pkt.timestamp_ms,
      voltageV: pkt.voltage_mv / 1000,
      currentA: pkt.current_ma / 1000,
      powerW: pkt.power_10mw / 100,
      resistanceOhm: pkt.resistance_ohm,
      tempC: pkt.temp_01c / 10,
      vinV: pkt.input_voltage_10mv / 100,
      mode: pkt.mode,
      outputOn: pkt.output_on,
    };

    // 原地 O(1) 追加 + 批量裁剪，避免每帧 10/20Hz 对上万点执行 .slice() 全量数组拷贝导致 GC 掉帧
    const arr = history.value;
    arr.push(pt);
    if (arr.length > MAX_POINTS + 512) {
      arr.splice(0, arr.length - MAX_POINTS);
    }
    triggerRef(history);
    historyVersion.value++;
  }

  function pushAlert(ev: AlertEvent) {
    alerts.value = [ev, ...alerts.value].slice(0, 60);
    audioAlert.playForAlert(ev.kind);

    // 同类极短间隔（<1.5s）复用同一 toast id 原地刷新，避免短时间重复刷屏
    const prev = lastAlertToastByKind.get(ev.kind);
    const toastId =
      prev && ev.timestamp_ms - prev.timestampMs < 1500
        ? prev.id
        : `alert-${ev.kind}-${alertToastSeq++}`;
    lastAlertToastByKind.set(ev.kind, { id: toastId, timestampMs: ev.timestamp_ms });

    const duration =
      ev.kind === "short_cleared" ||
      ev.kind === "safety_timeout" ||
      ev.kind === "over_temp" ||
      ev.kind === "disconnected"
        ? 8000
        : 4800;

    const opts = {
      id: toastId,
      description: `${ev.message} · ${fmtTimeSec(ev.timestamp_ms)}`,
      duration,
    };

    switch (ev.kind) {
      case "short_cleared":
        toast.success(ev.title, opts);
        break;
      case "safety_timeout":
      case "over_temp":
      case "disconnected":
        toast.error(ev.title, opts);
        break;
      case "entered_cc":
      case "vin_drop":
      case "ack_timeout":
        toast.warning(ev.title, opts);
        break;
      default:
        toast.info(ev.title, opts);
        break;
    }

    if (ev.kind === "short_cleared") {
      shortClearedFlash.value = true;
      if (flashTimer) clearTimeout(flashTimer);
      flashTimer = setTimeout(() => {
        shortClearedFlash.value = false;
      }, 6000);
    }
  }

  function toggleMute() {
    muted.value = !muted.value;
    audioAlert.setMuted(muted.value);
  }

  function clearHistory() {
    history.value = [];
    startTimeMs.value = null;
    historyVersion.value++;
  }

  function clearAlerts() {
    alerts.value = [];
  }

  function resetPeaks() {
    peakCurrentA.value = 0;
    peakPowerW.value = 0;
    minResistanceOhm.value = null;
  }

  async function resetEnergy() {
    resetPeaks();
    await tauriApi.resetEnergyCounters();
  }

  function buildCsv(): string {
    const header = [
      "Time(ISO)",
      "Elapsed(s)",
      "Vout(V)",
      "Iout(A)",
      "Pout(W)",
      "R_eq(Ohm)",
      "Vin(V)",
      "Temp(C)",
      "Mode",
      "Output",
    ].join(",");

    const lines = history.value.map((p) => {
      const iso = new Date(p.timestampMs).toISOString();
      const r = p.resistanceOhm !== null ? p.resistanceOhm.toFixed(3) : "";
      return [
        iso,
        p.tSec.toFixed(3),
        p.voltageV.toFixed(3),
        p.currentA.toFixed(3),
        p.powerW.toFixed(2),
        r,
        p.vinV.toFixed(2),
        p.tempC.toFixed(1),
        p.mode,
        p.outputOn ? "ON" : "OFF",
      ].join(",");
    });

    return [header, ...lines].join("\r\n");
  }

  return {
    latest,
    history,
    historyVersion,
    paused,
    alerts,
    muted,
    shortClearedFlash,
    peakCurrentA,
    peakPowerW,
    minResistanceOhm,
    voltageV,
    currentA,
    powerW,
    inputVoltageV,
    tempC,
    resistanceOhm,
    outputOn,
    mode,
    shortDiagnosis,
    pushTelemetry,
    pushAlert,
    toggleMute,
    clearHistory,
    clearAlerts,
    resetPeaks,
    resetEnergy,
    buildCsv,
  };
});
