import { useResizeObserver } from "@vueuse/core";
import { computed, nextTick, onMounted, ref, watch, type CSSProperties, type Ref } from "vue";

export interface SlidingIndicatorOptions {
  axis: "x" | "y";
  activeKey: Ref<string>;
  /** 额外触发重新测量的响应式依赖（例如角标显隐变化） */
  deps?: Array<() => unknown>;
}

/**
 * 通用滑动高亮胶囊指示器（横向 / 纵向），基于 VueUse useResizeObserver 自动追踪容器尺寸变化。
 */
export function useSlidingIndicator(options: SlidingIndicatorOptions) {
  const containerRef = ref<HTMLElement | null>(null);
  const itemRefs = ref<Record<string, HTMLElement | null>>({});
  const rect = ref({ offset: 0, size: 0, visible: false });
  const animated = ref(false);

  function setItemRef(key: string, el: unknown) {
    itemRefs.value[key] = el instanceof HTMLElement ? el : null;
  }

  function update(animate = true) {
    const el = itemRefs.value[options.activeKey.value];
    if (!el) return;
    animated.value = animate && rect.value.visible;
    rect.value = {
      offset: options.axis === "x" ? el.offsetLeft : el.offsetTop,
      size: options.axis === "x" ? el.offsetWidth : el.offsetHeight,
      visible: true,
    };
  }

  watch(options.activeKey, async () => {
    await nextTick();
    update(true);
  });

  if (options.deps && options.deps.length > 0) {
    watch(options.deps, async () => {
      await nextTick();
      update(true);
    });
  }

  useResizeObserver(containerRef, () => update(false));

  onMounted(async () => {
    await nextTick();
    update(false);
  });

  const indicatorStyle = computed<CSSProperties>(() =>
    options.axis === "x"
      ? {
          width: `${rect.value.size}px`,
          transform: `translateX(${rect.value.offset}px)`,
        }
      : {
          height: `${rect.value.size}px`,
          transform: `translateY(${rect.value.offset}px)`,
        }
  );

  const visible = computed(() => rect.value.visible);

  return {
    containerRef,
    setItemRef,
    visible,
    animated,
    indicatorStyle,
    update,
  };
}
