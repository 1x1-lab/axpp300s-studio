import type { MockLoadProfile } from "../types/power";

export type MockScenarioTone = "danger" | "warn" | "info" | "ok";
export type MockDrawerHoverTone = "danger" | "warn" | "neutral" | "ok";

export interface MockScenarioPreset {
  id: string;
  ohmLabel: string;
  title: string;
  subtitle: string;
  drawerLabel: string;
  tone: MockScenarioTone;
  drawerHoverTone: MockDrawerHoverTone;
  profile: MockLoadProfile;
}

export const MOCK_LOAD_SCENARIOS: MockScenarioPreset[] = [
  {
    id: "dead-short",
    ohmLabel: "0.45 Ω",
    title: "死短路",
    subtitle: "MLCC 击穿 / 连锡",
    drawerLabel: "0.45Ω 死短路",
    tone: "danger",
    drawerHoverTone: "danger",
    profile: { kind: "dead_short", resistance_ohm: 0.45 },
  },
  {
    id: "leakage",
    ohmLabel: "4.50 Ω",
    title: "芯片漏电",
    subtitle: "LDO / 引脚低阻",
    drawerLabel: "4.5Ω 芯片漏电",
    tone: "warn",
    drawerHoverTone: "warn",
    profile: { kind: "dead_short", resistance_ohm: 4.5 },
  },
  {
    id: "intermittent",
    ohmLabel: "0.6↔35Ω",
    title: "间歇短路",
    subtitle: "周期跳变波动",
    drawerLabel: "间歇性短路",
    tone: "info",
    drawerHoverTone: "neutral",
    profile: { kind: "intermittent_short", short_ohm: 0.6, normal_ohm: 35 },
  },
  {
    id: "normal-board",
    ohmLabel: "33.0 Ω",
    title: "正常板卡",
    subtitle: "稳压 CV 供电",
    drawerLabel: "33Ω 正常板卡",
    tone: "ok",
    drawerHoverTone: "ok",
    profile: { kind: "normal_board", resistance_ohm: 33 },
  },
];
