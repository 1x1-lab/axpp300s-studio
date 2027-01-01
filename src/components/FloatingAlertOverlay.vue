<script setup lang="ts">
import {
  AlertTriangle,
  CheckCircle2,
  Flame,
  Info,
  ShieldAlert,
  X,
} from "lucide-vue-next";
import { useControlStore } from "../stores/control";
import { useTelemetryStore } from "../stores/telemetry";
import type { AlertKind } from "../types/power";

const tel = useTelemetryStore();
const ctrl = useControlStore();

function cardStyle(kind: AlertKind) {
  switch (kind) {
    case "short_cleared":
      return "border-emerald-300 bg-white/95 text-zinc-900 dark:border-emerald-500/50 dark:bg-[#111318]/95 dark:text-zinc-100";
    case "safety_timeout":
    case "over_temp":
    case "disconnected":
      return "border-red-400 bg-white/95 text-zinc-900 dark:border-red-500/60 dark:bg-[#111318]/95 dark:text-zinc-100";
    case "entered_cc":
    case "vin_drop":
    case "ack_timeout":
      return "border-amber-400 bg-white/95 text-zinc-900 dark:border-amber-500/50 dark:bg-[#111318]/95 dark:text-zinc-100";
    default:
      return "border-zinc-300 bg-white/95 text-zinc-900 dark:border-zinc-700 dark:bg-[#111318]/95 dark:text-zinc-100";
  }
}

function fmtTime(ms: number) {
  return new Date(ms).toLocaleTimeString("zh-CN", { hour12: false });
}
</script>

<template>
  <Teleport to="body">
    <div
      class="pointer-events-none fixed top-[96px] right-4 z-50 flex w-[352px] flex-col gap-2"
    >
      <!-- 操作反馈 Toast -->
      <Transition name="alert-slide">
        <div
          v-if="ctrl.toastMessage"
          class="pointer-events-auto flex items-start justify-between gap-2 rounded-lg border px-3.5 py-2.5 text-xs shadow-lg backdrop-blur-md"
          :class="
            ctrl.toastType === 'error'
              ? 'border-red-400 bg-white/95 text-zinc-900 dark:border-red-500/60 dark:bg-[#111318]/95 dark:text-zinc-100'
              : ctrl.toastType === 'warn'
                ? 'border-amber-400 bg-white/95 text-zinc-900 dark:border-amber-500/50 dark:bg-[#111318]/95 dark:text-zinc-100'
                : 'border-zinc-300 bg-white/95 text-zinc-900 dark:border-zinc-700 dark:bg-[#111318]/95 dark:text-zinc-100'
          "
        >
          <div class="flex items-start gap-2">
            <ShieldAlert
              v-if="ctrl.toastType === 'error'"
              class="mt-0.5 h-4 w-4 shrink-0 text-red-500"
            />
            <AlertTriangle
              v-else-if="ctrl.toastType === 'warn'"
              class="mt-0.5 h-4 w-4 shrink-0 text-amber-500"
            />
            <Info v-else class="mt-0.5 h-4 w-4 shrink-0 text-zinc-500 dark:text-zinc-400" />
            <span class="leading-relaxed font-medium">{{ ctrl.toastMessage }}</span>
          </div>
          <button
            class="shrink-0 rounded p-0.5 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-900 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
            @click="ctrl.toastMessage = null"
          >
            <X class="h-3.5 w-3.5" />
          </button>
        </div>
      </Transition>

      <!-- 设备故障 / 状态跃迁悬浮弹窗栈 -->
      <TransitionGroup name="alert-slide" tag="div" class="flex flex-col gap-2">
        <div
          v-for="item in tel.floatingAlerts"
          :key="item.id"
          class="pointer-events-auto rounded-lg border px-3.5 py-2.5 text-xs shadow-lg backdrop-blur-md"
          :class="cardStyle(item.event.kind)"
        >
          <div class="flex items-start justify-between gap-2">
            <div class="flex items-center gap-1.5 font-semibold">
              <CheckCircle2
                v-if="item.event.kind === 'short_cleared'"
                class="h-4 w-4 shrink-0 text-emerald-500"
              />
              <Flame
                v-else-if="item.event.kind === 'entered_cc'"
                class="h-4 w-4 shrink-0 text-amber-500"
              />
              <ShieldAlert
                v-else-if="
                  item.event.kind === 'safety_timeout' ||
                  item.event.kind === 'over_temp' ||
                  item.event.kind === 'disconnected'
                "
                class="h-4 w-4 shrink-0 text-red-500"
              />
              <AlertTriangle v-else class="h-4 w-4 shrink-0 text-amber-500" />
              <span>{{ item.event.title }}</span>
            </div>

            <div class="flex items-center gap-1.5">
              <span class="font-mono-num text-[10px] text-zinc-400">
                {{ fmtTime(item.event.timestamp_ms) }}
              </span>
              <button
                title="关闭此弹窗"
                class="rounded p-0.5 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-900 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
                @click="tel.dismissFloatingAlert(item.id)"
              >
                <X class="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          <p class="mt-1 pl-5.5 text-[11px] leading-relaxed text-zinc-600 dark:text-zinc-400">
            {{ item.event.message }}
          </p>
        </div>
      </TransitionGroup>
    </div>
  </Teleport>
</template>

<style scoped>
.alert-slide-enter-active {
  transition:
    opacity 0.22s cubic-bezier(0.22, 1, 0.36, 1),
    transform 0.24s cubic-bezier(0.22, 1, 0.36, 1);
}
.alert-slide-leave-active {
  transition:
    opacity 0.16s ease-in,
    transform 0.18s ease-in;
}
.alert-slide-move {
  transition: transform 0.24s cubic-bezier(0.22, 1, 0.36, 1);
}
.alert-slide-enter-from {
  opacity: 0;
  transform: translateX(24px) scale(0.97);
}
.alert-slide-leave-to {
  opacity: 0;
  transform: translateX(20px) scale(0.97);
}
</style>
