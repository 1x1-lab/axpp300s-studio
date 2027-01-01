export function fmtTimeMs(ms: number): string {
  const d = new Date(ms);
  return `${d.toLocaleTimeString("zh-CN", { hour12: false })}.${String(d.getMilliseconds()).padStart(3, "0")}`;
}

export function fmtDateTimeMs(ms: number): string {
  const d = new Date(ms);
  const mo = String(d.getMonth() + 1).padStart(2, "0");
  const day = String(d.getDate()).padStart(2, "0");
  return `${mo}-${day} ${fmtTimeMs(ms)}`;
}

export function fmtFullDateTimeMs(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${fmtDateTimeMs(ms)}`;
}

export function fmtTimeSec(ms: number): string {
  return new Date(ms).toLocaleTimeString("zh-CN", { hour12: false });
}

export function fmtOhm(val: number | null, emptyText = "OPEN"): string {
  if (val === null) return emptyText;
  return val >= 100 ? `${val.toFixed(1)}Ω` : `${val.toFixed(2)}Ω`;
}

export function fmtDurationMmSs(totalSec: number): string {
  const sec = Math.max(0, Math.floor(totalSec));
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}
