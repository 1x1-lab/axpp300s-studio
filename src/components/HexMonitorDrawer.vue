<script setup lang="ts">
import {
  Bell,
  Bot,
  CheckCircle2,
  ChevronUp,
  Send,
  Settings,
  Sparkles,
  Terminal,
  Trash2,
} from "lucide-vue-next";
import { computed, ref, watch } from "vue";
import { tauriApi } from "../services/tauriApi";
import { useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import { type DrawerTab, useHexLogStore } from "../stores/hexLog";
import { useMcpStore } from "../stores/mcp";
import { useShortDebugStore } from "../stores/shortDebug";
import { useTelemetryStore } from "../stores/telemetry";

import type { SettingsSection } from "./SettingsView.vue";

const emit = defineEmits<{
  (e: "open-settings", section: SettingsSection): void;
}>();

const conn = useConnectionStore();
const ctrl = useControlStore();
const tel = useTelemetryStore();
const hexLog = useHexLogStore();
const shortStore = useShortDebugStore();
const mcp = useMcpStore();

const rawInput = ref("A5 FF 00 00 FF 5A");
const mcpLogFilter = ref<"all" | "error">("all");

const mcpErrorCount = computed(() => mcp.logs.filter((item) => !item.ok).length);
const filteredMcpLogs = computed(() =>
  mcpLogFilter.value === "error" ? mcp.logs.filter((item) => !item.ok) : mcp.logs
);

watch(
  () => conn.status.is_mock,
  (isMock) => {
    if (!isMock && hexLog.activeTab === "sim") {
      hexLog.activeTab = "events";
    }
  }
);

watch(
  () => mcp.status.enabled,
  (enabled) => {
    if (!enabled && hexLog.activeTab === "mcp") {
      hexLog.activeTab = "events";
      hexLog.open = false;
    }
  }
);

function selectTab(tab: DrawerTab) {
  hexLog.toggleTab(tab);
}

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

function fillQuick(hex: string) {
  rawInput.value = hex;
}

function fmtTimeMs(ms: number) {
  const d = new Date(ms);
  return `${d.toLocaleTimeString("zh-CN", { hour12: false })}.${String(d.getMilliseconds()).padStart(3, "0")}`;
}

function fmtTimeSec(ms: number) {
  return new Date(ms).toLocaleTimeString("zh-CN", { hour12: false });
}
</script>

<template>
  <!-- 全局通栏底部抽屉：集成 SERIAL HEX / 事件与声光 / 仿真演练，不挤压主界面 -->
  <aside
    class="fixed inset-x-0 bottom-0 z-40 flex flex-col border-t border-zinc-200 bg-white transition-transform duration-[240ms] ease-[cubic-bezier(0.22,1,0.36,1)] will-change-transform dark:border-zinc-800 dark:bg-[#0d0f14]"
    :class="
      hexLog.open
        ? 'translate-y-0 shadow-[0_-12px_32px_rgba(0,0,0,0.12)] dark:shadow-[0_-16px_42px_rgba(0,0,0,0.65)]'
        : 'translate-y-[236px]'
    "
  >
    <!-- 抽屉顶部把手与标签条 -->
    <div class="flex h-7 shrink-0 items-center justify-between px-3 text-xs">
      <div class="flex items-center gap-1">
        <button
          class="inline-flex h-6 items-center gap-1.5 rounded px-2 text-[11px] font-medium transition"
          :class="
            hexLog.open && hexLog.activeTab === 'hex'
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
              : 'text-zinc-600 hover:bg-zinc-100 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800/70 dark:hover:text-zinc-100'
          "
          @click="selectTab('hex')"
        >
          <Terminal class="h-3 w-3 shrink-0" />
          <span class="font-mono-num">SERIAL HEX ({{ hexLog.entries.length }})</span>
        </button>

        <button
          class="inline-flex h-6 items-center gap-1.5 rounded px-2 text-[11px] font-medium transition"
          :class="
            hexLog.open && hexLog.activeTab === 'events'
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
              : 'text-zinc-600 hover:bg-zinc-100 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800/70 dark:hover:text-zinc-100'
          "
          @click="selectTab('events')"
        >
          <Bell class="h-3 w-3" />
          <span>事件日志 ({{ tel.alerts.length }})</span>
        </button>

        <button
          v-if="conn.status.is_mock"
          class="inline-flex h-6 items-center gap-1.5 rounded px-2 text-[11px] font-medium transition"
          :class="
            hexLog.open && hexLog.activeTab === 'sim'
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
              : 'text-zinc-600 hover:bg-zinc-100 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800/70 dark:hover:text-zinc-100'
          "
          @click="selectTab('sim')"
        >
          <Sparkles class="h-3 w-3" />
          <span>仿真演练</span>
        </button>

        <button
          v-if="mcp.status.enabled"
          class="inline-flex h-6 items-center gap-1.5 rounded px-2 text-[11px] font-medium transition"
          :class="
            hexLog.open && hexLog.activeTab === 'mcp'
              ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
              : 'text-zinc-600 hover:bg-zinc-100 hover:text-zinc-950 dark:text-zinc-400 dark:hover:bg-zinc-800/70 dark:hover:text-zinc-100'
          "
          @click="selectTab('mcp')"
        >
          <span
            class="h-1.5 w-1.5 shrink-0 !translate-y-0 rounded-full"
            :class="
              mcp.status.running
                ? mcp.status.allow_control
                  ? 'bg-emerald-500'
                  : 'bg-amber-500'
                : mcp.status.last_error
                  ? 'bg-red-500'
                  : 'bg-zinc-400'
            "
          />
          <Bot class="h-3 w-3 shrink-0" />
          <span>MCP 日志 ({{ mcp.logs.length }})</span>
        </button>

        <!-- 收起态预览最新一条摘要 -->
        <span
          v-if="!hexLog.open && tel.alerts.length > 0"
          class="ml-2 max-w-[480px] truncate font-mono-num text-[11px] text-zinc-400"
        >
          最新事件: {{ tel.alerts[0].title }} · {{ tel.alerts[0].message }}
        </span>
        <span
          v-else-if="!hexLog.open && hexLog.entries.length > 0"
          class="ml-2 max-w-[480px] truncate font-mono-num text-[11px] text-zinc-400"
        >
          [{{ hexLog.entries[0].direction }}] {{ hexLog.entries[0].hex }} ·
          {{ hexLog.entries[0].summary }}
        </span>
      </div>

      <button
        class="inline-flex h-6 items-center gap-1 rounded px-2 text-[11px] text-zinc-500 transition hover:bg-zinc-100 hover:text-zinc-900 dark:text-zinc-400 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
        @click="hexLog.open = !hexLog.open"
      >
        <span>{{ hexLog.open ? "收起" : "展开" }}</span>
        <ChevronUp
          class="h-3.5 w-3.5 transition-transform duration-200 ease-[cubic-bezier(0.22,1,0.36,1)]"
          :class="hexLog.open ? 'rotate-180' : 'rotate-0'"
        />
      </button>
    </div>

    <!-- 抽屉内容区（固定 236px 高） -->
    <div
      class="flex h-[236px] shrink-0 flex-col border-t border-zinc-200 bg-zinc-50 px-4 py-2.5 dark:border-zinc-800/90 dark:bg-[#090a0d]"
    >
      <Transition name="panel-fade" mode="out-in">
      <!-- Tab 1: SERIAL HEX -->
      <div v-if="hexLog.activeTab === 'hex'" key="hex" class="flex min-h-0 flex-1 flex-col">
        <div class="mb-2 flex shrink-0 items-center justify-between gap-2 text-xs">
          <div class="flex items-center gap-1.5">
            <input
              v-model="rawInput"
              placeholder="输入十六进制帧，如 A5 08 01 00 09 5A"
              class="h-7 w-64 rounded border border-zinc-300 bg-white px-2 font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-100 dark:focus:border-zinc-400"
              @keydown.enter="sendManual"
            />
            <button
              :disabled="!conn.status.connected"
              class="inline-flex h-7 items-center justify-center gap-1 rounded bg-zinc-900 px-2.5 text-xs font-medium text-white enabled:hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-35 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white"
              @click="sendManual"
            >
              <Send class="h-3 w-3" />
              <span>发送</span>
            </button>

            <button
              class="inline-flex h-7 items-center justify-center rounded border border-zinc-300 bg-white px-2 font-mono-num text-[10px] text-zinc-600 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-400 dark:hover:border-zinc-400 dark:hover:text-zinc-100"
              @click="fillQuick('A5 FF 00 00 FF 5A')"
            >
              <span>0xFF查询</span>
            </button>
            <button
              class="inline-flex h-7 items-center justify-center rounded border border-zinc-300 bg-white px-2 font-mono-num text-[10px] text-zinc-600 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-400 dark:hover:border-zinc-400 dark:hover:text-zinc-100"
              @click="fillQuick('A5 00 4A 01 4B 5A')"
            >
              <span>VSET=3.30V</span>
            </button>
            <button
              class="inline-flex h-7 items-center justify-center rounded border border-zinc-300 bg-white px-2 font-mono-num text-[10px] text-zinc-600 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-400 dark:hover:border-zinc-400 dark:hover:text-zinc-100"
              @click="fillQuick('A5 08 01 00 09 5A')"
            >
              <span>ON</span>
            </button>
            <button
              class="inline-flex h-7 items-center justify-center rounded border border-zinc-300 bg-white px-2 font-mono-num text-[10px] text-zinc-600 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-400 dark:hover:border-zinc-400 dark:hover:text-zinc-100"
              @click="fillQuick('A5 08 00 00 08 5A')"
            >
              <span>OFF</span>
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

      <!-- Tab 2: 全局事件日志（声光试听已归口至「设置」页签） -->
      <div v-else-if="hexLog.activeTab === 'events'" key="events" class="flex min-h-0 flex-1 flex-col">
        <div class="mb-2 flex shrink-0 items-center justify-between gap-2 text-xs">
          <div class="flex items-center gap-2 text-[11px] text-zinc-500">
            <span class="font-medium text-zinc-700 dark:text-zinc-300">
              设备故障与状态跃迁记录 ({{ tel.alerts.length }})
            </span>
          </div>

          <div class="flex items-center gap-2">
            <button
              class="inline-flex h-6 items-center gap-1 rounded border border-zinc-300 bg-white px-2 text-[11px] text-zinc-700 hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100"
              @click="
                hexLog.open = false;
                emit('open-settings', 'general');
              "
            >
              <Settings class="h-3 w-3" />
              <span>声光设置</span>
            </button>
            <button
              v-if="tel.alerts.length > 0"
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

      <!-- Tab 3: 虚拟电源负载仿真（仅 Mock 模式可用） -->
      <div v-else-if="hexLog.activeTab === 'sim' && conn.status.is_mock" key="sim" class="flex min-h-0 flex-1 flex-col">
        <div class="flex flex-1 flex-col justify-center gap-3">
          <div class="flex items-center justify-between">
            <span class="text-xs font-medium text-zinc-600 dark:text-zinc-400">
              实时切换仿真板卡负载阻抗，任意页签下均可演练短路限流与解除检测：
            </span>
            <span class="font-mono-num text-xs text-zinc-500">
              当前 R_EQ: {{ tel.resistanceOhm !== null ? `${tel.resistanceOhm.toFixed(2)} Ω` : "OPEN" }}
            </span>
          </div>

          <div class="grid grid-cols-5 gap-2">
            <button
              class="h-10 rounded-md border border-zinc-300 bg-white text-xs font-medium text-zinc-800 hover:border-red-500 hover:text-red-600 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-200 dark:hover:border-red-400 dark:hover:bg-[#171b24] dark:hover:text-red-400"
              @click="shortStore.setMockProfile({ kind: 'dead_short', resistance_ohm: 0.45 })"
            >
              <span>0.45Ω 死短路</span>
            </button>
            <button
              class="h-10 rounded-md border border-zinc-300 bg-white text-xs font-medium text-zinc-800 hover:border-amber-500 hover:text-amber-600 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-200 dark:hover:border-amber-400 dark:hover:bg-[#171b24] dark:hover:text-amber-400"
              @click="shortStore.setMockProfile({ kind: 'dead_short', resistance_ohm: 4.5 })"
            >
              <span>4.5Ω 芯片漏电</span>
            </button>
            <button
              class="h-10 rounded-md border border-zinc-300 bg-white text-xs font-medium text-zinc-800 hover:border-zinc-900 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-200 dark:hover:border-zinc-400"
              @click="
                shortStore.setMockProfile({
                  kind: 'intermittent_short',
                  short_ohm: 0.6,
                  normal_ohm: 35,
                })
              "
            >
              <span>间歇性短路</span>
            </button>
            <button
              class="h-10 rounded-md border border-zinc-300 bg-white text-xs font-medium text-zinc-800 hover:border-emerald-500 hover:text-emerald-600 dark:border-zinc-700 dark:bg-[#111318] dark:text-zinc-200 dark:hover:border-emerald-400 dark:hover:bg-[#171b24] dark:hover:text-emerald-400"
              @click="shortStore.setMockProfile({ kind: 'normal_board', resistance_ohm: 33 })"
            >
              <span>33Ω 正常板卡</span>
            </button>
            <button
              class="inline-flex h-10 items-center justify-center gap-1.5 rounded-md bg-emerald-600 text-xs font-semibold text-white hover:bg-emerald-700"
              @click="shortStore.triggerMockShortCleared()"
            >
              <CheckCircle2 class="h-4 w-4" />
              <span>模拟吹掉短路电容</span>
            </button>
          </div>
        </div>
      </div>

      <!-- Tab 4: MCP 实时调用审计日志（仅在 MCP 开启时展示，配置归口到「设置」页签） -->
      <div v-else-if="hexLog.activeTab === 'mcp' && mcp.status.enabled" key="mcp" class="flex min-h-0 flex-1 flex-col">
        <div
          class="flex min-h-0 flex-1 flex-col overflow-hidden rounded-lg border border-zinc-200 bg-white dark:border-zinc-800 dark:bg-[#111318]"
        >
          <div
            class="flex h-8 shrink-0 items-center justify-between border-b border-zinc-100 px-3 text-[11px] dark:border-zinc-800/80"
          >
            <div class="flex items-center gap-2">
              <span class="font-mono-num font-semibold tracking-[0.08em] text-zinc-900 uppercase dark:text-zinc-100">
                MCP AUDIT LOG
              </span>
              <span class="font-mono-num text-[10px] text-zinc-400">
                {{ filteredMcpLogs.length }} / {{ mcp.logs.length }}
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
              <div
                class="flex rounded border border-zinc-200 bg-zinc-100 p-0.5 text-[10px] dark:border-zinc-800 dark:bg-[#0d0f14]"
              >
                <button
                  class="inline-flex h-4 items-center rounded px-1.5 font-medium transition"
                  :class="
                    mcpLogFilter === 'all'
                      ? 'bg-zinc-900 text-white dark:bg-[#232a38] dark:text-zinc-50 dark:ring-1 dark:ring-inset dark:ring-zinc-500/65'
                      : 'text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100'
                  "
                  @click="mcpLogFilter = 'all'"
                >
                  <span>全部</span>
                </button>
                <button
                  class="inline-flex h-4 items-center rounded px-1.5 font-medium transition"
                  :class="
                    mcpLogFilter === 'error'
                      ? 'bg-red-600 text-white'
                      : 'text-zinc-500 hover:text-zinc-900 dark:text-zinc-400 dark:hover:text-zinc-100'
                  "
                  @click="mcpLogFilter = 'error'"
                >
                  <span>错误{{ mcpErrorCount > 0 ? ` (${mcpErrorCount})` : "" }}</span>
                </button>
              </div>

              <button
                class="inline-flex h-5 items-center gap-1 rounded border border-zinc-300 bg-white px-2 text-[10px] font-medium text-zinc-700 transition hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:border-zinc-400 dark:hover:bg-[#1c202a] dark:hover:text-zinc-100"
                @click="
                  hexLog.open = false;
                  emit('open-settings', 'mcp');
                "
              >
                <Settings class="h-3 w-3" />
                <span>打开设置</span>
              </button>

              <button
                v-if="mcp.logs.length > 0"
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
                class="inline-flex items-center gap-1 rounded border border-zinc-200 bg-zinc-50 px-2.5 py-1 font-sans text-[11px] font-medium text-zinc-600 transition hover:border-zinc-900 hover:text-zinc-950 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400 dark:hover:border-zinc-500 dark:hover:text-zinc-100"
                @click="
                  hexLog.open = false;
                  emit('open-settings', 'mcp');
                "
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
                <span class="shrink-0 text-[10px] text-zinc-400">{{ fmtTimeMs(item.timestamp_ms) }}</span>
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
      </Transition>
    </div>
  </aside>
</template>
