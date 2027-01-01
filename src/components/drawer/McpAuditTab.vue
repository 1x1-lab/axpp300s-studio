<script setup lang="ts">
import { Settings, Trash2 } from "lucide-vue-next";
import { computed, ref } from "vue";
import { useMcpStore } from "../../stores/mcp";
import { fmtDateTimeMs, fmtFullDateTimeMs } from "../../utils/format";
import { UiSegmented, type UiSegmentedOption } from "../ui";

const emit = defineEmits<{
  (e: "open-mcp-settings"): void;
}>();

const mcp = useMcpStore();
const mcpLogFilter = ref<"all" | "error">("all");

const mcpErrorCount = computed(() => mcp.logs.filter((item) => !item.ok).length);
const filteredMcpLogs = computed(() =>
  mcpLogFilter.value === "error" ? mcp.logs.filter((item) => !item.ok) : mcp.logs
);

const filterOptions = computed<UiSegmentedOption[]>(() => [
  { value: "all", label: "全部" },
  {
    value: "error",
    label: `错误${mcpErrorCount.value > 0 ? ` (${mcpErrorCount.value})` : ""}`,
    activeDanger: true,
  },
]);
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col">
    <div
      class="flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border border-zinc-200 bg-white dark:border-zinc-800 dark:bg-[#111318]"
    >
      <div
        class="flex h-8 shrink-0 items-center justify-between border-b border-zinc-100 px-3 text-[11px] dark:border-zinc-800/80"
      >
        <div class="flex items-center gap-2">
          <span
            class="font-mono-num font-semibold tracking-[0.08em] text-zinc-900 uppercase dark:text-zinc-100"
            title="本地持久化保存最近 30 天审计记录（最多 1000 条）"
          >
            MCP AUDIT LOG
          </span>
          <span
            class="font-mono-num text-[10px] text-zinc-400"
            title="本地持久化保留最近 30 天，最多 1000 条"
          >
            {{ filteredMcpLogs.length }} / {{ mcp.logs.length }} · 30D
          </span>
          <span
            class="inline-flex items-center gap-1 rounded border px-1.5 py-0.5 font-mono-num text-[10px]"
            :class="
              mcp.status.running
                ? mcp.status.allow_control
                  ? 'border-emerald-300/80 bg-emerald-50 text-emerald-700 dark:border-emerald-500/35 dark:bg-emerald-500/10 dark:text-emerald-400'
                  : 'border-amber-300/80 bg-amber-50 text-amber-700 dark:border-amber-500/35 dark:bg-amber-500/10 dark:text-amber-400'
                : 'border-zinc-200 bg-zinc-50 text-zinc-500 dark:border-zinc-800 dark:bg-zinc-900 dark:text-zinc-400'
            "
          >
            <span
              class="h-1.5 w-1.5 rounded-full"
              :class="
                mcp.status.running
                  ? mcp.status.allow_control
                    ? 'bg-emerald-500'
                    : 'bg-amber-500'
                  : 'bg-zinc-400'
              "
            />
            <span>
              {{
                mcp.status.running
                  ? `${mcp.status.endpoint_url} · ${mcp.status.allow_control ? "完整控制" : "只读"}`
                  : "OFFLINE"
              }}
            </span>
          </span>
          <span
            v-if="mcp.status.active_sse_clients > 0"
            class="rounded border border-emerald-300/80 bg-emerald-50 px-1.5 py-0.5 font-mono-num text-[10px] font-semibold text-emerald-700 dark:border-emerald-500/35 dark:bg-emerald-500/10 dark:text-emerald-400"
          >
            SSE ×{{ mcp.status.active_sse_clients }}
          </span>
        </div>

        <div class="flex items-center gap-2">
          <UiSegmented
            :model-value="mcpLogFilter"
            :options="filterOptions"
            size="xs"
            @update:model-value="(v) => (mcpLogFilter = v as 'all' | 'error')"
          />

          <button
            type="button"
            class="inline-flex h-5 items-center gap-1 rounded border border-zinc-300 bg-white px-2 text-[10px] font-medium text-zinc-700 transition hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100"
            @click="emit('open-mcp-settings')"
          >
            <Settings class="h-3 w-3" />
            <span>打开设置</span>
          </button>

          <button
            v-if="mcp.logs.length > 0"
            type="button"
            class="inline-flex h-5 items-center gap-1 rounded px-1.5 text-[11px] text-zinc-500 transition hover:bg-zinc-100 hover:text-red-500 dark:hover:bg-zinc-800"
            @click="mcp.clearLogs()"
          >
            <Trash2 class="h-3 w-3" />
            <span>清空</span>
          </button>
        </div>
      </div>

      <div class="min-h-0 flex-1 overflow-y-auto px-3 py-1.5 font-mono-num text-[11px]">
        <div
          v-if="filteredMcpLogs.length === 0"
          class="flex h-full flex-col items-center justify-center gap-1.5 text-center"
        >
          <span class="text-[11px] tracking-wider text-zinc-400 dark:text-zinc-500">
            {{
              mcpLogFilter === "error"
                ? "NO ERROR CALLS"
                : `WAITING FOR AI CLIENT · ${mcp.status.endpoint_url}`
            }}
          </span>
          <button
            v-if="mcp.logs.length === 0"
            type="button"
            class="inline-flex items-center gap-1 rounded border border-zinc-200 bg-zinc-50 px-2.5 py-1 font-sans text-[11px] font-medium text-zinc-600 transition hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400 dark:hover:border-zinc-500 dark:hover:text-zinc-100"
            @click="emit('open-mcp-settings')"
          >
            <Settings class="h-3 w-3" />
            <span>前往「设置」查看接入配置</span>
          </button>
        </div>

        <div
          v-for="item in filteredMcpLogs"
          :key="item.id"
          class="flex items-center justify-between gap-2.5 border-b border-zinc-100 py-1.5 last:border-0 dark:border-zinc-800/60"
        >
          <div class="flex min-w-0 items-center gap-2">
            <span
              class="shrink-0 text-[10px] text-zinc-400"
              :title="fmtFullDateTimeMs(item.timestamp_ms)"
            >
              {{ fmtDateTimeMs(item.timestamp_ms) }}
            </span>
            <span
              class="w-8 shrink-0 rounded px-1 py-0.5 text-center text-[10px] font-semibold"
              :class="
                item.ok
                  ? 'bg-emerald-50 text-emerald-700 dark:bg-emerald-500/15 dark:text-emerald-400'
                  : 'bg-red-50 text-red-700 dark:bg-red-500/20 dark:text-red-400'
              "
            >
              {{ item.ok ? "OK" : "ERR" }}
            </span>
            <span
              class="shrink-0 rounded bg-zinc-100 px-1.5 py-0.5 text-[10.5px] font-semibold text-zinc-900 dark:bg-zinc-800/90 dark:text-zinc-100"
            >
              {{ item.tool_name || item.method }}
            </span>
            <span
              class="truncate"
              :class="
                item.ok
                  ? 'text-zinc-500 dark:text-zinc-400'
                  : 'text-red-600 dark:text-red-400'
              "
              :title="item.error ? `${item.summary}: ${item.error}` : item.summary"
            >
              {{ item.error ? `${item.summary}: ${item.error}` : item.summary }}
            </span>
          </div>
          <span class="shrink-0 text-[10px] text-zinc-400">{{ item.duration_ms }}ms</span>
        </div>
      </div>
    </div>
  </div>
</template>
