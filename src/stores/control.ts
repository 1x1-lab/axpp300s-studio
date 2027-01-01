import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { audioAlert } from "../services/audioAlert";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import type {
  ConnectSyncSettings,
  HwGuardPatch,
  HwPresetGroup,
  LocalPreset,
  ShadowOverrideOptions,
  ShadowOverrideResult,
  ShadowSettings,
} from "../types/power";

export interface ShadowPreviewItem {
  key: "ovp" | "ocp" | "opp" | "otp" | "delay" | "rev" | "iset" | "vset";
  group: "hw_guard" | "setpoint";
  label: string;
  valueText: string;
  scope: "数字/曲线界面" | "全界面";
  rawMv?: number;
  rawMa?: number;
}

const FALLBACK_PREVIEW_PRESETS: LocalPreset[] = [
  { id: "core-1v2", name: "1.2V Core 试探", tag: "限流", voltage_mv: 1200, current_ma: 100, ovp_mv: 1350, ocp_ma: 250 },
  { id: "io-1v8", name: "1.8V IO 试探", tag: "限流", voltage_mv: 1800, current_ma: 100, ovp_mv: 2000, ocp_ma: 250 },
  { id: "mcu-3v3", name: "3.3V MCU 上电", tag: "常用", voltage_mv: 3300, current_ma: 150, ovp_mv: 3600, ocp_ma: 350 },
  { id: "usb-5v", name: "5.0V USB 试探", tag: "常用", voltage_mv: 5000, current_ma: 300, ovp_mv: 5500, ocp_ma: 600 },
  { id: "rail-12v", name: "12V 电源轨试探", tag: "常用", voltage_mv: 12000, current_ma: 300, ovp_mv: 13000, ocp_ma: 600 },
  { id: "short-1v-1a", name: "1.0V/1A 烧机入门", tag: "烧机", voltage_mv: 1000, current_ma: 1000, ovp_mv: 1200, ocp_ma: 3000 },
];

export const useControlStore = defineStore("control", () => {
  const shadow = ref<ShadowSettings>({
    vset_mv: null,
    iset_ma: null,
    ovp_mv: null,
    ocp_ma: null,
    opp_watts: null,
    otp_c: null,
    delay_s: null,
    rev_s: null,
    active_hw_group: 0,
    hw_groups: [],
  });

  const presets = ref<LocalPreset[]>(isTauriEnv() ? [] : [...FALLBACK_PREVIEW_PRESETS]);
  const connectSync = ref<ConnectSyncSettings>({
    sync_on_connect: true,
    confirm_before_sync: true,
  });
  const overrideModalOpen = ref(false);
  const overrideTriggerSource = ref<"connect" | "manual">("connect");
  const overriding = ref(false);
  const busy = ref(false);
  const toastMessage = ref<string | null>(null);
  const toastType = ref<"ok" | "error" | "warn">("ok");
  let toastTimer: ReturnType<typeof setTimeout> | null = null;

  const shadowPreviewItems = computed<ShadowPreviewItem[]>(() => {
    const s = shadow.value;
    const list: ShadowPreviewItem[] = [];
    if (s.ovp_mv !== null) {
      list.push({
        key: "ovp",
        group: "hw_guard",
        label: "过压保护 OVP",
        valueText: `${(s.ovp_mv / 1000).toFixed(2)} V`,
        scope: "数字/曲线界面",
      });
    }
    if (s.ocp_ma !== null) {
      list.push({
        key: "ocp",
        group: "hw_guard",
        label: "过流保护 OCP",
        valueText: `${(s.ocp_ma / 1000).toFixed(2)} A`,
        scope: "数字/曲线界面",
      });
    }
    if (s.opp_watts !== null) {
      list.push({
        key: "opp",
        group: "hw_guard",
        label: "过功率保护 OPP",
        valueText: `${s.opp_watts} W`,
        scope: "全界面",
      });
    }
    if (s.otp_c !== null) {
      list.push({
        key: "otp",
        group: "hw_guard",
        label: "过温保护 OTP",
        valueText: `${s.otp_c} ℃`,
        scope: "全界面",
      });
    }
    if (s.delay_s !== null) {
      list.push({
        key: "delay",
        group: "hw_guard",
        label: "延时输出 DELAY",
        valueText: `${s.delay_s} s`,
        scope: "数字/曲线界面",
      });
    }
    if (s.rev_s !== null) {
      list.push({
        key: "rev",
        group: "hw_guard",
        label: "状态翻转 REV",
        valueText: `${s.rev_s} s`,
        scope: "数字/曲线界面",
      });
    }
    if (s.iset_ma !== null) {
      list.push({
        key: "iset",
        group: "setpoint",
        label: "设定电流 ISET",
        valueText: `${(s.iset_ma / 1000).toFixed(2)} A`,
        scope: "数字/曲线界面",
        rawMa: s.iset_ma,
      });
    }
    if (s.vset_mv !== null) {
      list.push({
        key: "vset",
        group: "setpoint",
        label: "设定电压 VSET",
        valueText: `${(s.vset_mv / 1000).toFixed(2)} V`,
        scope: "数字/曲线界面",
        rawMv: s.vset_mv,
      });
    }
    return list;
  });

  const hwGuardPreviewItems = computed(() =>
    shadowPreviewItems.value.filter((i) => i.group === "hw_guard")
  );
  const setpointPreviewItems = computed(() =>
    shadowPreviewItems.value.filter((i) => i.group === "setpoint")
  );

  function notify(msg: string, type: "ok" | "error" | "warn" = "ok") {
    toastMessage.value = msg;
    toastType.value = type;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastMessage.value = null;
    }, 3600);
  }

  function applyShadow(s: ShadowSettings) {
    shadow.value = s;
  }

  function applyPresets(list: LocalPreset[]) {
    presets.value = list;
  }

  function applyConnectSync(cfg: ConnectSyncSettings) {
    connectSync.value = cfg;
  }

  async function updateConnectSync(patch: Partial<ConnectSyncSettings>) {
    const next: ConnectSyncSettings = { ...connectSync.value, ...patch };
    try {
      connectSync.value = await tauriApi.updateConnectSync(next);
    } catch (e) {
      notify(`保存配置覆盖设置失败: ${String(e)}`, "error");
    }
  }

  async function saveAndSyncHwGuard(patch: HwGuardPatch): Promise<ShadowOverrideResult> {
    const res = await tauriApi.saveAndSyncHwGuard(patch);
    if (res.applied.length > 0) {
      audioAlert.playTick();
    }
    return res;
  }

  async function executeShadowOverride(
    disableFutureConfirm = false,
    options: ShadowOverrideOptions = { include_hw_guard: true, include_setpoints: true }
  ) {
    if (overriding.value) return;
    overriding.value = true;
    try {
      if (disableFutureConfirm && connectSync.value.confirm_before_sync) {
        await updateConnectSync({ confirm_before_sync: false });
      }
      const res = await tauriApi.overrideDeviceWithShadow(options);
      overrideModalOpen.value = false;
      audioAlert.playTick();
      if (res.failed.length === 0) {
        notify(
          `配置覆盖成功：已将 ${res.applied.length} 项配置（含硬件护栏与设定）下发至电源 (${res.applied.join(" · ")})`,
          "ok"
        );
      } else if (res.applied.length > 0) {
        notify(
          `配置部分覆盖：成功 ${res.applied.length} 项，未生效 ${res.failed.length} 项（${res.failed[0]}）`,
          "warn"
        );
      } else {
        notify(`配置覆盖失败：${res.failed[0] || "未收到设备确认"}`, "error");
      }
    } catch (e) {
      notify(`配置覆盖失败: ${String(e)}`, "error");
    } finally {
      overriding.value = false;
    }
  }

  async function handleDeviceConnected() {
    if (!connectSync.value.sync_on_connect) return;
    if (shadowPreviewItems.value.length === 0) return;
    if (connectSync.value.confirm_before_sync) {
      overrideTriggerSource.value = "connect";
      overrideModalOpen.value = true;
    } else {
      await executeShadowOverride(false);
    }
  }

  async function requestManualShadowOverride() {
    if (shadowPreviewItems.value.length === 0) {
      notify("当前软件尚无已保存的参数配置可覆盖到电源", "warn");
      return;
    }
    if (connectSync.value.confirm_before_sync) {
      overrideTriggerSource.value = "manual";
      overrideModalOpen.value = true;
    } else {
      await executeShadowOverride(false);
    }
  }

  async function setOutput(on: boolean) {
    busy.value = true;
    try {
      await tauriApi.setOutput(on);
      audioAlert.playTick();
      notify(on ? "输出已打开 (ON)" : "输出已关闭 (OFF)", "ok");
    } catch (e) {
      notify(String(e), "error");
    } finally {
      busy.value = false;
    }
  }

  async function emergencyStop() {
    try {
      await tauriApi.emergencyStop();
      audioAlert.playEmergencyStop();
      notify("急停触发：输出已立即关闭，所有烧机任务已中止", "warn");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function setVoltageV(volts: number, silent = false) {
    busy.value = true;
    try {
      await tauriApi.setVoltageMv(Math.round(volts * 1000));
      audioAlert.playTick();
      if (!silent) {
        notify(`VSET 已下发: ${volts.toFixed(2)} V`, "ok");
      }
    } catch (e) {
      notify(String(e), "error");
      throw e;
    } finally {
      busy.value = false;
    }
  }

  async function setCurrentA(amps: number, silent = false) {
    busy.value = true;
    try {
      await tauriApi.setCurrentMa(Math.round(amps * 1000));
      audioAlert.playTick();
      if (!silent) {
        notify(`ISET 已下发: ${amps.toFixed(2)} A`, "ok");
      }
    } catch (e) {
      notify(String(e), "error");
      throw e;
    } finally {
      busy.value = false;
    }
  }

  async function setOvpV(volts: number) {
    try {
      await tauriApi.setOvpMv(Math.round(volts * 1000));
      notify(`OVP 过压保护已设为 ${volts.toFixed(2)} V`, "ok");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function setOcpA(amps: number) {
    try {
      await tauriApi.setOcpMa(Math.round(amps * 1000));
      notify(`OCP 过流保护已设为 ${amps.toFixed(2)} A`, "ok");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function setOppW(watts: number) {
    try {
      await tauriApi.setOppWatts(watts);
      notify(`OPP 过功率保护已设为 ${watts} W`, "ok");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function setOtpC(tempC: number) {
    try {
      await tauriApi.setOtpC(tempC);
      notify(`OTP 过温保护已设为 ${tempC} ℃`, "ok");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function setDelayS(sec: number) {
    try {
      await tauriApi.setDelayS(sec);
      notify(`延时输出 DELAY 已设为 ${sec} s`, "ok");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function setRevS(sec: number) {
    try {
      await tauriApi.setRevS(sec);
      notify(`开关状态翻转 REV 已设为 ${sec} s`, "ok");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function applyPreset(preset: LocalPreset) {
    busy.value = true;
    try {
      await tauriApi.applyQuickPreset(preset);
      audioAlert.playTick();
      notify(
        `已安全下发预设「${preset.name}」: ${(preset.voltage_mv / 1000).toFixed(2)}V / ${(preset.current_ma / 1000).toFixed(2)}A`,
        "ok"
      );
    } catch (e) {
      notify(String(e), "error");
    } finally {
      busy.value = false;
    }
  }

  async function savePresets(next: LocalPreset[]) {
    if (!isTauriEnv()) {
      presets.value = next;
      notify("本地预设库已更新（预览）", "ok");
      return;
    }
    try {
      presets.value = await tauriApi.saveLocalPresets(next);
      notify("本地预设库已保存", "ok");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function selectHwGroup(group: number) {
    try {
      await tauriApi.selectHwPresetGroup(group);
      notify(`已切换中文界面参数列表 ${group}`, "ok");
    } catch (e) {
      notify(String(e), "error");
    }
  }

  async function writeHwGroup(group: HwPresetGroup) {
    busy.value = true;
    try {
      shadow.value = await tauriApi.writeHwPresetGroup(group);
      audioAlert.playTick();
      notify(`中文界面参数列表 ${group.group} 全部 6 项已同步至设备`, "ok");
    } catch (e) {
      notify(String(e), "error");
    } finally {
      busy.value = false;
    }
  }

  return {
    shadow,
    presets,
    connectSync,
    overrideModalOpen,
    overrideTriggerSource,
    overriding,
    shadowPreviewItems,
    hwGuardPreviewItems,
    setpointPreviewItems,
    busy,
    toastMessage,
    toastType,
    notify,
    applyShadow,
    applyPresets,
    applyConnectSync,
    updateConnectSync,
    saveAndSyncHwGuard,
    handleDeviceConnected,
    requestManualShadowOverride,
    executeShadowOverride,
    setOutput,
    emergencyStop,
    setVoltageV,
    setCurrentA,
    setOvpV,
    setOcpA,
    setOppW,
    setOtpC,
    setDelayS,
    setRevS,
    applyPreset,
    savePresets,
    selectHwGroup,
    writeHwGroup,
  };
});
