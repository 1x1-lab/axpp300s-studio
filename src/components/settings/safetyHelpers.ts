import type { HwGuardPatch, SafetyGuardConfig, ShadowSettings } from "../../types/power";

export type SettingsSection = "safety" | "mcp" | "general" | "sim" | "about";

export interface DerivedHwGuard {
  ovp_mv: number;
  ocp_ma: number;
  opp_watts: number;
  otp_c: number;
}

export interface SafetyDiffItem {
  label: string;
  before: string;
  after: string;
  risky: boolean;
}

export function deriveHwGuardFromSafety(cfg: SafetyGuardConfig): DerivedHwGuard {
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

export function parseNumberInRange(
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

export function shortRailLabel(mv: number): string {
  const v = mv / 1000;
  return Number.isInteger(v) ? `${v}V` : `${v.toFixed(1)}V`;
}

export function computeSafetyDiffs(
  cur: SafetyGuardConfig,
  next: SafetyGuardConfig
): SafetyDiffItem[] {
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
}

export function computeSafetyRiskWarnings(
  cur: SafetyGuardConfig,
  next: SafetyGuardConfig
): string[] {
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
}

export function computeHwGuardDiffs(
  sh: ShadowSettings,
  next: Omit<HwGuardPatch, "push_to_device">
): SafetyDiffItem[] {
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
}
