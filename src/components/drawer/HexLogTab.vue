<script setup lang="ts">
import { Send, Trash2 } from "lucide-vue-next";
import { ref } from "vue";
import { tauriApi } from "../../services/tauriApi";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { useHexLogStore } from "../../stores/hexLog";
import { fmtTimeMs } from "../../utils/format";
import { UiButton } from "../ui";

const conn = useConnectionStore();
const ctrl = useControlStore();
const hexLog = useHexLogStore();

const rawInput = ref("A5 FF 00 00 FF 5A");

const QUICK_FRAMES = [
  { label: "0xFF查询", hex: "A5 FF 00 00 FF 5A" },
  { label: "VSET=3.30V", hex: "A5 00 4A 01 4B 5A" },
  { label: "ON", hex: "A5 08 01 00 09 5A" },
  { label: "OFF", hex: "A5 08 00 00 08 5A" },
];

function parseHexBytes(str: string): number[] | null {
  const cleaned = str.trim().split(/[\s,]+/).filter(Boolean);
  if (cleaned.length === 0) return null;
  const out: number[] = [];
  for (const token of cleaned) {
    const num = parseInt(token.replace(/^0x/i, ""), 16);
    if (Number.isNaN(num) || num < 0 || num > 255) return null;
    out.push(num);
  }
  return out;
}

async function sendManual() {
  const bytes = parseHexBytes(rawInput.value);
  if (!bytes) {
    ctrl.notify("Hex 格式无效，示例: A5 00 E8 03 EB 5A", "error");
    return;
  }
  try {
    const expectAck = !(bytes.length >= 2 && bytes[1] === 0xff);
    const rx = await tauriApi.sendRawHexFrame(bytes, expectAck);
    ctrl.notify(rx ? `收到回传: ${rx}` : "已发送（无回传字节）", rx ? "ok" : "warn");
  } catch (e) {
    ctrl.notify(String(e), "error");
  }
}
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div class="mb-2 flex shrink-0 items-center justify-between gap-2 text-xs">
      <div class="flex items-center gap-1.5">
        <input
          v-model="rawInput"
          placeholder="输入十六进制帧，如 A5 08 01 00 09 5A"
          class="h-7 w-64 rounded border border-zinc-300 bg-white px-2 font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-100 dark:focus:border-zinc-400"
          @keydown.enter="sendManual"
        />
        <UiButton variant="primary" size="sm" :disabled="!conn.status.connected" @click="sendManual">
          <Send class="h-3 w-3" />
          <span>发送</span>
        </UiButton>

        <button
          v-for="q in QUICK_FRAMES"
          :key="q.label"
          type="button"
          class="inline-flex h-7 items-center justify-center rounded border border-zinc-300 bg-white px-2 font-mono-num text-[10px] text-zinc-600 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-400 dark:hover:border-zinc-400 dark:hover:text-zinc-100"
          @click="rawInput = q.hex"
        >
          <span>{{ q.label }}</span>
        </button>
      </div>

      <div class="flex items-center gap-3">
        <label class="flex cursor-pointer items-center gap-1.5 text-[11px] text-zinc-500">
          <input
            v-model="hexLog.filterQueryFrames"
            type="checkbox"
            class="accent-zinc-900 dark:accent-zinc-200"
          />
          <span>过滤高频 0xFF 回传</span>
        </label>
        <button
          type="button"
          class="inline-flex items-center gap-1 text-[11px] text-zinc-500 hover:text-red-500"
          @click="hexLog.clear()"
        >
          <Trash2 class="h-3 w-3" />
          <span>清空</span>
        </button>
      </div>
    </div>

    <div
      class="min-h-0 flex-1 overflow-y-auto rounded border border-zinc-200 bg-white p-2 font-mono-num text-[11px] dark:border-zinc-800 dark:bg-[#111318]"
    >
      <div v-if="hexLog.entries.length === 0" class="py-12 text-center text-zinc-400 dark:text-zinc-600">
        NO FRAMES
      </div>
      <div
        v-for="(item, idx) in hexLog.entries"
        :key="`${item.timestamp_ms}-${idx}`"
        class="flex items-center gap-2 border-b border-zinc-100 py-0.5 last:border-0 dark:border-zinc-800/60"
      >
        <span class="shrink-0 text-zinc-400">{{ fmtTimeMs(item.timestamp_ms) }}</span>
        <span
          class="w-7 shrink-0 rounded px-1 text-center text-[10px] font-semibold"
          :class="
            item.direction === 'TX'
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-100 dark:ring-1 dark:ring-inset dark:ring-zinc-600/70'
              : item.ok
                ? 'bg-blue-50 text-blue-700 dark:bg-sky-500/15 dark:text-sky-400'
                : 'bg-red-50 text-red-700 dark:bg-red-500/20 dark:text-red-400'
          "
        >
          {{ item.direction }}
        </span>
        <span class="shrink-0 font-medium text-zinc-900 dark:text-zinc-200">{{ item.hex || "(空)" }}</span>
        <span class="truncate text-zinc-500 dark:text-zinc-400">— {{ item.summary }}</span>
      </div>
    </div>
  </div>
</template>
