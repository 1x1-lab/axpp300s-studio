import uPlot from "uplot";
import type { CursorBracket } from "./chartTypes";

/**
 * 将悬停点严格锁定在 uPlot 纵向十字线 `.u-cursor-x` 的中心 X 坐标上，
 * 并二分查找跨越该十字线的相邻采样线段 [lo, hi]，彻底消除实时滚动时因吸附离散采样点造成的左右漂移抖动。
 */
export function resolveCursorBracket(u: uPlot): CursorBracket | null {
  const left = u.cursor.left;
  if (left == null || left < 0) return null;

  const { left: bLeft, width: bWid, height: bHgt } = u.bbox;
  if (bWid <= 0 || bHgt <= 0) return null;

  const xArr = u.data[0];
  if (!xArr || xArr.length === 0) return null;

  const dpr = uPlot.pxRatio || window.devicePixelRatio || 1;
  const cursorCanX = bLeft + (Math.round(left) + 0.5) * dpr;
  if (cursorCanX < bLeft - 1 || cursorCanX > bLeft + bWid + 1) return null;

  const lastIdx = xArr.length - 1;
  const firstPx = u.valToPos(xArr[0], "x", true);
  const lastPx = u.valToPos(xArr[lastIdx], "x", true);
  if (!Number.isFinite(firstPx) || !Number.isFinite(lastPx)) return null;

  const edgeTol = 1.5 * dpr;
  if (cursorCanX < firstPx - edgeTol || cursorCanX > lastPx + edgeTol) {
    return null;
  }

  const cursorXVal = u.posToVal(cursorCanX, "x", true);
  if (!Number.isFinite(cursorXVal)) return null;

  if (lastIdx === 0) {
    return { cursorCanX, cursorXVal, lo: 0, hi: 0, dpr };
  }

  const clampedX = Math.max(xArr[0], Math.min(xArr[lastIdx], cursorXVal));
  let lo = 0;
  let hi = lastIdx;
  while (hi - lo > 1) {
    const mid = (lo + hi) >>> 1;
    if (xArr[mid] <= clampedX) lo = mid;
    else hi = mid;
  }

  return { cursorCanX, cursorXVal, lo, hi, dpr };
}

/**
 * 与 uPlot 主画布共享物理像素坐标系绘制悬停圆点：
 * - X 坐标死锁在十字光标竖线中心（0px 左右漂移）；
 * - Y 坐标沿实际绘制折线段精确线性插值（与曲线像素零错位）；
 * - 叠图模式下两线纵坐标重合（距离 < 4px）时绘制同心双色靶点。
 */
export function drawCursorDots(
  u: uPlot,
  overlay: HTMLCanvasElement | null,
  darkMode: boolean
) {
  if (!overlay) return;
  const mainCan = u.ctx.canvas;
  if (overlay.width !== mainCan.width || overlay.height !== mainCan.height) {
    overlay.width = mainCan.width;
    overlay.height = mainCan.height;
  }
  const ctx = overlay.getContext("2d");
  if (!ctx) return;
  ctx.clearRect(0, 0, overlay.width, overlay.height);

  const bracket = resolveCursorBracket(u);
  if (!bracket) return;

  const { cursorCanX, cursorXVal, lo, hi, dpr } = bracket;
  const xArr = u.data[0];
  const { left: bLeft, top: bTop, width: bWid, height: bHgt } = u.bbox;

  const haloColor = darkMode ? "#111318" : "#ffffff";
  const innerR = 2.5 * dpr;
  const outerR = 3.75 * dpr;

  const ptsToDraw: Array<{ canX: number; canY: number; color: string }> = [];

  for (let si = 1; si < u.series.length; si++) {
    const s = u.series[si];
    if (!s.show || !s.scale) continue;

    const yArr = u.data[si];
    if (!yArr) continue;

    const y0 = yArr[lo];
    const y1 = yArr[hi];
    if (y0 == null || y1 == null || !Number.isFinite(y0) || !Number.isFinite(y1)) {
      continue;
    }

    const snapPx = Number(s.pxAlign ?? 1) === 1;
    const lineW = Math.round((s.width ?? 1) * dpr * 1000) / 1000;
    const off = (lineW % 2) / 2;
    const alignOff = snapPx && off > 0 ? off : 0;
    const mapPos = (v: number) => (snapPx ? Math.round(v) + alignOff : v);

    const px0 = mapPos(u.valToPos(xArr[lo], "x", true));
    const py0 = mapPos(u.valToPos(y0, s.scale, true));
    let canY = py0;

    if (hi !== lo) {
      const px1 = mapPos(u.valToPos(xArr[hi], "x", true));
      const py1 = mapPos(u.valToPos(y1, s.scale, true));
      const spanPx = px1 - px0;
      let frac: number;
      if (Math.abs(spanPx) > 1e-4) {
        frac = Math.max(0, Math.min(1, (cursorCanX - px0) / spanPx));
      } else {
        const spanX = xArr[hi] - xArr[lo];
        frac = spanX > 1e-9 ? Math.max(0, Math.min(1, (cursorXVal - xArr[lo]) / spanX)) : 0;
      }
      canY = py0 + (py1 - py0) * frac;
    }

    if (canY < bTop - 1 || canY > bTop + bHgt + 1) {
      continue;
    }

    const strokeStyle = typeof s.stroke === "function" ? s.stroke(u, si) : s.stroke;
    const color = typeof strokeStyle === "string" ? strokeStyle : "#18181b";
    ptsToDraw.push({ canX: cursorCanX, canY, color });
  }

  if (ptsToDraw.length === 0) return;

  ctx.save();
  const pad = Math.ceil(outerR + 3 * dpr);
  ctx.beginPath();
  ctx.rect(bLeft - pad, bTop - pad, bWid + pad * 2, bHgt + pad * 2);
  ctx.clip();

  if (ptsToDraw.length === 2 && Math.abs(ptsToDraw[0].canY - ptsToDraw[1].canY) < 4 * dpr) {
    const cx = cursorCanX;
    const cy = (ptsToDraw[0].canY + ptsToDraw[1].canY) / 2;
    ctx.beginPath();
    ctx.arc(cx, cy, outerR + 1.5 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = haloColor;
    ctx.fill();

    ctx.beginPath();
    ctx.arc(cx, cy, outerR + 0.4 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = ptsToDraw[0].color;
    ctx.fill();

    ctx.beginPath();
    ctx.arc(cx, cy, innerR + 0.4 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = haloColor;
    ctx.fill();

    ctx.beginPath();
    ctx.arc(cx, cy, innerR - 0.5 * dpr, 0, Math.PI * 2);
    ctx.fillStyle = ptsToDraw[1].color;
    ctx.fill();
  } else {
    for (const pt of ptsToDraw) {
      ctx.beginPath();
      ctx.arc(pt.canX, pt.canY, outerR, 0, Math.PI * 2);
      ctx.fillStyle = haloColor;
      ctx.fill();

      ctx.beginPath();
      ctx.arc(pt.canX, pt.canY, innerR, 0, Math.PI * 2);
      ctx.fillStyle = pt.color;
      ctx.fill();
    }
  }

  ctx.restore();
}

export function mountCursorOverlay(u: uPlot): HTMLCanvasElement | null {
  const wrapEl = u.root.querySelector<HTMLDivElement>(".u-wrap");
  if (!wrapEl) return null;
  const can = document.createElement("canvas");
  can.width = u.ctx.canvas.width;
  can.height = u.ctx.canvas.height;
  can.style.position = "absolute";
  can.style.top = "0";
  can.style.left = "0";
  can.style.width = "100%";
  can.style.height = "100%";
  can.style.pointerEvents = "none";
  can.style.zIndex = "2";
  wrapEl.appendChild(can);
  return can;
}
