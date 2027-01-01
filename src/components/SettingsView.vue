<script setup lang="ts">
import {
  Activity,
  AlertTriangle,
  Bot,
  Check,
  CheckCircle2,
  Copy,
  Cpu,
  Lock,
  Monitor,
  Moon,
  Palette,
  PlugZap,
  Power,
  RotateCcw,
  ScrollText,
  Send,
  ShieldCheck,
  Sparkles,
  Sun,
  Terminal,
  Unlock,
  Upload,
  Volume2,
  VolumeX,
  X,
} from "lucide-vue-next";
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import { audioAlert } from "../services/audioAlert";
import { useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import { useHexLogStore } from "../stores/hexLog";
import { useMcpStore } from "../stores/mcp";
import { RAIL_CEILINGS, useShortDebugStore } from "../stores/shortDebug";
import { useTelemetryStore } from "../stores/telemetry";
import { useThemeStore } from "../stores/theme";
import type { HwGuardPatch, SafetyGuardConfig, ShadowSettings, ThemeMode } from "../types/power";
import HelpTip from "./HelpTip.vue";

export type SettingsSection = "safety" | "mcp" | "general" | "sim";

const props = withDefaults(
  defineProps<{
    section?: SettingsSection;
  }>(),
  {
    section: "safety",
  }
);

const emit = defineEmits<{
  (e: "update:section", value: SettingsSection): void;
}>();

const activeSection = computed<SettingsSection>({
  get: () => props.section,
  set: (v) => emit("update:section", v),
});

const conn = useConnectionStore();
const ctrl = useControlStore();
const tel = useTelemetryStore();
const shortStore = useShortDebugStore();
const mcp = useMcpStore();
const hexLog = useHexLogStore();
const themeStore = useThemeStore();

const themeOptions: { mode: ThemeMode; label: string; desc: string }[] = [
  { mode: "system", label: "跟随系统", desc: "自动同步 Windows 深浅模式" },
  { mode: "light", label: "浅色模式", desc: "高对比亮色仪表台" },
  { mode: "dark", label: "深色模式", desc: "暗室/热成像低眩光主题" },
];

const pollRateOptions: { hz: number; period: string; title: string; desc: string }[] = [
  { hz: 5, period: "200ms", title: "5 Hz · 低负载", desc: "串口占用最低，适合 9600 低波特率或长时间监控" },
  { hz: 10, period: "100ms", title: "10 Hz · 推荐", desc: "默认均衡档，日常上电调试与曲线刷新流畅稳定" },
  { hz: 20, period: "50ms", title: "20 Hz · 高速", desc: "高密度采样，适合 115200 捕获瞬态冲击与脉冲烧机" },
];

// ==================== 1. 软件安全护栏草稿 ====================
const draftSafety = reactive({
  ceiling_lock_enabled: false,
  max_voltage_v: "3.30",
  max_current_a: "3.00",
  max_continuous_on_sec: "60",
  cleared_resistance_ohm: "20.0",
  temp_warn_c: "65.0",
  vin_low_warn_v: "10.0",
  auto_off_on_short_cleared: true,
});

const confirmOpen = ref(false);
const confirmSyncHwGuard = ref(true);
const applyingSafety = ref(false);

interface DerivedHwGuard {
  ovp_mv: number;
  ocp_ma: number;
  opp_watts: number;
  otp_c: number;
}

function deriveHwGuardFromSafety(cfg: SafetyGuardConfig): DerivedHwGuard {
  const otpRaw = Math.min(10, Math.max(6, Math.ceil((cfg.temp_warn_c + 10) / 10)));
  const otp_c = otpRaw * 10;
  if (!cfg.ceiling_lock_enabled) {
    return {
      ovp_mv: 30500,
      ocp_ma: 10500,
      opp_watts: 310,
      otp_c,
    };
  }
  const ovp_mv = Math.min(30500, Math.floor((cfg.max_voltage_mv + 250) / 10) * 10);
  const ocp_ma = Math.min(10500, Math.floor((cfg.max_current_ma + 250) / 10) * 10);
  const estWatts = (cfg.max_voltage_mv / 1000) * (cfg.max_current_ma / 1000) * 1.25;
  const opp_watts = Math.min(310, Math.max(10, Math.ceil(estWatts / 10) * 10));
  return { ovp_mv, ocp_ma, opp_watts, otp_c };
}

function loadSafetyDraftFromStore(cfg: SafetyGuardConfig) {
  draftSafety.ceiling_lock_enabled = cfg.ceiling_lock_enabled;
  draftSafety.max_voltage_v = (cfg.max_voltage_mv / 1000).toFixed(2);
  draftSafety.max_current_a = (cfg.max_current_ma / 1000).toFixed(2);
  draftSafety.max_continuous_on_sec = String(cfg.max_continuous_on_sec);
  draftSafety.cleared_resistance_ohm = cfg.cleared_resistance_ohm.toFixed(1);
  draftSafety.temp_warn_c = cfg.temp_warn_c.toFixed(1);
  draftSafety.vin_low_warn_v = cfg.vin_low_warn_v.toFixed(1);
  draftSafety.auto_off_on_short_cleared = cfg.auto_off_on_short_cleared;
}

loadSafetyDraftFromStore(shortStore.safety);

// ==================== 2. 硬件护栏与定时草稿 ====================
const draftHwGuard = reactive({
  ovp_v: "3.60",
  ocp_a: "3.25",
  opp_w: "150",
  otp_c: "80",
  delay_s: "0",
  rev_s: "0",
});
const hwConfirmOpen = ref(false);
const applyingHwGuard = ref(false);

function loadHwGuardDraftFromShadow(sh: ShadowSettings) {
  draftHwGuard.ovp_v = sh.ovp_mv !== null ? (sh.ovp_mv / 1000).toFixed(2) : "3.60";
  draftHwGuard.ocp_a = sh.ocp_ma !== null ? (sh.ocp_ma / 1000).toFixed(2) : "3.25";
  draftHwGuard.opp_w = sh.opp_watts !== null ? String(sh.opp_watts) : "150";
  draftHwGuard.otp_c = sh.otp_c !== null ? String(sh.otp_c) : "80";
  draftHwGuard.delay_s = sh.delay_s !== null ? String(sh.delay_s) : "0";
  draftHwGuard.rev_s = sh.rev_s !== null ? String(sh.rev_s) : "0";
}

loadHwGuardDraftFromShadow(ctrl.shadow);

function parseNumberInRange(
  raw: string,
  min: number,
  max: number,
  maxDecimals = 2
): number | null {
  const s = raw.trim();
  const re = maxDecimals > 0 ? new RegExp(`^\\d+(\\.\\d{1,${maxDecimals}})?$`) : /^\d+$/;
  if (!s || !re.test(s)) return null;
  const n = Number(s);
  if (!Number.isFinite(n) || n < min || n > max) return null;
  return n;
}

const safetyFieldErrors = computed(() => {
  const errs: Record<string, string> = {};
  if (parseNumberInRange(draftSafety.max_voltage_v, 0.1, 30, 2) === null) {
    errs.max_voltage_v = "0.10 ~ 30.00 V";
  }
  if (parseNumberInRange(draftSafety.max_current_a, 0.05, 10.1, 2) === null) {
    errs.max_current_a = "0.05 ~ 10.10 A";
  }
  if (parseNumberInRange(draftSafety.max_continuous_on_sec, 0, 3600, 0) === null) {
    errs.max_continuous_on_sec = "整数 0 ~ 3600 s";
  }
  if (parseNumberInRange(draftSafety.cleared_resistance_ohm, 2, 500, 1) === null) {
    errs.cleared_resistance_ohm = "2.0 ~ 500.0 Ω";
  }
  if (parseNumberInRange(draftSafety.temp_warn_c, 35, 100, 1) === null) {
    errs.temp_warn_c = "35.0 ~ 100.0 ℃";
  }
  if (parseNumberInRange(draftSafety.vin_low_warn_v, 5, 30, 1) === null) {
    errs.vin_low_warn_v = "5.0 ~ 30.0 V";
  }
  return errs;
});

const hasSafetyErrors = computed(() => Object.keys(safetyFieldErrors.value).length > 0);

const parsedNextSafety = computed<SafetyGuardConfig | null>(() => {
  if (hasSafetyErrors.value) return null;
  return {
    ceiling_lock_enabled: draftSafety.ceiling_lock_enabled,
    max_voltage_mv: Math.round(Number(draftSafety.max_voltage_v.trim()) * 1000),
    max_current_ma: Math.round(Number(draftSafety.max_current_a.trim()) * 1000),
    max_continuous_on_sec: Math.round(Number(draftSafety.max_continuous_on_sec.trim())),
    cleared_resistance_ohm: Number(Number(draftSafety.cleared_resistance_ohm.trim()).toFixed(1)),
    temp_warn_c: Number(Number(draftSafety.temp_warn_c.trim()).toFixed(1)),
    vin_low_warn_v: Number(Number(draftSafety.vin_low_warn_v.trim()).toFixed(1)),
    auto_off_on_short_cleared: draftSafety.auto_off_on_short_cleared,
  };
});

interface SafetyDiffItem {
  label: string;
  before: string;
  after: string;
  risky: boolean;
}

const safetyDiffs = computed<SafetyDiffItem[]>(() => {
  const cur = shortStore.safety;
  const next = parsedNextSafety.value;
  if (!next) return [];
  const items: SafetyDiffItem[] = [];
  if (cur.ceiling_lock_enabled !== next.ceiling_lock_enabled) {
    items.push({
      label: "安全上限硬锁",
      before: cur.ceiling_lock_enabled ? "已锁定" : "未锁定",
      after: next.ceiling_lock_enabled ? "已锁定" : "未锁定（全量程 30V/10.1A）",
      risky: !next.ceiling_lock_enabled,
    });
  }
  if (cur.max_voltage_mv !== next.max_voltage_mv) {
    items.push({
      label: "电压上限",
      before: `${(cur.max_voltage_mv / 1000).toFixed(2)} V`,
      after: `${(next.max_voltage_mv / 1000).toFixed(2)} V`,
      risky: next.max_voltage_mv > cur.max_voltage_mv,
    });
  }
  if (cur.max_current_ma !== next.max_current_ma) {
    items.push({
      label: "电流上限",
      before: `${(cur.max_current_ma / 1000).toFixed(2)} A`,
      after: `${(next.max_current_ma / 1000).toFixed(2)} A`,
      risky: next.max_current_ma > cur.max_current_ma,
    });
  }
  if (cur.max_continuous_on_sec !== next.max_continuous_on_sec) {
    items.push({
      label: "连续超时断电",
      before: cur.max_continuous_on_sec === 0 ? "禁用" : `${cur.max_continuous_on_sec} s`,
      after: next.max_continuous_on_sec === 0 ? "禁用" : `${next.max_continuous_on_sec} s`,
      risky:
        next.max_continuous_on_sec === 0 ||
        (cur.max_continuous_on_sec > 0 && next.max_continuous_on_sec > cur.max_continuous_on_sec),
    });
  }
  if (Math.abs(cur.cleared_resistance_ohm - next.cleared_resistance_ohm) > 0.01) {
    items.push({
      label: "短路解除阻值",
      before: `${cur.cleared_resistance_ohm.toFixed(1)} Ω`,
      after: `${next.cleared_resistance_ohm.toFixed(1)} Ω`,
      risky: false,
    });
  }
  if (Math.abs(cur.temp_warn_c - next.temp_warn_c) > 0.01) {
    items.push({
      label: "机身温升预警",
      before: `${cur.temp_warn_c.toFixed(1)} ℃`,
      after: `${next.temp_warn_c.toFixed(1)} ℃`,
      risky: next.temp_warn_c > cur.temp_warn_c,
    });
  }
  if (Math.abs(cur.vin_low_warn_v - next.vin_low_warn_v) > 0.01) {
    items.push({
      label: "输入欠压预警",
      before: `${cur.vin_low_warn_v.toFixed(1)} V`,
      after: `${next.vin_low_warn_v.toFixed(1)} V`,
      risky: false,
    });
  }
  if (cur.auto_off_on_short_cleared !== next.auto_off_on_short_cleared) {
    items.push({
      label: "短路解除自动断电",
      before: cur.auto_off_on_short_cleared ? "开启" : "关闭",
      after: next.auto_off_on_short_cleared ? "开启" : "关闭",
      risky: !next.auto_off_on_short_cleared,
    });
  }
  return items;
});

const hasUnsavedSafetyChanges = computed(
  () => hasSafetyErrors.value || safetyDiffs.value.length > 0
);

const safetyRiskWarnings = computed<string[]>(() => {
  const next = parsedNextSafety.value;
  if (!next) return [];
  const cur = shortStore.safety;
  const warnings: string[] = [];
  if (cur.ceiling_lock_enabled && !next.ceiling_lock_enabled) {
    warnings.push(
      "即将解除全局电压/电流上限硬锁，软件将允许下发最高 30.00V / 10.10A，请确认被测电路耐压安全！"
    );
  }
  if (next.ceiling_lock_enabled && next.max_voltage_mv > cur.max_voltage_mv) {
    warnings.push(
      `电压上限将从 ${(cur.max_voltage_mv / 1000).toFixed(2)}V 提高至 ${(next.max_voltage_mv / 1000).toFixed(2)}V，请确认待测电源轨耐压，防止高压击穿芯片！`
    );
  }
  if (next.ceiling_lock_enabled && next.max_current_ma > cur.max_current_ma) {
    warnings.push(
      `电流上限将从 ${(cur.max_current_ma / 1000).toFixed(2)}A 提高至 ${(next.max_current_ma / 1000).toFixed(2)}A，请注意走线与元件发热。`
    );
  }
  return warnings;
});

const derivedHwGuardForNextSafety = computed<DerivedHwGuard | null>(() => {
  if (!parsedNextSafety.value) return null;
  return deriveHwGuardFromSafety(parsedNextSafety.value);
});

const hwGuardFieldErrors = computed(() => {
  const errs: Record<string, string> = {};
  if (parseNumberInRange(draftHwGuard.ovp_v, 0, 30.5, 2) === null) errs.ovp_v = "0 ~ 30.50 V";
  if (parseNumberInRange(draftHwGuard.ocp_a, 0, 10.5, 2) === null) errs.ocp_a = "0 ~ 10.50 A";
  if (parseNumberInRange(draftHwGuard.opp_w, 10, 310, 0) === null) errs.opp_w = "10 ~ 310 W";
  if (parseNumberInRange(draftHwGuard.otp_c, 60, 100, 0) === null) errs.otp_c = "60 ~ 100 ℃";
  if (parseNumberInRange(draftHwGuard.delay_s, 0, 9999, 0) === null) errs.delay_s = "0 ~ 9999 s";
  if (parseNumberInRange(draftHwGuard.rev_s, 0, 9999, 0) === null) errs.rev_s = "0 ~ 9999 s";
  return errs;
});

const hasHwGuardErrors = computed(() => Object.keys(hwGuardFieldErrors.value).length > 0);

const parsedNextHwGuard = computed<Omit<HwGuardPatch, "push_to_device"> | null>(() => {
  if (hasHwGuardErrors.value) return null;
  const oppRaw = Math.min(30, Math.max(0, Math.round((Number(draftHwGuard.opp_w.trim()) - 10) / 10)));
  const otpRaw = Math.min(10, Math.max(6, Math.round(Number(draftHwGuard.otp_c.trim()) / 10)));
  return {
    ovp_mv: Math.floor(Math.round(Number(draftHwGuard.ovp_v.trim()) * 1000) / 10) * 10,
    ocp_ma: Math.floor(Math.round(Number(draftHwGuard.ocp_a.trim()) * 1000) / 10) * 10,
    opp_watts: oppRaw * 10 + 10,
    otp_c: otpRaw * 10,
    delay_s: Math.round(Number(draftHwGuard.delay_s.trim())),
    rev_s: Math.round(Number(draftHwGuard.rev_s.trim())),
  };
});

const hwGuardDiffs = computed<SafetyDiffItem[]>(() => {
  const next = parsedNextHwGuard.value;
  if (!next) return [];
  const sh = ctrl.shadow;
  const list: SafetyDiffItem[] = [];
  const add = (
    label: string,
    curVal: number | null,
    nextVal: number | null,
    fmt: (v: number) => string,
    riskyWhenHigher = false
  ) => {
    if (nextVal === null) return;
    if (curVal !== nextVal) {
      list.push({
        label,
        before: curVal !== null ? fmt(curVal) : "未记录",
        after: fmt(nextVal),
        risky: riskyWhenHigher && curVal !== null && nextVal > curVal,
      });
    }
  };
  add("过压保护 OVP", sh.ovp_mv, next.ovp_mv, (v) => `${(v / 1000).toFixed(2)} V`, true);
  add("过流保护 OCP", sh.ocp_ma, next.ocp_ma, (v) => `${(v / 1000).toFixed(2)} A`, true);
  add("过功率保护 OPP", sh.opp_watts, next.opp_watts, (v) => `${v} W`, true);
  add("过温保护 OTP", sh.otp_c, next.otp_c, (v) => `${v} ℃`, true);
  add("延时输出 DELAY", sh.delay_s, next.delay_s, (v) => `${v} s`, false);
  add("状态翻转 REV", sh.rev_s, next.rev_s, (v) => `${v} s`, false);
  return list;
});

const hasUnsavedHwGuardChanges = computed(
  () => hasHwGuardErrors.value || hwGuardDiffs.value.length > 0
);

watch(
  () => ctrl.shadow,
  (next) => {
    if (!hasUnsavedHwGuardChanges.value && !hwConfirmOpen.value) {
      loadHwGuardDraftFromShadow(next);
    }
  },
  { deep: true }
);

watch(
  () => shortStore.safety,
  (next) => {
    if (!hasUnsavedSafetyChanges.value && !confirmOpen.value) {
      loadSafetyDraftFromStore(next);
    }
  },
  { deep: true }
);

// ==================== 3. MCP & 公共辅助 ====================
const draftMcpPort = ref(String(mcp.status.port));
const clientTab = ref<"http" | "sse" | "stdio">("http");
const copiedKey = ref<string | null>(null);

watch(
  () => mcp.status.port,
  (p) => {
    draftMcpPort.value = String(p);
  }
);

const maxV = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_voltage_mv / 1000 : 30.0
);
const maxI = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_current_ma / 1000 : 10.1
);

const timeoutProgressPct = computed(() => {
  if (!shortStore.safety.ceiling_lock_enabled || shortStore.safety.max_continuous_on_sec <= 0) {
    return 0;
  }
  const sec = tel.latest?.continuous_on_sec ?? 0;
  return Math.min(100, (sec / shortStore.safety.max_continuous_on_sec) * 100);
});

function shortRailLabel(mv: number) {
  const v = mv / 1000;
  return Number.isInteger(v) ? `${v}V` : `${v.toFixed(1)}V`;
}

function selectRailPresetDraft(railMv: number) {
  draftSafety.ceiling_lock_enabled = true;
  draftSafety.max_voltage_v = (railMv / 1000).toFixed(2);
}

function toggleLockDraft() {
  draftSafety.ceiling_lock_enabled = !draftSafety.ceiling_lock_enabled;
}

function resetSafetyDraft() {
  loadSafetyDraftFromStore(shortStore.safety);
}

function requestSubmitSafety() {
  if (hasSafetyErrors.value) {
    ctrl.notify("请先修正安全护栏中超出范围的红色输入项", "error");
    return;
  }
  if (safetyDiffs.value.length === 0) return;
  confirmSyncHwGuard.value = Boolean(parsedNextSafety.value?.ceiling_lock_enabled);
  confirmOpen.value = true;
}

async function confirmApplySafety() {
  const next = parsedNextSafety.value;
  if (!next) return;
  applyingSafety.value = true;
  try {
    await shortStore.syncSafety(next);
    loadSafetyDraftFromStore(shortStore.safety);

    let extra = "";
    if (confirmSyncHwGuard.value) {
      const hw = deriveHwGuardFromSafety(next);
      try {
        const res = await ctrl.saveAndSyncHwGuard({
          ovp_mv: hw.ovp_mv,
          ocp_ma: hw.ocp_ma,
          opp_watts: hw.opp_watts,
          otp_c: hw.otp_c,
          delay_s: null,
          rev_s: null,
          push_to_device: conn.status.connected,
        });
        loadHwGuardDraftFromShadow(ctrl.shadow);
        if (conn.status.connected) {
          if (res.failed.length === 0) {
            extra = `，并已同步下发 ${res.applied.length} 项硬件护栏`;
          } else {
            extra = `；硬件护栏已保存，下发成功 ${res.applied.length} 项、未生效 ${res.failed.length} 项`;
          }
        } else {
          extra = "，已同步保存硬件护栏（连接电源后自动覆盖下发）";
        }
      } catch (e) {
        extra = `（硬件护栏同步失败：${String(e)}）`;
      }
    }

    confirmOpen.value = false;
    ctrl.notify(
      next.ceiling_lock_enabled
        ? `安全护栏已生效：≤${(next.max_voltage_mv / 1000).toFixed(2)}V / ≤${(next.max_current_ma / 1000).toFixed(2)}A${extra}`
        : `安全护栏已更新：上限硬锁已解除（0~30.00V / 0~10.10A 全量程）${extra}`,
      next.ceiling_lock_enabled ? "ok" : "warn"
    );
  } catch (e) {
    ctrl.notify(`保存安全护栏失败: ${String(e)}`, "error");
  } finally {
    applyingSafety.value = false;
  }
}

function fillHwGuardFromSafety() {
  const hw = deriveHwGuardFromSafety(shortStore.safety);
  draftHwGuard.ovp_v = (hw.ovp_mv / 1000).toFixed(2);
  draftHwGuard.ocp_a = (hw.ocp_ma / 1000).toFixed(2);
  draftHwGuard.opp_w = String(hw.opp_watts);
  draftHwGuard.otp_c = String(hw.otp_c);
}

function resetHwGuardDraft() {
  loadHwGuardDraftFromShadow(ctrl.shadow);
}

function requestSubmitHwGuard() {
  if (hasHwGuardErrors.value) {
    ctrl.notify("请先修正硬件护栏中超出范围的红色输入项", "error");
    return;
  }
  if (hwGuardDiffs.value.length === 0 && !conn.status.connected) return;
  hwConfirmOpen.value = true;
}

async function confirmApplyHwGuard() {
  const next = parsedNextHwGuard.value;
  if (!next) return;
  applyingHwGuard.value = true;
  try {
    const res = await ctrl.saveAndSyncHwGuard({
      ...next,
      push_to_device: conn.status.connected,
    });
    loadHwGuardDraftFromShadow(ctrl.shadow);
    hwConfirmOpen.value = false;
    if (conn.status.connected) {
      if (res.failed.length === 0) {
        ctrl.notify(`硬件护栏已下发至电源（共 ${res.applied.length} 项）`, "ok");
      } else {
        ctrl.notify(
          `硬件护栏已保存：电源下发成功 ${res.applied.length} 项，未生效 ${res.failed.length} 项（${res.failed[0]}）`,
          "warn"
        );
      }
    } else {
      ctrl.notify(
        `已保存 ${res.saved.length} 项硬件护栏，连接电源后将通过配置覆盖自动下发`,
        "ok"
      );
    }
  } catch (e) {
    ctrl.notify(`上送硬件护栏失败: ${String(e)}`, "error");
  } finally {
    applyingHwGuard.value = false;
  }
}

async function applyMcpPort() {
  const num = parseInt(draftMcpPort.value, 10);
  if (Number.isNaN(num) || num < 1024 || num > 65535) {
    ctrl.notify("MCP 端口须在 1024 ~ 65535 之间", "error");
    draftMcpPort.value = String(mcp.status.port);
    return;
  }
  await mcp.updateSettings({ port: num });
}

async function copyWithFeedback(text: string, label: string, key: string) {
  await mcp.copyText(text, label);
  copiedKey.value = key;
  setTimeout(() => {
    if (copiedKey.value === key) copiedKey.value = null;
  }, 1500);
}

async function handleMockConnect() {
  if (conn.status.connected && conn.status.is_mock) {
    await conn.disconnect();
    ctrl.notify("已退出仿真电源模式", "warn");
  } else {
    await conn.connectMock();
    if (conn.lastError) ctrl.notify(conn.lastError, "error");
    else ctrl.notify("仿真电源已在线（默认 0.45Ω 短路场景）", "ok");
  }
}

const navItems = computed(() => [
  {
    id: "safety" as SettingsSection,
    title: "保护与同步",
    subtitle: shortStore.safety.ceiling_lock_enabled
      ? `上限锁 ≤${maxV.value.toFixed(2)}V / ≤${maxI.value.toFixed(1)}A`
      : "未锁定 · 全量程",
    dot: hasUnsavedSafetyChanges.value || hasUnsavedHwGuardChanges.value
      ? "bg-amber-500 animate-pulse"
      : shortStore.safety.ceiling_lock_enabled
        ? "bg-amber-500"
        : "bg-zinc-300 dark:bg-zinc-700",
    dirty: hasUnsavedSafetyChanges.value || hasUnsavedHwGuardChanges.value,
  },
  {
    id: "mcp" as SettingsSection,
    title: "MCP AI 服务",
    subtitle: mcp.status.running
      ? `在线 :${mcp.status.port}${mcp.status.allow_control ? "" : " 只读"}`
      : mcp.status.last_error
        ? "端口绑定异常"
        : "已关闭",
    dot: mcp.status.running
      ? mcp.status.allow_control
        ? "bg-emerald-500"
        : "bg-amber-500"
      : mcp.status.last_error
        ? "bg-red-500"
        : "bg-zinc-300 dark:bg-zinc-700",
    dirty: false,
  },
  {
    id: "general" as SettingsSection,
    title: "外观与常规",
    subtitle: `${themeStore.mode === "system" ? "跟随系统" : themeStore.mode === "dark" ? "深色" : "浅色"} · ${conn.status.poll_hz}Hz · ${tel.muted ? "静音" : "提示音"}`,
    dot: "bg-zinc-300 dark:bg-zinc-700",
    dirty: false,
  },
  {
    id: "sim" as SettingsSection,
    title: "模拟电源演练",
    subtitle: conn.status.is_mock ? "仿真电源在线" : "离线未启用",
    dot: conn.status.is_mock ? "bg-emerald-500" : "bg-zinc-300 dark:bg-zinc-700",
    dirty: false,
  },
]);

// 设置左侧导航纵向滑动高亮卡片
const sidebarListRef = ref<HTMLDivElement | null>(null);
const sidebarBtnRefs = ref<Record<string, HTMLButtonElement | null>>({});
const sidebarPill = ref({ top: 0, height: 0, visible: false });
const sidebarPillAnimated = ref(false);
let sidebarResizeObserver: ResizeObserver | null = null;

function setSidebarBtnRef(id: string, el: unknown) {
  sidebarBtnRefs.value[id] = el instanceof HTMLButtonElement ? el : null;
}

function updateSidebarPill(animate = true) {
  const btn = sidebarBtnRefs.value[activeSection.value];
  if (!btn) return;
  sidebarPillAnimated.value = animate && sidebarPill.value.visible;
  sidebarPill.value = {
    top: btn.offsetTop,
    height: btn.offsetHeight,
    visible: true,
  };
}

watch(activeSection, async () => {
  await nextTick();
  updateSidebarPill(true);
});

onMounted(async () => {
  await nextTick();
  updateSidebarPill(false);
  if (sidebarListRef.value) {
    sidebarResizeObserver = new ResizeObserver(() => updateSidebarPill(false));
    sidebarResizeObserver.observe(sidebarListRef.value);
  }
});

onBeforeUnmount(() => {
  sidebarResizeObserver?.disconnect();
});
</script>

<template>
  <div class="flex h-full min-h-0 gap-3 overflow-hidden">
    <!-- 左侧固定分组导航栏 -->
    <aside
      class="flex w-[196px] shrink-0 flex-col justify-between rounded-lg border border-zinc-200 bg-white p-2.5 xl:w-[216px] dark:border-zinc-800/90 dark:bg-[#111318]"
    >
      <div class="space-y-1">
        <div class="px-2 pt-1 pb-2">
          <div class="font-mono-num text-[10px] font-bold tracking-[0.14em] text-zinc-400 uppercase">
            SETTINGS
          </div>
          <div class="mt-0.5 text-xs font-semibold text-zinc-900 dark:text-zinc-100">
            上位机配置中心
          </div>
        </div>

        <div ref="sidebarListRef" class="relative space-y-1">
          <!-- 纵向滑动激活背景 -->
          <div
            v-if="sidebarPill.visible"
            aria-hidden="true"
            class="pointer-events-none absolute inset-x-0 top-0 rounded-md border border-zinc-900 bg-zinc-900 dark:border-zinc-500/80 dark:bg-[#1e2533] dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.07)]"
            :class="
              sidebarPillAnimated
                ? 'transition-[transform,height] duration-220 ease-[cubic-bezier(0.22,1,0.36,1)]'
                : ''
            "
            :style="{
              height: `${sidebarPill.height}px`,
              transform: `translateY(${sidebarPill.top}px)`,
            }"
          />

          <button
            v-for="item in navItems"
            :key="item.id"
            :ref="(el) => setSidebarBtnRef(item.id, el)"
            class="relative z-10 flex w-full items-center gap-2.5 rounded-md border border-transparent px-2.5 py-2 text-left transition-colors duration-150"
            :class="
              activeSection === item.id
                ? 'text-white dark:text-zinc-50'
                : 'text-zinc-700 hover:bg-zinc-100/80 dark:text-zinc-300 dark:hover:bg-zinc-800/55'
            "
            @click="activeSection = item.id"
          >
            <ShieldCheck v-if="item.id === 'safety'" class="h-4 w-4 shrink-0" />
            <Bot v-else-if="item.id === 'mcp'" class="h-4 w-4 shrink-0" />
            <Palette v-else-if="item.id === 'general'" class="h-4 w-4 shrink-0" />
            <PlugZap v-else class="h-4 w-4 shrink-0" />

            <div class="min-w-0 flex-1">
              <div class="flex items-center justify-between gap-1">
                <span class="truncate text-xs font-semibold">{{ item.title }}</span>
                <span class="h-1.5 w-1.5 shrink-0 !translate-y-0 rounded-full" :class="item.dot" />
              </div>
              <div
                class="mt-0.5 truncate font-mono-num text-[10px]"
                :class="
                  activeSection === item.id
                    ? 'text-zinc-300 dark:text-zinc-400'
                    : 'text-zinc-400 dark:text-zinc-500'
                "
              >
                {{ item.dirty ? "存在未上送草稿" : item.subtitle }}
              </div>
            </div>
          </button>
        </div>
      </div>

      <!-- 底部设备连接状态摘要 -->
      <div
        class="rounded-md border border-zinc-200 bg-zinc-50/70 px-2.5 py-2 text-[11px] dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div class="flex items-center justify-between text-[10px] text-zinc-400">
          <span class="font-mono-num tracking-wider uppercase">DEVICE LINK</span>
          <span
            class="font-mono-num font-semibold"
            :class="conn.status.connected ? 'text-emerald-600 dark:text-emerald-400' : 'text-zinc-400'"
          >
            {{ conn.status.connected ? (conn.status.is_mock ? "SIM" : "ONLINE") : "OFFLINE" }}
          </span>
        </div>
        <div class="mt-1 truncate font-mono-num text-[11px] font-medium text-zinc-700 dark:text-zinc-300">
          {{
            conn.status.connected
              ? conn.status.is_mock
                ? "MOCK-PP300S"
                : `${conn.status.port_name} · ${conn.status.baud_rate}`
              : "尚未连接电源"
          }}
        </div>
      </div>
    </aside>

    <!-- 右侧内容面板（按分类单屏展示，零冗余留白） -->
    <section class="min-h-0 flex-1 overflow-y-auto pr-1">
      <Transition name="panel-fade" mode="out-in">
      <!-- ==================== 分组 1：保护与同步 ==================== -->
      <div v-if="activeSection === 'safety'" key="safety" class="flex flex-col gap-3">
        <div class="grid grid-cols-12 gap-3">
          <!-- 左卡：软件安全护栏 -->
          <div
            class="col-span-6 flex flex-col justify-between gap-3 rounded-lg border p-4 transition"
            :class="
              shortStore.safety.ceiling_lock_enabled
                ? 'border-amber-400/80 bg-white dark:border-amber-500/50 dark:bg-[#111318]'
                : 'border-zinc-200 bg-white dark:border-zinc-800/90 dark:bg-[#111318]'
            "
          >
            <div class="space-y-3">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2">
                  <ShieldCheck
                    class="h-4 w-4 shrink-0"
                    :class="shortStore.safety.ceiling_lock_enabled ? 'text-amber-500' : 'text-zinc-400'"
                  />
                  <div>
                    <div class="flex items-center gap-1.5">
                      <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                        软件安全护栏
                      </h2>
                      <HelpTip
                        text="在电脑端 Rust 后端与前端双重拦截超限指令，全局保护主控仪表台、短路烧机与 MCP AI 控制；修改草稿后须点击「上送护栏设置」并确认才会生效。"
                      />
                    </div>
                    <p class="mt-0.5 text-[11px] text-zinc-500">
                      防误调高压/大流硬锁、超时自动断电与预警阈值
                    </p>
                  </div>
                </div>

                <button
                  class="inline-flex h-7 shrink-0 items-center justify-center gap-1.5 rounded-md px-2.5 text-xs font-medium transition"
                  :class="
                    draftSafety.ceiling_lock_enabled
                      ? 'border border-zinc-900 bg-zinc-900 text-white hover:bg-zinc-700 dark:border-amber-500/50 dark:bg-amber-500/15 dark:text-amber-300 dark:hover:border-amber-400/75 dark:hover:bg-amber-500/25'
                      : 'border border-zinc-300 bg-white text-zinc-700 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100'
                  "
                  @click="toggleLockDraft"
                >
                  <Lock v-if="draftSafety.ceiling_lock_enabled" class="h-3 w-3" />
                  <Unlock v-else class="h-3 w-3" />
                  <span>{{ draftSafety.ceiling_lock_enabled ? "已选锁定" : "未锁定" }}</span>
                </button>
              </div>

              <!-- 快捷电源轨预填 -->
              <div class="space-y-1.5">
                <div class="flex items-center justify-between text-[11px] text-zinc-500">
                  <span>电源轨快速预填</span>
                  <span class="font-mono-num text-[10.5px]">
                    生效：{{
                      shortStore.safety.ceiling_lock_enabled
                        ? `≤${maxV.toFixed(2)}V / ≤${maxI.toFixed(2)}A`
                        : "全量程 (30V/10.1A)"
                    }}
                  </span>
                </div>
                <div class="grid grid-cols-7 gap-1">
                  <button
                    v-for="rail in RAIL_CEILINGS"
                    :key="rail.mv"
                    :title="rail.label"
                    class="inline-flex h-6 items-center justify-center rounded border font-mono-num text-[11px] font-medium transition"
                    :class="
                      draftSafety.ceiling_lock_enabled &&
                      draftSafety.max_voltage_v === (rail.mv / 1000).toFixed(2)
                        ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#232a38] dark:text-zinc-50'
                        : 'border-zinc-200 bg-zinc-50 text-zinc-700 hover:border-zinc-400 hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#171b24]'
                    "
                    @click="selectRailPresetDraft(rail.mv)"
                  >
                    <span>{{ shortRailLabel(rail.mv) }}</span>
                  </button>
                </div>
              </div>

              <!-- 2x3 参数草稿网格 -->
              <div
                class="grid grid-cols-2 gap-x-3 gap-y-2.5 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
              >
                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">电压上限</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="safetyFieldErrors.max_voltage_v ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ safetyFieldErrors.max_voltage_v || "0.10~30V" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftSafety.max_voltage_v"
                      type="text"
                      inputmode="decimal"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs font-semibold text-zinc-950 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-50"
                      :class="
                        safetyFieldErrors.max_voltage_v
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitSafety"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">V</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">电流上限</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="safetyFieldErrors.max_current_a ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ safetyFieldErrors.max_current_a || "0.05~10.1A" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftSafety.max_current_a"
                      type="text"
                      inputmode="decimal"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs font-semibold text-zinc-950 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-50"
                      :class="
                        safetyFieldErrors.max_current_a
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitSafety"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">超时断电</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="safetyFieldErrors.max_continuous_on_sec ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ safetyFieldErrors.max_continuous_on_sec || "0=禁用" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftSafety.max_continuous_on_sec"
                      type="text"
                      inputmode="numeric"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-100"
                      :class="
                        safetyFieldErrors.max_continuous_on_sec
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitSafety"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">s</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">解除阻值</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="safetyFieldErrors.cleared_resistance_ohm ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ safetyFieldErrors.cleared_resistance_ohm || "CC→CV阈值" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftSafety.cleared_resistance_ohm"
                      type="text"
                      inputmode="decimal"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-100"
                      :class="
                        safetyFieldErrors.cleared_resistance_ohm
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitSafety"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">Ω</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">温升预警</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="safetyFieldErrors.temp_warn_c ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ safetyFieldErrors.temp_warn_c || "35~100℃" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftSafety.temp_warn_c"
                      type="text"
                      inputmode="decimal"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-100"
                      :class="
                        safetyFieldErrors.temp_warn_c
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitSafety"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">℃</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">欠压预警</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="safetyFieldErrors.vin_low_warn_v ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ safetyFieldErrors.vin_low_warn_v || "5~30V" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftSafety.vin_low_warn_v"
                      type="text"
                      inputmode="decimal"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-100"
                      :class="
                        safetyFieldErrors.vin_low_warn_v
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitSafety"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">V</span>
                  </div>
                </div>
              </div>

              <label class="flex cursor-pointer items-center gap-2 text-[11px] text-zinc-600 dark:text-zinc-400">
                <input
                  v-model="draftSafety.auto_off_on_short_cleared"
                  type="checkbox"
                  class="h-3.5 w-3.5 accent-zinc-900 dark:accent-zinc-200"
                />
                <span>检测到短路解除（CC → CV）时自动关闭输出</span>
              </label>

              <div
                v-if="
                  shortStore.safety.ceiling_lock_enabled &&
                  shortStore.safety.max_continuous_on_sec > 0
                "
                class="space-y-1"
              >
                <div class="flex justify-between font-mono-num text-[10px] text-zinc-500">
                  <span>超时断电计时</span>
                  <span>
                    {{ Math.floor(tel.latest?.continuous_on_sec ?? 0) }}s /
                    {{ shortStore.safety.max_continuous_on_sec }}s
                  </span>
                </div>
                <div class="h-1 w-full overflow-hidden rounded-full bg-zinc-200 dark:bg-zinc-800">
                  <div
                    class="h-full transition-all duration-300"
                    :class="timeoutProgressPct > 75 ? 'bg-red-500' : 'bg-zinc-900 dark:bg-zinc-200'"
                    :style="{ width: `${timeoutProgressPct}%` }"
                  />
                </div>
              </div>
            </div>

            <!-- 软件安全护栏显式上送条 -->
            <div
              class="flex items-center justify-between gap-2 rounded-md border px-2.5 py-2 text-xs"
              :class="
                hasUnsavedSafetyChanges
                  ? 'border-amber-300 bg-amber-50/70 dark:border-amber-500/40 dark:bg-amber-500/10'
                  : 'border-zinc-200 bg-zinc-50/60 dark:border-zinc-800 dark:bg-[#0d0f14]'
              "
            >
              <span
                class="truncate text-[11px] font-medium"
                :class="
                  hasSafetyErrors
                    ? 'text-red-600 dark:text-red-400'
                    : hasUnsavedSafetyChanges
                      ? 'text-amber-800 dark:text-amber-300'
                      : 'text-zinc-500'
                "
              >
                {{
                  hasSafetyErrors
                    ? "请修正红色输入项"
                    : hasUnsavedSafetyChanges
                      ? `${safetyDiffs.length} 项待上送（需弹窗确认）`
                      : "已与当前护栏一致"
                }}
              </span>

              <div class="flex shrink-0 items-center gap-1.5">
                <button
                  :disabled="!hasUnsavedSafetyChanges"
                  class="inline-flex h-7 items-center gap-1 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 enabled:hover:border-zinc-900 disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#1c202a] dark:enabled:hover:text-zinc-100"
                  @click="resetSafetyDraft"
                >
                  <RotateCcw class="h-3 w-3" />
                  <span>重置</span>
                </button>
                <button
                  :disabled="!hasUnsavedSafetyChanges || hasSafetyErrors"
                  class="inline-flex h-7 items-center gap-1 rounded bg-zinc-900 px-2.5 text-[11px] font-semibold text-white transition enabled:hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
                  @click="requestSubmitSafety"
                >
                  <Send class="h-3 w-3" />
                  <span>上送护栏</span>
                </button>
              </div>
            </div>
          </div>

          <!-- 右卡：硬件护栏与定时（电源本机） -->
          <div
            class="col-span-6 flex flex-col justify-between gap-3 rounded-lg border border-zinc-200 bg-white p-4 dark:border-zinc-800/90 dark:bg-[#111318]"
          >
            <div class="space-y-3">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2">
                  <Cpu class="h-4 w-4 shrink-0 text-zinc-500 dark:text-zinc-400" />
                  <div>
                    <div class="flex items-center gap-1.5">
                      <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                        硬件护栏与定时（电源本机）
                      </h2>
                      <HelpTip
                        text="写入 AX PP300S 电源芯片内部执行（断开电脑也有效）。支持离线编辑保存，连接电源后随配置覆盖自动同步。"
                      />
                    </div>
                    <p class="mt-0.5 text-[11px] text-zinc-500">
                      电源本机保护阈值与定时，离线保存、联机同步
                    </p>
                  </div>
                </div>

                <button
                  class="inline-flex h-7 shrink-0 items-center gap-1 rounded-md border border-zinc-300 bg-white px-2.5 text-[11px] font-medium text-zinc-700 transition hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100"
                  title="根据当前软件安全护栏自动推算 OVP/OCP/OPP/OTP（仅填入草稿）"
                  @click="fillHwGuardFromSafety"
                >
                  <Sparkles class="h-3 w-3" />
                  <span>按安全护栏推算</span>
                </button>
              </div>

              <!-- 2x3 硬件护栏草稿网格 -->
              <div
                class="grid grid-cols-2 gap-x-3 gap-y-2.5 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
              >
                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">过压 OVP</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="hwGuardFieldErrors.ovp_v ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ hwGuardFieldErrors.ovp_v || "0~30.5V · 数字/曲线" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftHwGuard.ovp_v"
                      type="text"
                      inputmode="decimal"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs font-semibold text-zinc-950 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-50"
                      :class="
                        hwGuardFieldErrors.ovp_v
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitHwGuard"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">V</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">过流 OCP</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="hwGuardFieldErrors.ocp_a ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ hwGuardFieldErrors.ocp_a || "0~10.5A · 数字/曲线" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftHwGuard.ocp_a"
                      type="text"
                      inputmode="decimal"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs font-semibold text-zinc-950 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-50"
                      :class="
                        hwGuardFieldErrors.ocp_a
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitHwGuard"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">A</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">过功率 OPP</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="hwGuardFieldErrors.opp_w ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ hwGuardFieldErrors.opp_w || "10~310W · 全界面" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftHwGuard.opp_w"
                      type="text"
                      inputmode="numeric"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-100"
                      :class="
                        hwGuardFieldErrors.opp_w
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitHwGuard"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">W</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">过温 OTP</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="hwGuardFieldErrors.otp_c ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ hwGuardFieldErrors.otp_c || "60~100℃ · 全界面" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftHwGuard.otp_c"
                      type="text"
                      inputmode="numeric"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-100"
                      :class="
                        hwGuardFieldErrors.otp_c
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitHwGuard"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">℃</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">延时 DELAY</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="hwGuardFieldErrors.delay_s ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ hwGuardFieldErrors.delay_s || "0~9999s (0=关)" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftHwGuard.delay_s"
                      type="text"
                      inputmode="numeric"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-100"
                      :class="
                        hwGuardFieldErrors.delay_s
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitHwGuard"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">s</span>
                  </div>
                </div>

                <div class="flex items-center justify-between gap-1.5">
                  <div class="min-w-0">
                    <label class="block whitespace-nowrap text-[11px] font-medium text-zinc-800 dark:text-zinc-200">翻转 REV</label>
                    <div
                      class="truncate font-mono-num text-[10px]"
                      :class="hwGuardFieldErrors.rev_s ? 'text-red-500' : 'text-zinc-400'"
                    >
                      {{ hwGuardFieldErrors.rev_s || "0~9999s (0=关)" }}
                    </div>
                  </div>
                  <div class="relative flex shrink-0 items-center">
                    <input
                      v-model="draftHwGuard.rev_s"
                      type="text"
                      inputmode="numeric"
                      autocomplete="off"
                      class="h-7 w-[78px] rounded border bg-white pr-5 pl-1.5 text-right font-mono-num text-xs text-zinc-900 focus:outline-none xl:w-22 dark:bg-[#14171f] dark:text-zinc-100"
                      :class="
                        hwGuardFieldErrors.rev_s
                          ? 'border-red-500'
                          : 'border-zinc-300 focus:border-zinc-900 dark:border-zinc-700 dark:focus:border-zinc-300'
                      "
                      @keydown.enter="requestSubmitHwGuard"
                    />
                    <span class="pointer-events-none absolute right-1.5 font-mono-num text-[10px] text-zinc-400">s</span>
                  </div>
                </div>
              </div>

              <p class="text-[11px] leading-relaxed text-zinc-500">
                AX PP300 协议不支持回读机内硬件保护值；建议在此保存后配合下方「连接后配置覆盖」，确保每次联机硬件保护与软件完全一致。
              </p>
            </div>

            <!-- 硬件护栏显式上送条 -->
            <div
              class="flex items-center justify-between gap-2 rounded-md border px-2.5 py-2 text-xs"
              :class="
                hasUnsavedHwGuardChanges
                  ? 'border-amber-300 bg-amber-50/70 dark:border-amber-500/40 dark:bg-amber-500/10'
                  : 'border-zinc-200 bg-zinc-50/60 dark:border-zinc-800 dark:bg-[#0d0f14]'
              "
            >
              <span
                class="truncate text-[11px] font-medium"
                :class="
                  hasHwGuardErrors
                    ? 'text-red-600 dark:text-red-400'
                    : hasUnsavedHwGuardChanges
                      ? 'text-amber-800 dark:text-amber-300'
                      : 'text-zinc-500'
                "
              >
                {{
                  hasHwGuardErrors
                    ? "请修正红色输入项"
                    : hasUnsavedHwGuardChanges
                      ? `${hwGuardDiffs.length} 项待同步（需弹窗确认）`
                      : conn.status.connected
                        ? "已与本地一致（可强制重新写入电源）"
                        : "已保存本地，联机后自动覆盖"
                }}
              </span>

              <div class="flex shrink-0 items-center gap-1.5">
                <button
                  :disabled="!hasUnsavedHwGuardChanges"
                  class="inline-flex h-7 items-center gap-1 rounded border border-zinc-300 bg-white px-2 text-[11px] font-medium text-zinc-700 enabled:hover:border-zinc-900 disabled:opacity-35 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#1c202a] dark:enabled:hover:text-zinc-100"
                  @click="resetHwGuardDraft"
                >
                  <RotateCcw class="h-3 w-3" />
                  <span>重置</span>
                </button>
                <button
                  :disabled="hasHwGuardErrors || (!hasUnsavedHwGuardChanges && !conn.status.connected)"
                  class="inline-flex h-7 items-center gap-1 rounded bg-zinc-900 px-2.5 text-[11px] font-semibold text-white transition enabled:hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
                  @click="requestSubmitHwGuard"
                >
                  <Send class="h-3 w-3" />
                  <span>{{ conn.status.connected ? "上送同步" : "保存配置" }}</span>
                </button>
              </div>
            </div>
          </div>
        </div>

        <!-- 底部通栏卡：连接后配置覆盖 -->
        <div
          class="flex flex-col gap-3 rounded-lg border border-zinc-200 bg-white p-4 dark:border-zinc-800/90 dark:bg-[#111318]"
        >
          <div class="flex flex-wrap items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <Upload class="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
              <div>
                <div class="flex items-center gap-1.5">
                  <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                    连接后配置覆盖
                  </h2>
                  <HelpTip
                    text="连接电源成功后自动按「硬件护栏 → 限流 → 电压」顺序将当前软件配置覆盖下发到电源，绝不会自动开启输出开关 (0x08)。"
                  />
                </div>
                <p class="mt-0.5 text-[11px] text-zinc-500">
                  自动同步硬件护栏与电压/电流设定到电源本机，可自由开关下发前确认弹窗
                </p>
              </div>
            </div>

            <button
              :disabled="!conn.status.connected || ctrl.overriding || ctrl.shadowPreviewItems.length === 0"
              class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md bg-zinc-900 px-3 text-xs font-medium text-white transition enabled:hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
              @click="ctrl.requestManualShadowOverride()"
            >
              <Upload class="h-3.5 w-3.5" />
              <span>{{ ctrl.overriding ? "下发中..." : "立即覆盖到电源" }}</span>
            </button>
          </div>

          <div class="grid grid-cols-2 gap-3 text-xs">
            <div
              class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              <div class="min-w-0">
                <div class="font-medium text-zinc-900 dark:text-zinc-100">连接后自动覆盖配置</div>
                <div class="mt-0.5 text-[10px] text-zinc-500">
                  {{ ctrl.connectSync.sync_on_connect ? "连接电源后自动触发覆盖下发" : "仅手动点击时下发" }}
                </div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="ctrl.connectSync.sync_on_connect"
                class="relative inline-flex h-4 w-7 shrink-0 items-center rounded-full transition-colors"
                :class="ctrl.connectSync.sync_on_connect ? 'bg-emerald-500' : 'bg-zinc-300 dark:bg-zinc-700'"
                @click="ctrl.updateConnectSync({ sync_on_connect: !ctrl.connectSync.sync_on_connect })"
              >
                <span
                  class="h-3 w-3 !translate-y-0 rounded-full bg-white shadow-sm transition-transform"
                  :class="ctrl.connectSync.sync_on_connect ? 'translate-x-3.5' : 'translate-x-0.5'"
                />
              </button>
            </div>

            <div
              class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              <div class="min-w-0">
                <div class="font-medium text-zinc-900 dark:text-zinc-100">下发前弹窗确认</div>
                <div
                  class="mt-0.5 text-[10px]"
                  :class="
                    ctrl.connectSync.confirm_before_sync
                      ? 'text-zinc-500'
                      : 'text-amber-600 dark:text-amber-400'
                  "
                >
                  {{
                    ctrl.connectSync.confirm_before_sync
                      ? "下发前展示完整参数清单并等待确认（推荐）"
                      : "已关闭弹窗，连接后直接覆盖下发"
                  }}
                </div>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="ctrl.connectSync.confirm_before_sync"
                class="relative inline-flex h-4 w-7 shrink-0 items-center rounded-full transition-colors"
                :class="
                  ctrl.connectSync.confirm_before_sync
                    ? 'bg-emerald-500'
                    : 'bg-zinc-300 dark:bg-zinc-700'
                "
                @click="
                  ctrl.updateConnectSync({
                    confirm_before_sync: !ctrl.connectSync.confirm_before_sync,
                  })
                "
              >
                <span
                  class="h-3 w-3 !translate-y-0 rounded-full bg-white shadow-sm transition-transform"
                  :class="ctrl.connectSync.confirm_before_sync ? 'translate-x-3.5' : 'translate-x-0.5'"
                />
              </button>
            </div>
          </div>

          <div
            class="grid grid-cols-12 gap-2 rounded-md border border-zinc-200/80 bg-zinc-50/60 px-3 py-2 font-mono-num text-[11px] dark:border-zinc-800 dark:bg-[#0d0f14]"
          >
            <div class="col-span-8 flex flex-wrap items-center gap-1.5">
              <span class="font-sans text-[10px] font-medium text-zinc-400">已存硬件护栏：</span>
              <span v-if="ctrl.hwGuardPreviewItems.length === 0" class="font-sans text-[11px] text-zinc-400">
                未配置
              </span>
              <span
                v-for="item in ctrl.hwGuardPreviewItems"
                :key="item.key"
                class="rounded border border-emerald-200/80 bg-emerald-50/70 px-1.5 py-0.5 text-[10.5px] text-emerald-800 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300"
              >
                {{ item.key.toUpperCase() }} {{ item.valueText }}
              </span>
            </div>
            <div class="col-span-4 flex flex-wrap items-center gap-1.5 border-l border-zinc-200 pl-2.5 dark:border-zinc-800">
              <span class="font-sans text-[10px] font-medium text-zinc-400">输出设定：</span>
              <span v-if="ctrl.setpointPreviewItems.length === 0" class="font-sans text-[11px] text-zinc-400">
                未记录
              </span>
              <span
                v-for="item in ctrl.setpointPreviewItems"
                :key="item.key"
                class="rounded border border-zinc-200 bg-white px-1.5 py-0.5 text-[10.5px] text-zinc-700 dark:border-zinc-700/80 dark:bg-[#14171f] dark:text-zinc-300"
              >
                {{ item.key.toUpperCase() }} {{ item.valueText }}
              </span>
            </div>
          </div>
        </div>
      </div>

      <!-- ==================== 分组 2：MCP AI 服务 ==================== -->
      <div v-else-if="activeSection === 'mcp'" key="mcp" class="grid grid-cols-12 gap-3">
        <!-- 左卡：服务控制与权限 -->
        <div
          class="col-span-5 flex flex-col justify-between gap-3 rounded-lg border border-zinc-200 bg-white p-4 dark:border-zinc-800/90 dark:bg-[#111318]"
        >
          <div class="space-y-3">
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <Bot
                  class="h-4 w-4 shrink-0"
                  :class="mcp.status.running ? 'text-emerald-500' : 'text-zinc-400'"
                />
                <div>
                  <div class="flex items-center gap-1.5">
                    <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                      MCP AI 服务
                    </h2>
                    <HelpTip
                      text="仅监听本机 127.0.0.1 并校验本地 Origin，允许 AI 客户端调查波形、告警、串口帧并按权限操控上位机。"
                    />
                  </div>
                  <p class="mt-0.5 text-[11px] text-zinc-500">
                    Streamable HTTP · SSE · Stdio 桥接
                  </p>
                </div>
              </div>

              <button
                :disabled="mcp.busy"
                class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md border px-3 text-xs font-semibold transition disabled:cursor-not-allowed disabled:opacity-40"
                :class="
                  mcp.status.running
                    ? 'border-emerald-600 bg-emerald-600 text-white enabled:hover:bg-emerald-700 dark:border-emerald-500/50 dark:bg-emerald-500/15 dark:text-emerald-300 dark:enabled:hover:border-emerald-400/75 dark:enabled:hover:bg-emerald-500/25'
                    : 'border-zinc-900 bg-zinc-900 text-white enabled:hover:bg-zinc-700 dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white'
                "
                @click="mcp.updateSettings({ enabled: !mcp.status.enabled })"
              >
                <Power class="h-3.5 w-3.5" />
                <span>{{ mcp.status.running ? "运行中" : "启动服务" }}</span>
              </button>
            </div>

            <!-- 监听地址与端口 -->
            <div
              class="space-y-2 rounded-md border border-zinc-200 bg-zinc-50/70 p-3 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              <div class="flex items-center justify-between gap-2">
                <div class="flex min-w-0 items-center gap-1.5 font-mono-num text-[11px]">
                  <span
                    class="h-2 w-2 shrink-0 rounded-full"
                    :class="
                      mcp.status.running
                        ? 'bg-emerald-500'
                        : mcp.status.last_error
                          ? 'bg-red-500'
                          : 'bg-zinc-400'
                    "
                  />
                  <span class="truncate font-semibold text-zinc-900 dark:text-zinc-100">
                    {{ mcp.status.endpoint_url }}
                  </span>
                </div>
                <button
                  class="inline-flex h-6 shrink-0 items-center gap-1 rounded border border-zinc-300 bg-white px-2 text-[10px] font-medium text-zinc-700 hover:border-zinc-900 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100"
                  @click="copyWithFeedback(mcp.status.endpoint_url, ' MCP 地址', 'url')"
                >
                  <Check v-if="copiedKey === 'url'" class="h-3 w-3 text-emerald-500" />
                  <Copy v-else class="h-3 w-3" />
                  <span>{{ copiedKey === "url" ? "已复制" : "复制" }}</span>
                </button>
              </div>

              <div class="flex items-center justify-between gap-2 border-t border-zinc-200/80 pt-2 dark:border-zinc-800">
                <span class="text-[11px] text-zinc-500">本机监听端口 (1024~65535)</span>
                <div class="flex items-center gap-1.5">
                  <input
                    v-model="draftMcpPort"
                    type="text"
                    inputmode="numeric"
                    class="h-7 w-20 rounded border border-zinc-300 bg-white px-2 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
                    @keydown.enter="applyMcpPort"
                  />
                  <button
                    :disabled="mcp.busy"
                    class="h-7 rounded border border-zinc-300 bg-white px-2.5 text-[11px] font-medium text-zinc-700 enabled:hover:border-zinc-900 disabled:opacity-40 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#1c202a] dark:enabled:hover:text-zinc-100"
                    @click="applyMcpPort"
                  >
                    应用
                  </button>
                </div>
              </div>
            </div>

            <p
              v-if="mcp.status.last_error"
              class="rounded-md border border-red-300 bg-red-50 px-3 py-1.5 text-[11px] text-red-700 dark:border-red-500/40 dark:bg-red-500/10 dark:text-red-400"
            >
              {{ mcp.status.last_error }}
            </p>

            <!-- 权限控制 -->
            <div class="space-y-2 text-xs">
              <div
                class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 dark:border-zinc-800 dark:bg-[#0d0f14]"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-1 font-medium text-zinc-900 dark:text-zinc-100">
                    <span>允许 AI 操控上位机</span>
                    <HelpTip
                      text="关闭后进入只读诊断模式（AI 仅可查状态/波形/日志，急停与关闭输出始终放行）。"
                    />
                  </div>
                  <div class="mt-0.5 text-[10px] text-zinc-500">
                    {{ mcp.status.allow_control ? "完整控制模式（受安全护栏拦截）" : "只读诊断模式（急停放行）" }}
                  </div>
                </div>
                <button
                  type="button"
                  role="switch"
                  :aria-checked="mcp.status.allow_control"
                  :disabled="mcp.busy"
                  class="relative inline-flex h-4 w-7 shrink-0 items-center rounded-full transition-colors disabled:opacity-40"
                  :class="mcp.status.allow_control ? 'bg-emerald-500' : 'bg-zinc-300 dark:bg-zinc-700'"
                  @click="mcp.updateSettings({ allow_control: !mcp.status.allow_control })"
                >
                  <span
                    class="h-3 w-3 !translate-y-0 rounded-full bg-white shadow-sm transition-transform"
                    :class="mcp.status.allow_control ? 'translate-x-3.5' : 'translate-x-0.5'"
                  />
                </button>
              </div>

              <div
                class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 transition dark:border-zinc-800 dark:bg-[#0d0f14]"
                :class="{ 'opacity-50': !mcp.status.allow_control }"
              >
                <div class="min-w-0">
                  <div class="flex items-center gap-1 font-medium text-zinc-900 dark:text-zinc-100">
                    <span>允许发送原始 Hex 帧</span>
                    <HelpTip
                      variant="warn"
                      text="允许 AI 下发自定义十六进制协议帧，电压/电流原始帧同样受 Rust 安全上限硬锁保护。"
                    />
                  </div>
                  <div class="mt-0.5 text-[10px] text-zinc-500">
                    {{ mcp.status.allow_raw_hex ? "已开放底层原始协议帧" : "默认关闭防误发" }}
                  </div>
                </div>
                <button
                  type="button"
                  role="switch"
                  :aria-checked="mcp.status.allow_raw_hex"
                  :disabled="mcp.busy || !mcp.status.allow_control"
                  class="relative inline-flex h-4 w-7 shrink-0 items-center rounded-full transition-colors disabled:cursor-not-allowed disabled:opacity-40"
                  :class="mcp.status.allow_raw_hex ? 'bg-amber-500' : 'bg-zinc-300 dark:bg-zinc-700'"
                  @click="mcp.updateSettings({ allow_raw_hex: !mcp.status.allow_raw_hex })"
                >
                  <span
                    class="h-3 w-3 !translate-y-0 rounded-full bg-white shadow-sm transition-transform"
                    :class="mcp.status.allow_raw_hex ? 'translate-x-3.5' : 'translate-x-0.5'"
                  />
                </button>
              </div>
            </div>
          </div>

          <div
            class="flex items-center justify-between border-t border-zinc-100 pt-3 text-[11px] text-zinc-500 dark:border-zinc-800/80"
          >
            <div class="flex items-center gap-3 font-mono-num">
              <span>请求 {{ mcp.status.total_requests }}</span>
              <span>SSE {{ mcp.status.active_sse_clients }}</span>
            </div>
            <button
              v-if="mcp.status.enabled"
              class="inline-flex items-center gap-1 rounded border border-zinc-300 bg-white px-2.5 py-1 text-[11px] font-medium text-zinc-700 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100"
              @click="hexLog.openTab('mcp')"
            >
              <ScrollText class="h-3 w-3" />
              <span>查看审计日志 ({{ mcp.logs.length }})</span>
            </button>
          </div>
        </div>

        <!-- 右卡：AI 客户端接入配置 -->
        <div
          class="col-span-7 flex flex-col justify-between gap-3 rounded-lg border border-zinc-200 bg-white p-4 text-xs dark:border-zinc-800/90 dark:bg-[#111318]"
        >
          <div class="space-y-3">
            <div class="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                  AI 客户端接入配置
                </h3>
                <p class="mt-0.5 text-[11px] text-zinc-500">
                  内置 32 个诊断与控制工具 · 5 个只读资源 · 3 个排查提示词模板
                </p>
              </div>
              <div
                class="flex rounded-md border border-zinc-200 bg-zinc-100 p-0.5 text-[11px] dark:border-zinc-800 dark:bg-[#0d0f14]"
              >
                <button
                  class="inline-flex h-6 items-center justify-center rounded px-2 font-medium transition"
                  :class="
                    clientTab === 'http'
                      ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                      : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                  "
                  @click="clientTab = 'http'"
                >
                  <span class="mono-opt">Streamable HTTP</span>
                </button>
                <button
                  class="inline-flex h-6 items-center justify-center rounded px-2 font-medium transition"
                  :class="
                    clientTab === 'sse'
                      ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                      : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                  "
                  @click="clientTab = 'sse'"
                >
                  <span class="mono-opt">Legacy SSE</span>
                </button>
                <button
                  class="inline-flex h-6 items-center justify-center rounded px-2 font-medium transition"
                  :class="
                    clientTab === 'stdio'
                      ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                      : 'text-zinc-600 hover:text-zinc-950 dark:text-zinc-400 dark:hover:text-zinc-100'
                  "
                  @click="clientTab = 'stdio'"
                >
                  <span>Stdio 桥接</span>
                </button>
              </div>
            </div>

            <Transition name="panel-fade" mode="out-in">
            <div v-if="clientTab === 'http'" key="http" class="space-y-3">
              <p class="text-[11px] text-zinc-500">
                推荐用于 <b>Antigravity / Cursor / VS Code / Windsurf / Cherry Studio / Claude Code</b>：
              </p>
              <div class="relative">
                <pre
                  class="overflow-x-auto rounded-md border border-zinc-200 bg-zinc-950 p-3 font-mono-num text-[11px] leading-relaxed text-zinc-100 dark:border-zinc-800"
                >{{ mcp.streamableHttpConfigJson }}</pre>
                <button
                  class="absolute top-2 right-2 inline-flex items-center gap-1 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-[10px] text-zinc-200 hover:bg-zinc-800"
                  @click="copyWithFeedback(mcp.streamableHttpConfigJson, ' Streamable HTTP 配置', 'http')"
                >
                  <Check v-if="copiedKey === 'http'" class="h-3 w-3 text-emerald-400" />
                  <Copy v-else class="h-3 w-3" />
                  <span>{{ copiedKey === "http" ? "已复制" : "复制 JSON" }}</span>
                </button>
              </div>
              <div
                class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50 px-3 py-2 dark:border-zinc-800 dark:bg-[#0d0f14]"
              >
                <div class="flex min-w-0 items-center gap-1.5 font-mono-num text-[11px] text-zinc-700 dark:text-zinc-300">
                  <Terminal class="h-3.5 w-3.5 shrink-0 text-zinc-400" />
                  <span class="truncate">{{ mcp.claudeCodeCliCmd }}</span>
                </div>
                <button
                  class="shrink-0 rounded border border-zinc-300 bg-white px-2 py-0.5 text-[10px] font-medium text-zinc-700 hover:border-zinc-900 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100"
                  @click="copyWithFeedback(mcp.claudeCodeCliCmd, ' CLI 命令', 'cli')"
                >
                  {{ copiedKey === "cli" ? "已复制" : "复制命令" }}
                </button>
              </div>
            </div>

            <div v-else-if="clientTab === 'sse'" key="sse" class="space-y-3">
              <p class="text-[11px] text-zinc-500">
                兼容旧版 HTTP + SSE（<code>/sse</code> + <code>/messages</code>）协议客户端：
              </p>
              <div class="relative">
                <pre
                  class="overflow-x-auto rounded-md border border-zinc-200 bg-zinc-950 p-3 font-mono-num text-[11px] leading-relaxed text-zinc-100 dark:border-zinc-800"
                >{{ mcp.sseConfigJson }}</pre>
                <button
                  class="absolute top-2 right-2 inline-flex items-center gap-1 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-[10px] text-zinc-200 hover:bg-zinc-800"
                  @click="copyWithFeedback(mcp.sseConfigJson, ' SSE 配置', 'sse')"
                >
                  <Check v-if="copiedKey === 'sse'" class="h-3 w-3 text-emerald-400" />
                  <Copy v-else class="h-3 w-3" />
                  <span>{{ copiedKey === "sse" ? "已复制" : "复制 JSON" }}</span>
                </button>
              </div>
            </div>

            <div v-else key="stdio" class="space-y-3">
              <p class="text-[11px] text-zinc-500">
                适用于 <b>Claude Desktop</b> 等仅支持本地 <code>stdio</code> 的客户端，不弹窗直接桥接到当前运行中的上位机：
              </p>
              <div class="relative">
                <pre
                  class="overflow-x-auto rounded-md border border-zinc-200 bg-zinc-950 p-3 font-mono-num text-[11px] leading-relaxed text-zinc-100 dark:border-zinc-800"
                >{{ mcp.stdioConfigJson }}</pre>
                <button
                  class="absolute top-2 right-2 inline-flex items-center gap-1 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-[10px] text-zinc-200 hover:bg-zinc-800"
                  @click="copyWithFeedback(mcp.stdioConfigJson, ' Stdio 配置', 'stdio')"
                >
                  <Check v-if="copiedKey === 'stdio'" class="h-3 w-3 text-emerald-400" />
                  <Copy v-else class="h-3 w-3" />
                  <span>{{ copiedKey === "stdio" ? "已复制" : "复制 JSON" }}</span>
                </button>
              </div>
            </div>
            </Transition>
          </div>

          <div
            class="flex items-start gap-2 rounded-md border border-zinc-200/80 bg-zinc-50/70 px-3 py-2 text-[11px] text-zinc-500 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400"
          >
            <ShieldCheck class="mt-0.5 h-3.5 w-3.5 shrink-0 text-emerald-500" />
            <span>
              所有 AI 发起的调压、限流及烧机操作均实时同步到界面并受「保护与同步」中的安全上限硬锁拦截。
            </span>
          </div>
        </div>
      </div>

      <!-- ==================== 分组 3：外观与提示音 ==================== -->
      <div v-else-if="activeSection === 'general'" key="general" class="grid grid-cols-12 gap-3">
        <!-- 左卡：外观与主题 -->
        <div
          class="col-span-6 flex flex-col gap-3 rounded-lg border border-zinc-200 bg-white p-4 dark:border-zinc-800/90 dark:bg-[#111318]"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <Palette class="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
              <div>
                <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                  外观与主题
                </h2>
                <p class="mt-0.5 text-[11px] text-zinc-500">
                  自动记忆主题选择，同步切换窗口标题栏与实时波形配色
                </p>
              </div>
            </div>
            <span
              class="rounded border border-zinc-200 bg-zinc-50 px-2 py-0.5 font-mono-num text-[10px] font-medium text-zinc-600 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400"
            >
              {{ themeStore.label }}
            </span>
          </div>

          <div class="grid grid-cols-3 gap-2">
            <button
              v-for="opt in themeOptions"
              :key="opt.mode"
              class="flex flex-col items-start gap-1.5 rounded-md border p-3 text-left transition"
              :class="
                themeStore.mode === opt.mode
                  ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#1e2533] dark:text-zinc-50 dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.07)]'
                  : 'border-zinc-200 bg-zinc-50/70 text-zinc-700 hover:border-zinc-400 hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#171b24]'
              "
              @click="themeStore.setMode(opt.mode)"
            >
              <div class="flex items-center gap-1.5 text-xs font-semibold">
                <Monitor v-if="opt.mode === 'system'" class="h-3.5 w-3.5 shrink-0" />
                <Sun v-else-if="opt.mode === 'light'" class="h-3.5 w-3.5 shrink-0" />
                <Moon v-else class="h-3.5 w-3.5 shrink-0" />
                <span>{{ opt.label }}</span>
              </div>
              <div
                class="text-[10px] leading-snug"
                :class="
                  themeStore.mode === opt.mode
                    ? 'text-zinc-300 dark:text-zinc-400'
                    : 'text-zinc-400 dark:text-zinc-500'
                "
              >
                {{ opt.desc }}
              </div>
            </button>
          </div>
        </div>

        <!-- 右卡：声光提示与试听 -->
        <div
          class="col-span-6 flex flex-col gap-3 rounded-lg border border-zinc-200 bg-white p-4 dark:border-zinc-800/90 dark:bg-[#111318]"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <VolumeX v-if="tel.muted" class="h-4 w-4 text-zinc-400" />
              <Volume2 v-else class="h-4 w-4 text-zinc-600 dark:text-zinc-300" />
              <div>
                <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                  声光提示与试听
                </h2>
                <p class="mt-0.5 text-[11px] text-zinc-500">
                  离线 Web Audio 本地合成，不离显微镜即可感知限流与短路解除
                </p>
              </div>
            </div>

            <button
              class="inline-flex h-7 items-center gap-1.5 rounded-md border px-2.5 text-xs font-medium transition"
              :class="
                tel.muted
                  ? 'border-zinc-300 bg-zinc-100 text-zinc-500 hover:border-zinc-500 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-400 dark:hover:border-zinc-500 dark:hover:bg-[#1c202a] dark:hover:text-zinc-200'
                  : 'border-zinc-900 bg-zinc-900 text-white hover:bg-zinc-700 dark:border-emerald-500/45 dark:bg-emerald-500/15 dark:text-emerald-300 dark:hover:border-emerald-400/70 dark:hover:bg-emerald-500/25'
              "
              @click="tel.toggleMute()"
            >
              <VolumeX v-if="tel.muted" class="h-3.5 w-3.5" />
              <Volume2 v-else class="h-3.5 w-3.5" />
              <span>{{ tel.muted ? "已静音" : "提示音开启" }}</span>
            </button>
          </div>

          <div class="grid grid-cols-2 gap-2">
            <button
              class="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 text-xs font-medium text-zinc-700 transition hover:border-zinc-900 hover:bg-white hover:text-zinc-950 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-500 dark:hover:bg-[#171b24] dark:hover:text-zinc-100"
              @click="audioAlert.playConnected()"
            >
              <Volume2 class="h-3.5 w-3.5 text-sky-500" />
              <span>试听：串口连接</span>
            </button>
            <button
              class="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 text-xs font-medium text-zinc-700 transition hover:border-zinc-900 hover:bg-white hover:text-zinc-950 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-500 dark:hover:bg-[#171b24] dark:hover:text-zinc-100"
              @click="audioAlert.playEnteredCc()"
            >
              <Volume2 class="h-3.5 w-3.5 text-amber-500" />
              <span>试听：进入 CC 限流</span>
            </button>
            <button
              class="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 text-xs font-medium text-zinc-700 transition hover:border-emerald-500 hover:bg-white hover:text-emerald-700 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-emerald-400 dark:hover:bg-[#171b24] dark:hover:text-emerald-400"
              @click="audioAlert.playShortCleared()"
            >
              <CheckCircle2 class="h-3.5 w-3.5 text-emerald-500" />
              <span>试听：短路解除</span>
            </button>
            <button
              class="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 text-xs font-medium text-zinc-700 transition hover:border-red-500 hover:bg-white hover:text-red-600 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-red-400 dark:hover:bg-[#171b24] dark:hover:text-red-400"
              @click="audioAlert.playWarning()"
            >
              <Volume2 class="h-3.5 w-3.5 text-red-500" />
              <span>试听：异常强告警</span>
            </button>
          </div>
        </div>

        <!-- 下方通栏：遥测轮询采样频率 (0xFF) -->
        <div
          class="col-span-12 flex flex-col gap-3 rounded-lg border border-zinc-200 bg-white p-4 dark:border-zinc-800/90 dark:bg-[#111318]"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <Activity class="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
              <div>
                <div class="flex items-center gap-1.5">
                  <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                    遥测采样频率 (0xFF)
                  </h2>
                  <HelpTip
                    text="控制上位机定时向电源发送 0xFF 状态查询帧的频率，直接决定实时数显、波形刷新密度与短路解除检测响应速度。"
                  />
                </div>
                <p class="mt-0.5 text-[11px] text-zinc-500">
                  按所选频率轮询电压、电流、功率、温度与 CV/CC 状态，连接串口后即时生效
                </p>
              </div>
            </div>
            <span
              class="rounded border border-zinc-200 bg-zinc-50 px-2 py-0.5 font-mono-num text-[10px] font-semibold text-zinc-700 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300"
            >
              {{ conn.status.poll_hz }} Hz
            </span>
          </div>

          <div class="grid grid-cols-3 gap-2">
            <button
              v-for="opt in pollRateOptions"
              :key="opt.hz"
              class="flex flex-col items-start gap-1.5 rounded-md border p-3 text-left transition"
              :class="
                conn.status.poll_hz === opt.hz
                  ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#1e2533] dark:text-zinc-50 dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.07)]'
                  : 'border-zinc-200 bg-zinc-50/70 text-zinc-700 hover:border-zinc-400 hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#171b24]'
              "
              @click="conn.setPollHz(opt.hz)"
            >
              <div class="flex w-full items-center justify-between gap-2 text-xs font-semibold">
                <span class="font-mono-num">{{ opt.title }}</span>
                <span
                  class="rounded px-1.5 py-0.5 font-mono-num text-[10px]"
                  :class="
                    conn.status.poll_hz === opt.hz
                      ? 'bg-white/15 text-zinc-100 dark:bg-zinc-700/80 dark:text-zinc-100'
                      : 'bg-zinc-200/70 text-zinc-500 dark:bg-zinc-800 dark:text-zinc-400'
                  "
                >
                  {{ opt.period }}
                </span>
              </div>
              <div
                class="text-[10px] leading-snug"
                :class="
                  conn.status.poll_hz === opt.hz
                    ? 'text-zinc-300 dark:text-zinc-400'
                    : 'text-zinc-400 dark:text-zinc-500'
                "
              >
                {{ opt.desc }}
              </div>
            </button>
          </div>
        </div>
      </div>

      <!-- ==================== 分组 4：模拟电源与演练 ==================== -->
      <div v-else key="sim" class="flex flex-col gap-3">
        <div
          class="flex flex-col gap-3 rounded-lg border border-zinc-200 bg-white p-4 dark:border-zinc-800/90 dark:bg-[#111318]"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex items-center gap-2">
              <PlugZap
                class="h-4 w-4"
                :class="conn.status.is_mock ? 'text-emerald-500' : 'text-zinc-400'"
              />
              <div>
                <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                  内置物理仿真电源 (MOCK-PP300S)
                </h2>
                <p class="mt-0.5 text-[11px] text-zinc-500">
                  无需连接实体硬件即可演练死短路、漏电、脉冲烧机、短路解除自动断电与 MCP 自动化测试
                </p>
              </div>
            </div>

            <button
              :disabled="conn.connecting"
              class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md border px-3.5 text-xs font-semibold transition disabled:cursor-not-allowed disabled:opacity-40"
              :class="
                conn.status.connected && conn.status.is_mock
                  ? 'border-emerald-600 bg-emerald-600 text-white enabled:hover:bg-emerald-700 dark:border-emerald-500/50 dark:bg-emerald-500/15 dark:text-emerald-300 dark:enabled:hover:border-emerald-400/75 dark:enabled:hover:bg-emerald-500/25'
                  : 'border-zinc-900 bg-zinc-900 text-white enabled:hover:bg-zinc-700 dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white'
              "
              @click="handleMockConnect"
            >
              <PlugZap class="h-3.5 w-3.5" />
              <span>{{ conn.status.is_mock ? "退出模拟电源" : "启动模拟电源" }}</span>
            </button>
          </div>

          <div
            v-if="conn.status.is_mock"
            class="grid grid-cols-4 gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 font-mono-num text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
          >
            <div>
              <div class="text-[10px] text-zinc-400">VOUT</div>
              <div class="font-semibold text-zinc-900 dark:text-zinc-100">
                {{ tel.voltageV.toFixed(3) }} V
              </div>
            </div>
            <div>
              <div class="text-[10px] text-zinc-400">IOUT</div>
              <div class="font-semibold text-blue-600 dark:text-sky-400">
                {{ tel.currentA.toFixed(3) }} A
              </div>
            </div>
            <div>
              <div class="text-[10px] text-zinc-400">R_EQ</div>
              <div class="font-semibold text-red-600 dark:text-red-400">
                {{ tel.resistanceOhm !== null ? `${tel.resistanceOhm.toFixed(2)} Ω` : "OPEN" }}
              </div>
            </div>
            <div>
              <div class="text-[10px] text-zinc-400">STATE</div>
              <div class="font-semibold text-zinc-900 dark:text-zinc-100">
                {{ tel.outputOn ? `ON · ${tel.mode}` : "STANDBY" }}
              </div>
            </div>
          </div>
        </div>

        <div
          class="flex flex-col gap-3 rounded-lg border border-zinc-200 bg-white p-4 dark:border-zinc-800/90 dark:bg-[#111318]"
        >
          <div class="flex items-center justify-between">
            <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
              仿真板卡负载场景切换
            </h3>
            <span class="text-[11px] text-zinc-400">
              {{ conn.status.is_mock ? "点击即时切换板卡等效阻抗" : "请先启动上方模拟电源" }}
            </span>
          </div>

          <div class="grid grid-cols-5 gap-2">
            <button
              :disabled="!conn.status.is_mock"
              class="flex flex-col items-start gap-1 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-left transition enabled:hover:border-red-500 enabled:hover:bg-white disabled:opacity-40 dark:border-zinc-800 dark:bg-[#0d0f14] dark:enabled:hover:border-red-400 dark:enabled:hover:bg-[#171b24]"
              @click="shortStore.setMockProfile({ kind: 'dead_short', resistance_ohm: 0.45 })"
            >
              <span class="font-mono-num text-xs font-semibold text-red-600 dark:text-red-400">0.45 Ω</span>
              <span class="text-[11px] font-medium text-zinc-800 dark:text-zinc-200">死短路</span>
              <span class="text-[10px] text-zinc-400">MLCC 击穿 / 连锡</span>
            </button>

            <button
              :disabled="!conn.status.is_mock"
              class="flex flex-col items-start gap-1 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-left transition enabled:hover:border-amber-500 enabled:hover:bg-white disabled:opacity-40 dark:border-zinc-800 dark:bg-[#0d0f14] dark:enabled:hover:border-amber-400 dark:enabled:hover:bg-[#171b24]"
              @click="shortStore.setMockProfile({ kind: 'dead_short', resistance_ohm: 4.5 })"
            >
              <span class="font-mono-num text-xs font-semibold text-amber-600 dark:text-amber-400">4.50 Ω</span>
              <span class="text-[11px] font-medium text-zinc-800 dark:text-zinc-200">芯片漏电</span>
              <span class="text-[10px] text-zinc-400">LDO / 引脚低阻</span>
            </button>

            <button
              :disabled="!conn.status.is_mock"
              class="flex flex-col items-start gap-1 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-left transition enabled:hover:border-sky-500 enabled:hover:bg-white disabled:opacity-40 dark:border-zinc-800 dark:bg-[#0d0f14] dark:enabled:hover:border-sky-400 dark:enabled:hover:bg-[#171b24]"
              @click="
                shortStore.setMockProfile({
                  kind: 'intermittent_short',
                  short_ohm: 0.6,
                  normal_ohm: 35,
                })
              "
            >
              <span class="font-mono-num text-xs font-semibold text-sky-600 dark:text-sky-400">0.6↔35Ω</span>
              <span class="text-[11px] font-medium text-zinc-800 dark:text-zinc-200">间歇短路</span>
              <span class="text-[10px] text-zinc-400">周期跳变波动</span>
            </button>

            <button
              :disabled="!conn.status.is_mock"
              class="flex flex-col items-start gap-1 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-left transition enabled:hover:border-emerald-500 enabled:hover:bg-white disabled:opacity-40 dark:border-zinc-800 dark:bg-[#0d0f14] dark:enabled:hover:border-emerald-400 dark:enabled:hover:bg-[#171b24]"
              @click="shortStore.setMockProfile({ kind: 'normal_board', resistance_ohm: 33 })"
            >
              <span class="font-mono-num text-xs font-semibold text-emerald-600 dark:text-emerald-400">33.0 Ω</span>
              <span class="text-[11px] font-medium text-zinc-800 dark:text-zinc-200">正常板卡</span>
              <span class="text-[10px] text-zinc-400">稳压 CV 供电</span>
            </button>

            <button
              :disabled="!conn.status.is_mock"
              class="flex flex-col items-start justify-between gap-1 rounded-md border border-emerald-300 bg-emerald-50/80 p-2.5 text-left text-emerald-800 transition enabled:hover:border-emerald-500 enabled:hover:bg-emerald-100/80 disabled:opacity-40 dark:border-emerald-500/40 dark:bg-emerald-500/12 dark:text-emerald-300 dark:enabled:hover:border-emerald-400 dark:enabled:hover:bg-emerald-500/20"
              @click="shortStore.triggerMockShortCleared()"
            >
              <div class="flex items-center gap-1 text-xs font-semibold">
                <CheckCircle2 class="h-3.5 w-3.5" />
                <span>吹掉电容</span>
              </div>
              <span class="text-[10px] text-emerald-700/80 dark:text-emerald-400/80">触发 CC→CV 解除检测</span>
            </button>
          </div>
        </div>
      </div>
      </Transition>
    </section>
  </div>

  <!-- 软件安全护栏上送二次确认弹窗 -->
  <Teleport to="body">
    <Transition name="modal-pop">
    <div
      v-if="confirmOpen && parsedNextSafety"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
      @click.self="!applyingSafety && (confirmOpen = false)"
    >
      <div
        class="modal-panel flex w-full max-w-[480px] flex-col overflow-hidden rounded-xl border border-zinc-200/90 bg-white bg-clip-padding shadow-2xl dark:border-zinc-700/90 dark:bg-[#111318]"
      >
        <div
          class="flex items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800"
        >
          <div class="flex items-center gap-2">
            <AlertTriangle v-if="safetyRiskWarnings.length > 0" class="h-4 w-4 text-amber-500" />
            <ShieldCheck v-else class="h-4 w-4 text-emerald-500" />
            <h3 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
              确认上送安全护栏设置
            </h3>
          </div>
          <button
            :disabled="applyingSafety"
            class="rounded-md p-1 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-900 disabled:opacity-40 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
            @click="confirmOpen = false"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <div class="space-y-3 p-4 text-xs">
          <div
            v-if="safetyRiskWarnings.length > 0"
            class="space-y-1 rounded-lg border border-red-300 bg-red-50/80 px-3 py-2.5 text-[11px] leading-relaxed text-red-800 dark:border-red-500/45 dark:bg-red-500/10 dark:text-red-300"
          >
            <div class="font-semibold">高风险护栏放宽提示</div>
            <p v-for="(w, idx) in safetyRiskWarnings" :key="idx">• {{ w }}</p>
          </div>

          <div class="overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-800">
            <div
              class="border-b border-zinc-100 bg-zinc-50 px-3 py-1.5 text-[11px] font-medium text-zinc-500 dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              以下 {{ safetyDiffs.length }} 项护栏参数将被应用到 Rust 后端并持久保存：
            </div>
            <div class="divide-y divide-zinc-100 dark:divide-zinc-800/70">
              <div
                v-for="item in safetyDiffs"
                :key="item.label"
                class="flex items-center justify-between gap-3 px-3 py-2"
              >
                <span class="font-medium text-zinc-700 dark:text-zinc-300">{{ item.label }}</span>
                <div class="flex items-center gap-1.5 font-mono-num text-[11px]">
                  <span class="text-zinc-400 line-through">{{ item.before }}</span>
                  <span class="text-zinc-400">→</span>
                  <span
                    class="font-semibold"
                    :class="
                      item.risky
                        ? 'text-red-600 dark:text-red-400'
                        : 'text-emerald-700 dark:text-emerald-400'
                    "
                  >
                    {{ item.after }}
                  </span>
                </div>
              </div>
            </div>
          </div>

          <label
            v-if="derivedHwGuardForNextSafety"
            class="flex cursor-pointer items-start gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2 text-[11px] text-zinc-700 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300"
          >
            <input
              v-model="confirmSyncHwGuard"
              type="checkbox"
              class="mt-0.5 h-3.5 w-3.5 accent-zinc-900 dark:accent-zinc-200"
            />
            <div class="space-y-0.5">
              <div class="font-medium text-zinc-900 dark:text-zinc-100">
                同步更新电源本机硬件护栏
                <span class="font-normal text-zinc-500">
                  {{
                    conn.status.connected
                      ? "（立即写入电源并保存）"
                      : "（保存到本地，连接电源后自动覆盖下发）"
                  }}
                </span>
              </div>
              <div class="font-mono-num text-[10.5px] text-zinc-600 dark:text-zinc-400">
                OVP {{ (derivedHwGuardForNextSafety.ovp_mv / 1000).toFixed(2) }}V ·
                OCP {{ (derivedHwGuardForNextSafety.ocp_ma / 1000).toFixed(2) }}A ·
                OPP {{ derivedHwGuardForNextSafety.opp_watts }}W ·
                OTP {{ derivedHwGuardForNextSafety.otp_c }}℃
              </div>
            </div>
          </label>
        </div>

        <div
          class="flex items-center justify-end gap-2 border-t border-zinc-200 bg-zinc-50/70 px-4 py-3 dark:border-zinc-800 dark:bg-[#0d0f14]"
        >
          <button
            :disabled="applyingSafety"
            class="h-8 rounded-md border border-zinc-300 bg-white px-3.5 text-xs font-medium text-zinc-700 hover:bg-zinc-100 disabled:opacity-40 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:bg-zinc-800"
            @click="confirmOpen = false"
          >
            取消
          </button>
          <button
            :disabled="applyingSafety"
            class="inline-flex h-8 items-center gap-1.5 rounded-md px-4 text-xs font-semibold text-white transition disabled:opacity-40"
            :class="
              safetyRiskWarnings.length > 0
                ? 'bg-red-600 enabled:hover:bg-red-700'
                : 'bg-zinc-900 enabled:hover:bg-zinc-700 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white'
            "
            @click="confirmApplySafety"
          >
            <Check class="h-3.5 w-3.5" />
            <span>{{ applyingSafety ? "正在应用..." : "确认上送并生效" }}</span>
          </button>
        </div>
      </div>
    </div>
    </Transition>

    <!-- 硬件护栏独立上送确认弹窗 -->
    <Transition name="modal-pop">
    <div
      v-if="hwConfirmOpen && parsedNextHwGuard"
      class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
      @click.self="!applyingHwGuard && (hwConfirmOpen = false)"
    >
      <div
        class="modal-panel flex w-full max-w-[480px] flex-col overflow-hidden rounded-xl border border-zinc-200/90 bg-white bg-clip-padding shadow-2xl dark:border-zinc-700/90 dark:bg-[#111318]"
      >
        <div
          class="flex items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800"
        >
          <div class="flex items-center gap-2">
            <Cpu class="h-4 w-4 text-emerald-500" />
            <h3 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
              {{ conn.status.connected ? "确认保存并下发硬件护栏到电源" : "确认保存硬件护栏配置" }}
            </h3>
          </div>
          <button
            :disabled="applyingHwGuard"
            class="rounded-md p-1 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-900 disabled:opacity-40 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
            @click="hwConfirmOpen = false"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <div class="space-y-3 p-4 text-xs">
          <div class="overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-800">
            <div
              class="border-b border-zinc-100 bg-zinc-50 px-3 py-1.5 text-[11px] font-medium text-zinc-500 dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              {{
                conn.status.connected
                  ? "以下 6 项电源本机硬件保护与定时将保存并立即写入电源："
                  : "当前未连接电源，以下 6 项将保存并在连接电源后自动覆盖下发："
              }}
            </div>
            <div class="divide-y divide-zinc-100 font-mono-num dark:divide-zinc-800/70">
              <div class="flex items-center justify-between px-3 py-1.5">
                <span class="font-sans text-zinc-700 dark:text-zinc-300">过压保护 OVP</span>
                <span class="font-semibold text-zinc-950 dark:text-zinc-100">
                  {{ ((parsedNextHwGuard.ovp_mv ?? 0) / 1000).toFixed(2) }} V
                </span>
              </div>
              <div class="flex items-center justify-between px-3 py-1.5">
                <span class="font-sans text-zinc-700 dark:text-zinc-300">过流保护 OCP</span>
                <span class="font-semibold text-zinc-950 dark:text-zinc-100">
                  {{ ((parsedNextHwGuard.ocp_ma ?? 0) / 1000).toFixed(2) }} A
                </span>
              </div>
              <div class="flex items-center justify-between px-3 py-1.5">
                <span class="font-sans text-zinc-700 dark:text-zinc-300">过功率保护 OPP</span>
                <span class="font-semibold text-zinc-950 dark:text-zinc-100">
                  {{ parsedNextHwGuard.opp_watts }} W
                </span>
              </div>
              <div class="flex items-center justify-between px-3 py-1.5">
                <span class="font-sans text-zinc-700 dark:text-zinc-300">过温保护 OTP</span>
                <span class="font-semibold text-zinc-950 dark:text-zinc-100">
                  {{ parsedNextHwGuard.otp_c }} ℃
                </span>
              </div>
              <div class="flex items-center justify-between px-3 py-1.5">
                <span class="font-sans text-zinc-700 dark:text-zinc-300">延时输出 DELAY</span>
                <span class="font-semibold text-zinc-950 dark:text-zinc-100">
                  {{ parsedNextHwGuard.delay_s }} s
                </span>
              </div>
              <div class="flex items-center justify-between px-3 py-1.5">
                <span class="font-sans text-zinc-700 dark:text-zinc-300">状态翻转 REV</span>
                <span class="font-semibold text-zinc-950 dark:text-zinc-100">
                  {{ parsedNextHwGuard.rev_s }} s
                </span>
              </div>
            </div>
          </div>

          <p class="text-[11px] leading-relaxed text-zinc-500">
            提示：OVP / OCP / DELAY / REV 需电源处于「数字或曲线界面」生效，OPP / OTP 全界面生效；本操作不会自动开启输出。
          </p>
        </div>

        <div
          class="flex items-center justify-end gap-2 border-t border-zinc-200 bg-zinc-50/70 px-4 py-3 dark:border-zinc-800 dark:bg-[#0d0f14]"
        >
          <button
            :disabled="applyingHwGuard"
            class="h-8 rounded-md border border-zinc-300 bg-white px-3.5 text-xs font-medium text-zinc-700 hover:bg-zinc-100 disabled:opacity-40 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:bg-zinc-800"
            @click="hwConfirmOpen = false"
          >
            取消
          </button>
          <button
            :disabled="applyingHwGuard"
            class="inline-flex h-8 items-center gap-1.5 rounded-md bg-zinc-900 px-4 text-xs font-semibold text-white transition enabled:hover:bg-zinc-700 disabled:opacity-40 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
            @click="confirmApplyHwGuard"
          >
            <Check class="h-3.5 w-3.5" />
            <span>
              {{
                applyingHwGuard
                  ? "正在同步..."
                  : conn.status.connected
                    ? "确认并同步到电源"
                    : "确认保存"
              }}
            </span>
          </button>
        </div>
      </div>
    </div>
    </Transition>
  </Teleport>
</template>
