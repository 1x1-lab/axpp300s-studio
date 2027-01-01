import uPlot from "uplot";

const BUCKET_STEPS_SEC = [0.1, 0.2, 0.25, 0.5, 1, 2, 2.5, 5, 10, 15, 30];

function resolveWorldBucketSec(spanSec: number, plotCssWidth: number): number {
  const ideal = spanSec / Math.max(240, plotCssWidth);
  let chosen = BUCKET_STEPS_SEC[0];
  for (let i = 0; i < BUCKET_STEPS_SEC.length; i++) {
    if (BUCKET_STEPS_SEC[i] <= ideal) chosen = BUCKET_STEPS_SEC[i];
    else break;
  }
  return chosen;
}

/**
 * 亚像素抗锯齿波形路径构建器：
 * 1. 全程采用浮点物理坐标（不做 Math.round 像素吸附），彻底消除斜坡/梯度在慢速滚屏时的阶梯锯齿与 1px 跳帧卡顿；
 * 2. 左右各向外延伸 1 个锚点交由 uPlot boundsClip 裁剪，避免曲线在右/左边界周期性弹出或截断；
 * 3. 在 10 分钟 / 全部等高密度视角下，采用「世界时间锚定」的 Min-Max 保峰抽稀（保留原始时间戳顺序），
 *    既不漏掉任何 100ms 短路脉冲尖峰，又避免屏幕像素分桶随滚屏抖动，同时把 3 轨绘制开销锁死在 60fps 内。
 */
export function createSmoothLinearPath(): uPlot.Series.PathBuilder {
  return (u, seriesIdx, idx0, idx1) => {
    return uPlot.orient(
      u,
      seriesIdx,
      (series, dataX, dataY, scaleX, scaleY, valToPosX, valToPosY, xOff, yOff, xDim, yDim) => {
        const len = dataX.length;
        if (len === 0 || idx0 == null || idx1 == null || idx0 > idx1) {
          return null;
        }

        // 左右各多包含 1 个采样点，确保曲线无缝贴合视口边界
        let drawStart = Math.max(0, idx0 - 1);
        let drawEnd = Math.min(len - 1, idx1 + 1);

        // 跳过首尾空值
        while (drawStart <= drawEnd && dataY[drawStart] == null) drawStart++;
        while (drawEnd >= drawStart && dataY[drawEnd] == null) drawEnd--;
        if (drawStart > drawEnd) return null;

        const dpr = uPlot.pxRatio || window.devicePixelRatio || 1;
        const plotCssWidth = Math.max(200, xDim / dpr);
        const visibleCount = drawEnd - drawStart + 1;

        const stroke = new Path2D();
        const hasFill = series.fill != null;
        const fill = hasFill ? new Path2D() : null;
        const fillToVal = hasFill
          ? typeof series.fillTo === "function"
            ? (series.fillTo as (u: uPlot, si: number, min: number, max: number) => number)(
                u,
                seriesIdx,
                series.min ?? 0,
                series.max ?? 0
              )
            : (series.fillTo ?? 0)
          : 0;
        const fillToY = hasFill ? valToPosY(fillToVal, scaleY, yDim, yOff) : 0;

        let penDown = false;
        let segStartX = 0;
        let segLastX = 0;

        const closeFillSegment = () => {
          if (fill && penDown) {
            fill.lineTo(segLastX, fillToY);
            fill.lineTo(segStartX, fillToY);
            fill.closePath();
          }
          penDown = false;
        };

        const emitPoint = (idx: number) => {
          const yVal = dataY[idx];
          if (yVal == null) return;
          const x = valToPosX(dataX[idx], scaleX, xDim, xOff);
          const y = valToPosY(yVal, scaleY, yDim, yOff);
          if (!Number.isFinite(x) || !Number.isFinite(y)) return;

          if (!penDown) {
            stroke.moveTo(x, y);
            fill?.moveTo(x, y);
            segStartX = x;
            segLastX = x;
            penDown = true;
          } else {
            stroke.lineTo(x, y);
            fill?.lineTo(x, y);
            segLastX = x;
          }
        };

        const maxRawPoints = Math.max(1200, Math.round(plotCssWidth * 2));

        if (visibleCount <= maxRawPoints) {
          for (let i = drawStart; i <= drawEnd; i++) {
            const yVal = dataY[i];
            if (yVal === null) {
              closeFillSegment();
            } else if (yVal != null) {
              emitPoint(i);
            }
          }
          closeFillSegment();
        } else {
          const spanSec = Math.max(1e-3, (scaleX.max ?? 1) - (scaleX.min ?? 0));
          const bucketSec = resolveWorldBucketSec(spanSec, plotCssWidth);

          // 将首尾边界对齐到完整世界时间桶，防止左右边缘因半桶截断产生轻微跳动
          const firstBucket = Math.floor(dataX[drawStart] / bucketSec);
          while (drawStart > 0 && Math.floor(dataX[drawStart - 1] / bucketSec) === firstBucket) {
            drawStart--;
          }
          const lastBucket = Math.floor(dataX[drawEnd] / bucketSec);
          while (
            drawEnd + 1 < len &&
            Math.floor(dataX[drawEnd + 1] / bucketSec) === lastBucket
          ) {
            drawEnd++;
          }

          let curBucket = Number.NaN;
          let hasBucket = false;
          let minIdx = -1;
          let maxIdx = -1;
          let minVal = Infinity;
          let maxVal = -Infinity;

          const flushBucket = () => {
            if (!hasBucket) return;
            if (minIdx === maxIdx) {
              emitPoint(minIdx);
            } else if (minIdx < maxIdx) {
              emitPoint(minIdx);
              emitPoint(maxIdx);
            } else {
              emitPoint(maxIdx);
              emitPoint(minIdx);
            }
            hasBucket = false;
            minIdx = -1;
            maxIdx = -1;
            minVal = Infinity;
            maxVal = -Infinity;
          };

          for (let i = drawStart; i <= drawEnd; i++) {
            const yVal = dataY[i];
            if (yVal === null) {
              flushBucket();
              closeFillSegment();
              continue;
            }
            if (yVal == null) continue;

            const b = Math.floor(dataX[i] / bucketSec);
            if (!hasBucket || b !== curBucket) {
              flushBucket();
              curBucket = b;
              hasBucket = true;
              minIdx = i;
              maxIdx = i;
              minVal = yVal;
              maxVal = yVal;
            } else {
              if (yVal < minVal) {
                minVal = yVal;
                minIdx = i;
              }
              if (yVal > maxVal) {
                maxVal = yVal;
                maxIdx = i;
              }
            }
          }

          flushBucket();
          closeFillSegment();
        }

        return {
          stroke,
          fill,
          clip: null,
          band: null,
          gaps: null,
          flags: 0,
        };
      }
    );
  };
}
