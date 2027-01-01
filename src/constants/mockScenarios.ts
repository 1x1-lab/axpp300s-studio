import type { MockLoadProfile } from "../types/power";

export interface MockScenarioPreset {
  id: string;
  ohmLabel: string;
  title: string;
  subtitle: string;
  drawerLabel: string;
  accentClass: string;
  hoverBorderClass: string;
  drawerHoverClass: string;
  profile: MockLoadProfile;
}

export const MOCK_LOAD_SCENARIOS: MockScenarioPreset[] = [
  {
    id: "dead-short",
    ohmLabel: "0.45 Ω",
    title: "死短路",
    subtitle: "MLCC 击穿 / 连锡",
    drawerLabel: "0.45Ω 死短路",
    accentClass: "text-red-600 dark:text-red-400",
    hoverBorderClass: "enabled:hover:border-red-500 dark:enabled:hover:border-red-400",
    drawerHoverClass: "hover:border-red-500 hover:text-red-600 dark:hover:border-red-400 dark:hover:bg-[#171b24] dark:hover:text-red-400",
    profile: { kind: "dead_short", resistance_ohm: 0.45 },
  },
  {
    id: "leakage",
    ohmLabel: "4.50 Ω",
    title: "芯片漏电",
    subtitle: "LDO / 引脚低阻",
    drawerLabel: "4.5Ω 芯片漏电",
    accentClass: "text-amber-600 dark:text-amber-400",
    hoverBorderClass: "enabled:hover:border-amber-500 dark:enabled:hover:border-amber-400",
    drawerHoverClass: "hover:border-amber-500 hover:text-amber-600 dark:hover:border-amber-400 dark:hover:bg-[#171b24] dark:hover:text-amber-400",
    profile: { kind: "dead_short", resistance_ohm: 4.5 },
  },
  {
    id: "intermittent",
    ohmLabel: "0.6↔35Ω",
    title: "间歇短路",
    subtitle: "周期跳变波动",
    drawerLabel: "间歇性短路",
    accentClass: "text-sky-600 dark:text-sky-400",
    hoverBorderClass: "enabled:hover:border-sky-500 dark:enabled:hover:border-sky-400",
    drawerHoverClass: "hover:border-zinc-900 dark:hover:border-zinc-400",
    profile: { kind: "intermittent_short", short_ohm: 0.6, normal_ohm: 35 },
  },
  {
    id: "normal-board",
    ohmLabel: "33.0 Ω",
    title: "正常板卡",
    subtitle: "稳压 CV 供电",
    drawerLabel: "33Ω 正常板卡",
    accentClass: "text-emerald-600 dark:text-emerald-400",
    hoverBorderClass: "enabled:hover:border-emerald-500 dark:enabled:hover:border-emerald-400",
    drawerHoverClass: "hover:border-emerald-500 hover:text-emerald-600 dark:hover:border-emerald-400 dark:hover:bg-[#171b24] dark:hover:text-emerald-400",
    profile: { kind: "normal_board", resistance_ohm: 33 },
  },
];
