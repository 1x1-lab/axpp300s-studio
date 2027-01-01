import {
  autoUpdate,
  computePosition,
  flip,
  offset,
  shift,
  size,
  type Middleware,
  type Placement,
} from "@floating-ui/dom";
import { nextTick, onBeforeUnmount, ref, watch, type CSSProperties, type Ref } from "vue";

export interface FloatingPopupOptions {
  placement?: Placement;
  offsetPx?: number;
  padding?: number;
  /** 是否让浮层最小宽度至少等于触发元素宽度 */
  matchReferenceWidth?: boolean;
  minWidth?: number;
  maxWidth?: number;
}

/**
 * 基于 @floating-ui/dom 的通用浮层定位 Composable：
 * 自动处理视口边界防溢出、上下翻转、滚动与尺寸变化追踪。
 */
export function useFloatingPopup(
  referenceEl: () => HTMLElement | null | undefined,
  floatingEl: Ref<HTMLElement | null>,
  isOpen: () => boolean,
  options: FloatingPopupOptions = {}
) {
  const floatingStyles = ref<CSSProperties>({
    position: "fixed",
    top: "0px",
    left: "0px",
  });

  let cleanup: (() => void) | null = null;

  function stopAutoUpdate() {
    cleanup?.();
    cleanup = null;
  }

  async function updatePosition() {
    const refEl = referenceEl();
    const floatEl = floatingEl.value;
    if (!refEl || !floatEl) return;

    const pad = options.padding ?? 8;
    const middleware: Middleware[] = [
      offset(options.offsetPx ?? 4),
      flip({ padding: pad }),
      shift({ padding: pad }),
    ];

    if (options.matchReferenceWidth || options.minWidth || options.maxWidth) {
      middleware.push(
        size({
          padding: pad,
          apply({ rects, availableWidth, elements }) {
            const minW = Math.max(
              options.matchReferenceWidth ? rects.reference.width : 0,
              options.minWidth ?? 0
            );
            if (minW > 0) {
              elements.floating.style.minWidth = `${Math.round(minW)}px`;
            }
            if (options.maxWidth) {
              elements.floating.style.maxWidth = `${Math.round(Math.min(options.maxWidth, availableWidth))}px`;
            }
          },
        })
      );
    }

    const { x, y } = await computePosition(refEl, floatEl, {
      strategy: "fixed",
      placement: options.placement ?? "bottom-start",
      middleware,
    });

    floatingStyles.value = {
      position: "fixed",
      left: `${Math.round(x)}px`,
      top: `${Math.round(y)}px`,
    };
  }

  watch(
    isOpen,
    async (open) => {
      stopAutoUpdate();
      if (!open) return;
      await nextTick();
      const refEl = referenceEl();
      const floatEl = floatingEl.value;
      if (!refEl || !floatEl) return;
      cleanup = autoUpdate(refEl, floatEl, () => {
        void updatePosition();
      });
    },
    { flush: "post" }
  );

  onBeforeUnmount(stopAutoUpdate);

  return { floatingStyles, updatePosition };
}
