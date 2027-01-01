import { isTauriEnv, tauriApi } from "../../services/tauriApi";
import { getThemeColors } from "./chartMath";

export async function exportTelemetryCsv(
  csv: string,
  notify: (msg: string, type?: "ok" | "error" | "warn") => void
) {
  try {
    if (isTauriEnv()) {
      const savedPath = await tauriApi.exportCsvLog(csv, "axpp300s_trace");
      notify(`CSV 已导出至: ${savedPath}`, "ok");
    } else {
      const blob = new Blob(["\uFEFF" + csv], { type: "text/csv;charset=utf-8;" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = `axpp300s_trace_${Date.now()}.csv`;
      a.click();
      URL.revokeObjectURL(url);
      notify("CSV 已下载", "ok");
    }
  } catch (e) {
    notify(String(e), "error");
  }
}

export function exportStackedWaveformPng(
  canvases: HTMLCanvasElement[],
  notify: (msg: string, type?: "ok" | "error" | "warn") => void
) {
  if (canvases.length === 0) return;

  const gap = 2;
  const maxW = Math.max(...canvases.map((c) => c.width));
  const totalH = canvases.reduce((sum, c) => sum + c.height, 0) + gap * (canvases.length - 1);

  const out = document.createElement("canvas");
  out.width = maxW;
  out.height = totalH;
  const ctx = out.getContext("2d");
  if (!ctx) return;

  const theme = getThemeColors();
  ctx.fillStyle = theme.bg;
  ctx.fillRect(0, 0, out.width, out.height);

  let y = 0;
  canvases.forEach((can, idx) => {
    ctx.drawImage(can, 0, y);
    y += can.height;
    if (idx < canvases.length - 1) {
      ctx.fillStyle = theme.divider;
      ctx.fillRect(0, y, out.width, gap);
      y += gap;
    }
  });

  const a = document.createElement("a");
  a.href = out.toDataURL("image/png");
  a.download = `axpp300s_waveform_${Date.now()}.png`;
  a.click();
  notify("波形截图 PNG 已保存", "ok");
}
