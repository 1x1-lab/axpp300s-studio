import { defineStore } from "pinia";
import { ref } from "vue";
import { tauriApi } from "../services/tauriApi";
import type {
  InjectionStatus,
  MockLoadProfile,
  PulseConfig,
  RampConfig,
  SafetyGuardConfig,
} from "../types/power";
import { useControlStore } from "./control";

export const RAIL_CEILINGS = [
  { label: "0.8V Core", mv: 800 },
  { label: "1.0V Core", mv: 1000 },
  { label: "1.2V DDR/Core", mv: 1200 },
  { label: "1.8V IO", mv: 1800 },
  { label: "3.3V MCU", mv: 3300 },
  { label: "5.0V USB", mv: 5000 },
  { label: "12V Rail", mv: 12000 },
];

export const useShortDebugStore = defineStore("shortDebug", () => {
  const safety = ref<SafetyGuardConfig>({
    ceiling_lock_enabled: false,
    max_voltage_mv: 3300,
    max_current_ma: 3000,
    max_continuous_on_sec: 60,
    auto_off_on_short_cleared: true,
    cleared_resistance_ohm: 20.0,
    temp_warn_c: 65.0,
    vin_low_warn_v: 10.0,
  });

  const injection = ref<InjectionStatus>({
    mode: "idle",
    running: false,
    phase_on: false,
    current_cycle: 0,
    max_cycles: 0,
    current_step_ma: 0,
    target_ma: 0,
    detail: "待机",
  });

  // 短路调试工作台设定参数
  const injectVoltageV = ref(1.0);
  const injectCurrentA = ref(0.5);

  const pulseOnMs = ref(1000);
  const pulseOffMs = ref(2000);
  const pulseMaxCycles = ref(15);

  const rampStartA = ref(0.1);
  const rampEndA = ref(2.0);
  const rampStepA = ref(0.2);
  const rampIntervalMs = ref(1500);
  const rampStopPowerW = ref<number | null>(1.5);

  function applySafety(cfg: SafetyGuardConfig) {
    safety.value = cfg;
  }

  function applyInjection(st: InjectionStatus) {
    injection.value = st;
  }

  async function syncSafety(next?: Partial<SafetyGuardConfig>) {
    const merged: SafetyGuardConfig = { ...safety.value, ...(next ?? {}) };
    const applied = await tauriApi.updateSafetyGuard(merged);
    safety.value = applied;
    // 若开启电压锁且当前注入电压超过上限，自动收紧到上限以内
    if (applied.ceiling_lock_enabled && injectVoltageV.value * 1000 > applied.max_voltage_mv) {
      injectVoltageV.value = Number((applied.max_voltage_mv / 1000).toFixed(2));
    }
    if (applied.ceiling_lock_enabled && injectCurrentA.value * 1000 > applied.max_current_ma) {
      injectCurrentA.value = Number((applied.max_current_ma / 1000).toFixed(2));
    }
  }

  async function lockRail(maxMv: number) {
    const ctrl = useControlStore();
    await syncSafety({
      ceiling_lock_enabled: true,
      max_voltage_mv: maxMv,
    });
    // 推荐注入电压默认取 min(目标轨, 1.0V) 或等于目标轨（如果<=1.2V）
    injectVoltageV.value = Number((Math.min(maxMv, 1200) / 1000).toFixed(2));
    try {
      // 同步拉紧设备 OVP 到轨压+0.25V
      await tauriApi.setOvpMv(Math.min(maxMv + 250, 30500));
      await tauriApi.setVoltageMv(Math.round(injectVoltageV.value * 1000));
      ctrl.notify(
        `已锁定电源轨上限 ${(maxMv / 1000).toFixed(2)}V（注入起始 ${injectVoltageV.value.toFixed(2)}V，后端强拦截已开启）`,
        "ok"
      );
    } catch {
      // 未连接设备时依然保留本地安全锁设定
    }
  }

  async function applyStepCurrent(amps: number) {
    const ctrl = useControlStore();
    const minAllowed = 0.05;
    const maxAllowed = safety.value.ceiling_lock_enabled
      ? safety.value.max_current_ma / 1000
      : 10.1;
    const prev = injectCurrentA.value;
    const next = Number(Math.min(maxAllowed, Math.max(minAllowed, amps)).toFixed(2));

    if (Math.abs(next - prev) < 1e-9) {
      if (amps > maxAllowed + 1e-9) {
        ctrl.notify(
          safety.value.ceiling_lock_enabled
            ? `已达安全电流上限 ${maxAllowed.toFixed(2)} A，无法继续增加`
            : `已达最大电流量程 ${maxAllowed.toFixed(2)} A`,
          "warn"
        );
      } else if (amps < minAllowed - 1e-9) {
        ctrl.notify(`已达最小步进电流 ${minAllowed.toFixed(2)} A`, "warn");
      }
      return;
    }

    const hitMax = amps > maxAllowed + 1e-9;
    injectCurrentA.value = next;
    try {
      await ctrl.setVoltageV(injectVoltageV.value, true);
      await ctrl.setCurrentA(injectCurrentA.value, hitMax);
      if (hitMax) {
        ctrl.notify(
          safety.value.ceiling_lock_enabled
            ? `已触及安全电流上限：已限幅下发 ${next.toFixed(2)} A`
            : `已触及最大量程：已限幅下发 ${next.toFixed(2)} A`,
          "warn"
        );
      }
    } catch {
      // 错误已提示
    }
  }

  async function startPulse() {
    const ctrl = useControlStore();
    const cfg: PulseConfig = {
      on_ms: Math.max(200, Math.round(pulseOnMs.value)),
      off_ms: Math.max(200, Math.round(pulseOffMs.value)),
      max_cycles: Math.max(0, Math.round(pulseMaxCycles.value)),
      voltage_mv: Math.round(injectVoltageV.value * 1000),
      current_ma: Math.round(injectCurrentA.value * 1000),
    };
    try {
      await tauriApi.startPulseInjection(cfg);
      ctrl.notify("脉冲烧机已启动（Rust 后端精准调度中）", "ok");
    } catch (e) {
      ctrl.notify(String(e), "error");
    }
  }

  async function startRamp() {
    const ctrl = useControlStore();
    const cfg: RampConfig = {
      voltage_mv: Math.round(injectVoltageV.value * 1000),
      start_ma: Math.round(rampStartA.value * 1000),
      end_ma: Math.round(rampEndA.value * 1000),
      step_ma: Math.max(10, Math.round(rampStepA.value * 1000)),
      interval_ms: Math.max(300, Math.round(rampIntervalMs.value)),
      stop_at_power_mw:
        rampStopPowerW.value && rampStopPowerW.value > 0
          ? Math.round(rampStopPowerW.value * 1000)
          : null,
    };
    try {
      await tauriApi.startCurrentRamp(cfg);
      ctrl.notify("自动安全缓升已启动", "ok");
    } catch (e) {
      ctrl.notify(String(e), "error");
    }
  }

  async function stopInjection(turnOff = true) {
    const ctrl = useControlStore();
    await tauriApi.stopInjection(turnOff);
    ctrl.notify(turnOff ? "已中止烧机并关闭输出" : "已停止自动步进，保持当前输出", "warn");
  }

  async function setMockProfile(profile: MockLoadProfile) {
    const ctrl = useControlStore();
    try {
      await tauriApi.updateMockScenario({ profile });
      ctrl.notify("已切换模拟电源负载场景", "ok");
    } catch (e) {
      ctrl.notify(String(e), "error");
    }
  }

  async function triggerMockShortCleared() {
    const ctrl = useControlStore();
    try {
      await tauriApi.updateMockScenario({ trigger_short_cleared: true });
      ctrl.notify("模拟故障电容已焊下：负载阻值跃升至 48Ω", "ok");
    } catch (e) {
      ctrl.notify(String(e), "error");
    }
  }

  return {
    safety,
    injection,
    injectVoltageV,
    injectCurrentA,
    pulseOnMs,
    pulseOffMs,
    pulseMaxCycles,
    rampStartA,
    rampEndA,
    rampStepA,
    rampIntervalMs,
    rampStopPowerW,
    applySafety,
    applyInjection,
    syncSafety,
    lockRail,
    applyStepCurrent,
    startPulse,
    startRamp,
    stopInjection,
    setMockProfile,
    triggerMockShortCleared,
  };
});
