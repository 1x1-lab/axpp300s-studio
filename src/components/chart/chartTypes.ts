import type { ChartAuxChannel, ChartWindowSec } from "../../types/power";

export const SYNC_KEY = "axpp300s-multi-track";
export const Y_AXIS_SIZE = 58;

export const WINDOW_OPTIONS: Array<{ label: string; value: ChartWindowSec; mono: boolean }> = [
  { label: "30s", value: 30, mono: true },
  { label: "2m", value: 120, mono: true },
  { label: "10m", value: 600, mono: true },
  { label: "全部", value: 0, mono: false },
];

export interface SelectionStats {
  startSec: number;
  endSec: number;
  durationSec: number;
  count: number;
  vAvg: number;
  vMin: number;
  vMax: number;
  iAvg: number;
  iMin: number;
  iMax: number;
  pAvg: number;
  pMax: number;
  rAvg: number | null;
  rMin: number | null;
  mah: number;
  mwh: number;
}

export type ChartChannelKey = "v" | "i" | ChartAuxChannel;

export interface ChartThemeColors {
  bg: string;
  divider: string;
  axisFont: string;
  axisStroke: string;
  gridStroke: string;
  colV: string;
  colI: string;
  fillI: string;
  colR: string;
  colP: string;
  colT: string;
}

export interface CursorBracket {
  cursorCanX: number;
  cursorXVal: number;
  lo: number;
  hi: number;
  dpr: number;
}

export interface OverlayChannelItem {
  key: "v" | "i";
  label: string;
  axisHint: string;
  active: boolean;
  value: string;
  toggle: () => void;
}

export interface AuxChannelItem {
  key: ChartAuxChannel;
  label: string;
  unit: string;
  value: string;
}
