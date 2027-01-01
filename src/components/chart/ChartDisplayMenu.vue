<script setup lang="ts">
import { onClickOutside } from "@vueuse/core";
import { computed, ref } from "vue";
import { useFloatingPopup } from "../../composables/useFloatingPopup";
import type { ChartAuxChannel, ChartTrackLayout, ChartYScaleMode } from "../../types/power";
import { UiSegmented, UiSwitch, type UiSegmentedOption } from "../ui";
import type { AuxChannelItem } from "./chartTypes";

const props = defineProps<{
  open: boolean;
  anchorEl: HTMLElement | null;
  trackLayout: ChartTrackLayout;
  yScaleMode: ChartYScaleMode;
  showAuxTrack: boolean;
  auxChannel: ChartAuxChannel;
  auxChannelItems: AuxChannelItem[];
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "update:trackLayout", val: ChartTrackLayout): void;
  (e: "update:yScaleMode", val: ChartYScaleMode): void;
  (e: "update:showAuxTrack", val: boolean): void;
  (e: "update:auxChannel", val: ChartAuxChannel): void;
}>();

const menuRef = ref<HTMLDivElement | null>(null);

const LAYOUT_OPTIONS: UiSegmentedOption[] = [
  { value: "split", label: "分轨" },
  { value: "overlay", label: "叠图" },
];

const Y_SCALE_OPTIONS: UiSegmentedOption[] = [
  { value: "zero", label: "0基线" },
  { value: "tight", label: "紧贴波动" },
];

const auxOptions = computed<UiSegmentedOption[]>(() =>
  props.auxChannelItems.map((ch) => ({
    value: ch.key,
    label: ch.label,
    dotClass: ch.dotClass,
  }))
);

const anchorRef = computed(() => props.anchorEl);

const { floatingStyles } = useFloatingPopup(
  () => props.anchorEl,
  menuRef,
  () => props.open,
  {
    placement: "bottom-end",
    offsetPx: 6,
    padding: 10,
  }
);

onClickOutside(
  menuRef,
  () => {
    if (props.open) emit("close");
  },
  { ignore: [anchorRef] }
);
</script>

<template>
  <Teleport to="body">
    <Transition name="popover-pop">
      <div
        v-if="props.open"
        ref="menuRef"
        :style="floatingStyles"
        class="fixed z-[70] w-[236px] space-y-2.5 rounded-lg border border-zinc-200 bg-white bg-clip-padding p-3 text-xs shadow-xl dark:border-zinc-700/90 dark:bg-[#14171f]"
      >
        <div class="flex items-center justify-between">
          <span class="text-[11px] font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
            波形显示设置
          </span>
          <span class="font-mono-num text-[10px] text-zinc-400">DISPLAY</span>
        </div>

        <!-- 1. 轨道布局 -->
        <div class="space-y-1">
          <div class="flex items-center justify-between text-[11px]">
            <span class="font-medium text-zinc-600 dark:text-zinc-400">电压 / 电流布局</span>
            <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
              {{ props.trackLayout === "split" ? "独立不重叠" : "同屏对比" }}
            </span>
          </div>
          <UiSegmented
            :model-value="props.trackLayout"
            :options="LAYOUT_OPTIONS"
            size="md"
            block
            @update:model-value="(v) => emit('update:trackLayout', v as ChartTrackLayout)"
          />
        </div>

        <!-- 2. 纵轴量程 -->
        <div class="space-y-1">
          <div class="flex items-center justify-between text-[11px]">
            <span class="font-medium text-zinc-600 dark:text-zinc-400">纵轴缩放模式</span>
            <span class="text-[10px] text-zinc-400 dark:text-zinc-500">
              {{ props.yScaleMode === "zero" ? "绝对幅值" : "放大细节" }}
            </span>
          </div>
          <UiSegmented
            :model-value="props.yScaleMode"
            :options="Y_SCALE_OPTIONS"
            size="md"
            block
            @update:model-value="(v) => emit('update:yScaleMode', v as ChartYScaleMode)"
          />
        </div>

        <!-- 3. 底部副轨道开关与快捷通道 -->
        <div class="space-y-1.5 border-t border-zinc-100 pt-2 dark:border-zinc-800/80">
          <div class="flex items-center justify-between gap-2">
            <div class="min-w-0">
              <div class="text-[11px] font-medium text-zinc-800 dark:text-zinc-200">底部副通道</div>
              <div class="text-[10px] text-zinc-400 dark:text-zinc-500">阻抗 / 功率 / 温度独立轴</div>
            </div>
            <UiSwitch
              :model-value="props.showAuxTrack"
              @update:model-value="(v) => emit('update:showAuxTrack', v)"
            />
          </div>

          <div class="collapse-wrap" :class="{ 'is-open': props.showAuxTrack }">
            <div class="collapse-inner">
              <UiSegmented
                :model-value="props.auxChannel"
                :options="auxOptions"
                size="md"
                block
                @update:model-value="(v) => emit('update:auxChannel', v as ChartAuxChannel)"
              />
            </div>
          </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped lang="less">
.popover-pop {
  .popover-transition(top right, 150ms, 100ms, 0.97);
}
</style>
