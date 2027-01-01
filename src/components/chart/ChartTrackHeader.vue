<script setup lang="ts">
import type { ChartAuxChannel } from "../../types/power";
import type { AuxChannelItem, ChartChannelKey, OverlayChannelItem } from "./chartTypes";

const props = defineProps<{
  channelTag: string;
  rightText?: string;
  rightMono?: boolean;
  rightActive?: boolean;
  /** 单路静态读数模式 */
  singleLabel?: string;
  singleValue?: string;
  singleChannel?: ChartChannelKey;
  singleValueClass?: string;
  /** 叠图可开关芯片模式 */
  overlayItems?: OverlayChannelItem[];
  /** 副轨单选切换模式 */
  auxItems?: AuxChannelItem[];
  activeAux?: ChartAuxChannel;
}>();

const emit = defineEmits<{
  (e: "select-aux", key: ChartAuxChannel): void;
}>();
</script>

<template>
  <div
    class="flex h-6 shrink-0 items-center justify-between gap-2 border-b border-line-hairline bg-surface-subtle px-3.5"
  >
    <!-- 模式 1：单路静态标题 + 读数 -->
    <div v-if="props.singleLabel" class="flex items-center gap-2 text-[11px]">
      <span class="font-mono-num text-[9.5px] font-semibold tracking-[0.1em] text-zinc-400 uppercase dark:text-zinc-500">
        {{ props.channelTag }}
      </span>
      <span class="channel-dot h-1.5 w-1.5 shrink-0 rounded-full" :data-channel="props.singleChannel" />
      <span class="font-medium text-zinc-800 dark:text-zinc-200">{{ props.singleLabel }}</span>
      <span
        class="font-mono-num text-[11px] font-semibold"
        :class="props.singleValueClass || 'text-zinc-950 dark:text-zinc-50'"
      >
        {{ props.singleValue }}
      </span>
    </div>

    <!-- 模式 2：叠图电压/电流开关芯片 -->
    <div v-else-if="props.overlayItems" class="flex items-center gap-1.5">
      <span class="font-mono-num text-[9.5px] font-semibold tracking-[0.1em] text-zinc-400 uppercase dark:text-zinc-500">
        {{ props.channelTag }}
      </span>
      <button
        v-for="ch in props.overlayItems"
        :key="ch.key"
        type="button"
        :title="`${ch.active ? '点击隐藏' : '点击显示'}${ch.label}曲线（${ch.axisHint}）`"
        data-mode="overlay"
        :data-active="ch.active || undefined"
        class="track-chip inline-flex h-4.5 items-center gap-1.5 rounded px-1.5 text-[10.5px]"
        @click="ch.toggle()"
      >
        <span
          class="channel-dot h-1.5 w-1.5 shrink-0 rounded-full"
          :data-channel="ch.active ? ch.key : undefined"
        />
        <span class="font-medium">{{ ch.label }}</span>
        <span
          class="font-mono-num text-[10px] font-semibold"
          :class="ch.active ? 'text-zinc-900 dark:text-zinc-100' : 'text-zinc-400 dark:text-zinc-600'"
        >
          {{ ch.value }}
        </span>
      </button>
    </div>

    <!-- 模式 3：副轨阻抗/功率/温度切换 -->
    <div v-else-if="props.auxItems" class="flex items-center gap-1.5">
      <span class="font-mono-num text-[9.5px] font-semibold tracking-[0.1em] text-zinc-400 uppercase dark:text-zinc-500">
        {{ props.channelTag }}
      </span>
      <button
        v-for="ch in props.auxItems"
        :key="ch.key"
        type="button"
        :title="`切换副轨道至${ch.label}（${ch.unit}）独立纵轴`"
        data-mode="aux"
        :data-active="props.activeAux === ch.key || undefined"
        class="track-chip inline-flex h-4.5 items-center gap-1.5 rounded px-1.5 text-[10.5px]"
        @click="emit('select-aux', ch.key)"
      >
        <span
          class="channel-dot h-1.5 w-1.5 shrink-0 rounded-full"
          :data-channel="props.activeAux === ch.key ? ch.key : undefined"
        />
        <span class="font-medium">{{ ch.label }}</span>
        <span
          class="font-mono-num text-[10px] font-semibold"
          :class="
            props.activeAux === ch.key
              ? 'text-zinc-900 dark:text-zinc-100'
              : 'text-zinc-400 dark:text-zinc-500'
          "
        >
          {{ ch.value }}
        </span>
      </button>
    </div>

    <!-- 右侧单位 / 悬停时间 / 操作提示 -->
    <div
      v-if="props.rightText"
      class="flex min-w-0 shrink items-center gap-2 text-[10px]"
      :class="[
        props.rightMono !== false ? 'font-mono-num' : 'font-sans',
        props.rightActive ? 'text-zinc-600 dark:text-zinc-300' : 'text-zinc-400 dark:text-zinc-500',
      ]"
    >
      <span class="truncate">{{ props.rightText }}</span>
    </div>
  </div>
</template>
