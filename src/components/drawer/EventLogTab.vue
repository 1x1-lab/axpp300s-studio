<script setup lang="ts">
import { Settings, Trash2 } from "lucide-vue-next";
import { useTelemetryStore } from "../../stores/telemetry";
import { fmtTimeSec } from "../../utils/format";
import { UiButton } from "../ui";

const emit = defineEmits<{
  (e: "open-general-settings"): void;
}>();

const tel = useTelemetryStore();
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="mb-2 flex shrink-0 items-center justify-between gap-2 text-xs">
      <div class="flex items-center gap-2 text-[11px] text-zinc-500">
        <span class="font-medium text-zinc-700 dark:text-zinc-300">
          设备故障与状态跃迁记录 ({{ tel.alerts.length }})
        </span>
      </div>

      <div class="flex items-center gap-2">
        <UiButton variant="secondary" size="xs" @click="emit('open-general-settings')">
          <Settings class="h-3 w-3" />
          <span>声光设置</span>
        </UiButton>
        <button
          v-if="tel.alerts.length > 0"
          type="button"
          class="inline-flex items-center gap-1 text-[11px] text-zinc-500 hover:text-red-500"
          @click="tel.clearAlerts()"
        >
          <Trash2 class="h-3 w-3" />
          <span>清空日志</span>
        </button>
      </div>
    </div>

    <div
      class="min-h-0 flex-1 space-y-1.5 overflow-y-auto rounded border border-zinc-200 bg-white p-2 text-xs dark:border-zinc-800 dark:bg-[#111318]"
    >
      <div
        v-if="tel.alerts.length === 0"
        class="py-12 text-center font-mono-num text-[11px] text-zinc-400 dark:text-zinc-600"
      >
        NO EVENTS
      </div>
      <div
        v-for="(ev, idx) in tel.alerts"
        :key="`${ev.timestamp_ms}-${idx}`"
        class="flex items-center justify-between gap-4 rounded border px-2.5 py-1.5"
        :class="
          ev.kind === 'short_cleared'
            ? 'border-emerald-300 bg-emerald-50/70 text-emerald-900 dark:border-emerald-500/35 dark:bg-emerald-500/10 dark:text-emerald-300'
            : ev.kind === 'entered_cc' || ev.kind === 'safety_timeout' || ev.kind === 'over_temp'
              ? 'border-red-300 bg-red-50/70 text-red-900 dark:border-red-500/35 dark:bg-red-500/10 dark:text-red-300'
              : 'border-zinc-200 bg-zinc-50 text-zinc-700 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300'
        "
      >
        <div class="flex min-w-0 items-center gap-2">
          <span class="shrink-0 font-semibold">{{ ev.title }}</span>
          <span class="truncate text-[11px] opacity-80">{{ ev.message }}</span>
        </div>
        <span class="shrink-0 font-mono-num text-[10px] opacity-65">
          {{ fmtTimeSec(ev.timestamp_ms) }}
        </span>
      </div>
    </div>
  </div>
</template>
