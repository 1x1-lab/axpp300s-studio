<script setup lang="ts">
import {
  Bot,
  Maximize2,
  Minimize2,
  Monitor,
  Moon,
  PictureInPicture2,
  Plug,
  Radar,
  RefreshCw,
  Sun,
  Unplug,
  Volume2,
  VolumeX,
} from "lucide-vue-next";
import { computed } from "vue";
import { COMMON_BAUDS, useConnectionStore } from "../stores/connection";
import { useControlStore } from "../stores/control";
import { useMcpStore } from "../stores/mcp";
import { useTelemetryStore } from "../stores/telemetry";
import type { ThemeMode } from "../types/power";
import UiSelect, { type UiSelectOption } from "./UiSelect.vue";

const props = defineProps<{
  themeMode: ThemeMode;
  themeLabel: string;
  isFullscreen: boolean;
  inSettings: boolean;
}>();

const emit = defineEmits<{
  (e: "cycle-theme"): void;
  (e: "toggle-fullscreen"): void;
  (e: "open-settings"): void;
}>();

const conn = useConnectionStore();
const tel = useTelemetryStore();
const ctrl = useControlStore();
const mcp = useMcpStore();

const portOptions = computed<UiSelectOption[]>(() =>
  conn.ports.map((p) => ({
    value: p.port_name,
    label: p.port_name,
    badge: p.is_ch340 ? "CH340" : undefined,
    sublabel: p.description || undefined,
  }))
);

const baudOptions: UiSelectOption[] = COMMON_BAUDS.map((b) => ({
  value: b,
  label: String(b),
}));

async function handleProbe() {
  const baud = await conn.probeBaud();
  if (baud) {
    ctrl.notify(`探测成功：AX PP300 响应波特率 ${baud} bps`, "ok");
  } else if (conn.lastError) {
    ctrl.notify(conn.lastError, "error");
  }
}

async function handleConnectToggle() {
  if (conn.status.connected && !conn.status.is_mock) {
    await conn.disconnect();
    ctrl.notify("已断开串口连接", "warn");
  } else {
    await conn.connectSerial();
    if (conn.lastError) ctrl.notify(conn.lastError, "error");
    else ctrl.notify(`已连接 ${conn.selectedPort} (${conn.selectedBaud} bps)`, "ok");
  }
}
</script>

<template>
  <header
    class="flex shrink-0 items-center justify-between gap-2 border-b border-zinc-200 bg-white px-4 py-2 dark:border-zinc-800/90 dark:bg-[#0d0f14]"
  >
    <!-- 左侧：品牌标识与串口连接 -->
    <div class="flex min-w-0 items-center gap-2">
      <div class="flex shrink-0 items-center gap-2 pr-2">
        <div class="h-4 w-1 rounded-full bg-zinc-900 dark:bg-zinc-100" />
        <div class="leading-none">
          <div class="font-mono-num text-xs font-bold tracking-[0.16em] text-zinc-950 dark:text-zinc-100">
            AX·PP300S
          </div>
          <div class="mt-0.5 text-[9px] font-medium tracking-[0.14em] text-zinc-400 uppercase dark:text-zinc-500">
            POWER TELEMETRY
          </div>
        </div>
      </div>

      <div class="h-5 w-px shrink-0 bg-zinc-200 dark:bg-zinc-800" />

      <div class="flex items-center gap-1.5">
        <UiSelect
          :model-value="conn.selectedPort"
          :options="portOptions"
          placeholder="未检测到串口"
          empty-text="未检测到可用串口，请检查 USB 线或点击刷新"
          :disabled="conn.status.connected && !conn.status.is_mock"
          mono
          trigger-class="h-8 w-[166px] shrink-0"
          :menu-min-width="240"
          @update:model-value="(v) => (conn.selectedPort = String(v))"
        />

        <button
          title="刷新串口列表"
          :disabled="conn.status.connected && !conn.status.is_mock"
          class="flex h-8 w-8 shrink-0 items-center justify-center rounded-md border border-zinc-300 bg-white text-zinc-600 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-50 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-40 dark:border-zinc-700/80 dark:bg-[#13161d] dark:text-zinc-400 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-[#1c202a] dark:enabled:hover:text-zinc-100"
          @click="conn.refreshPorts()"
        >
          <RefreshCw class="h-3.5 w-3.5" />
        </button>

        <UiSelect
          :model-value="conn.selectedBaud"
          :options="baudOptions"
          :disabled="conn.status.connected && !conn.status.is_mock"
          mono
          trigger-class="h-8 w-[88px] shrink-0"
          title="串口波特率 (bps)"
          @update:model-value="(v) => (conn.selectedBaud = Number(v))"
        />

        <button
          title="自动向设备发送 0xFF 探测波特率"
          :disabled="(conn.status.connected && !conn.status.is_mock) || conn.probing || !conn.selectedPort"
          class="flex h-8 shrink-0 items-center gap-1 rounded-md border border-zinc-300 bg-white px-2.5 text-xs font-medium text-zinc-700 transition enabled:hover:border-zinc-400 enabled:hover:bg-zinc-50 enabled:hover:text-zinc-950 disabled:cursor-not-allowed disabled:opacity-40 dark:border-zinc-700/80 dark:bg-[#13161d] dark:text-zinc-300 dark:enabled:hover:border-zinc-600 dark:enabled:hover:bg-[#1c202a] dark:enabled:hover:text-white"
          @click="handleProbe"
        >
          <Radar class="h-3.5 w-3.5" :class="{ 'animate-spin': conn.probing }" />
          <span>{{ conn.probing ? "探测中" : "探测" }}</span>
        </button>

        <button
          :disabled="conn.connecting || (!(conn.status.connected && !conn.status.is_mock) && !conn.selectedPort)"
          class="flex h-8 shrink-0 items-center gap-1.5 rounded-md px-3 text-xs font-medium transition disabled:opacity-35"
          :class="
            conn.status.connected && !conn.status.is_mock
              ? 'border border-zinc-300 bg-zinc-100 text-zinc-800 enabled:hover:bg-zinc-200 dark:border-zinc-700 dark:bg-zinc-800 dark:text-zinc-100 dark:enabled:hover:bg-zinc-700'
              : 'bg-zinc-900 text-white enabled:hover:bg-zinc-800 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white'
          "
          @click="handleConnectToggle"
        >
          <Unplug v-if="conn.status.connected && !conn.status.is_mock" class="h-3.5 w-3.5" />
          <Plug v-else class="h-3.5 w-3.5" />
          <span>{{ conn.status.connected && !conn.status.is_mock ? "断开" : "连接串口" }}</span>
        </button>
      </div>
    </div>

    <!-- 右侧：桌面工具 -->
    <div class="flex shrink-0 items-center gap-1.5">
      <button
        :title="tel.muted ? '已静音（点击开启提示音）' : '提示音开启（点击静音）'"
        class="flex h-8 w-8 items-center justify-center rounded-md border border-zinc-300 bg-white transition hover:border-zinc-400 hover:bg-zinc-50 dark:border-zinc-700/80 dark:bg-[#13161d] dark:hover:border-zinc-600 dark:hover:bg-[#1c202a]"
        :class="tel.muted ? 'text-zinc-400 dark:text-zinc-500 dark:hover:text-zinc-200' : 'text-zinc-800 dark:text-zinc-200 dark:hover:text-white'"
        @click="tel.toggleMute()"
      >
        <Transition name="icon-pop" mode="out-in">
          <VolumeX v-if="tel.muted" key="muted" class="h-3.5 w-3.5" />
          <Volume2 v-else key="unmuted" class="h-3.5 w-3.5" />
        </Transition>
      </button>

      <button
        v-if="mcp.status.enabled"
        :title="
          mcp.status.running
            ? `MCP AI 服务运行中 (${mcp.status.endpoint_url}) · ${mcp.status.allow_control ? '允许操作上位机' : '仅只读诊断'}，点击打开设置`
            : `MCP 启动异常: ${mcp.status.last_error || '未就绪'}`
        "
        class="inline-flex h-8 items-center gap-1.5 rounded-md border px-2.5 text-xs font-medium transition"
        :class="
          props.inSettings
            ? 'border-zinc-900 bg-zinc-100 text-zinc-950 dark:border-zinc-400 dark:bg-zinc-800/90 dark:text-zinc-100'
            : mcp.status.last_error
              ? 'border-red-300 bg-red-50/70 text-red-700 hover:border-red-400 hover:bg-red-50 dark:border-red-500/40 dark:bg-red-500/10 dark:text-red-400 dark:hover:border-red-400/70 dark:hover:bg-red-500/15'
              : mcp.status.running
                ? 'border-zinc-300 bg-white text-zinc-800 hover:border-zinc-400 hover:bg-zinc-50 dark:border-zinc-700/80 dark:bg-[#13161d] dark:text-zinc-200 dark:hover:border-zinc-600 dark:hover:bg-[#1c202a] dark:hover:text-white'
                : 'border-zinc-300 bg-white text-zinc-500 hover:border-zinc-400 hover:bg-zinc-50 hover:text-zinc-800 dark:border-zinc-800 dark:bg-[#13161d] dark:text-zinc-500 dark:hover:border-zinc-600 dark:hover:bg-[#1c202a] dark:hover:text-zinc-300'
        "
        @click="emit('open-settings')"
      >
        <span
          class="h-1.5 w-1.5 shrink-0 !translate-y-0 rounded-full"
          :class="
            mcp.status.running
              ? mcp.status.allow_control
                ? 'bg-emerald-500 shadow-[0_0_6px_rgba(16,185,129,0.7)]'
                : 'bg-amber-500'
              : mcp.status.last_error
                ? 'bg-red-500'
                : 'bg-zinc-400 dark:bg-zinc-600'
          "
        />
        <Bot class="h-3.5 w-3.5 shrink-0" />
        <span class="font-mono-num text-[11px]">
          {{
            mcp.status.running
              ? `MCP :${mcp.status.port}${mcp.status.allow_control ? "" : " RO"}`
              : mcp.status.last_error
                ? "MCP ERR"
                : "MCP OFF"
          }}
        </span>
      </button>

      <button
        title="打开 / 隐藏置顶迷你悬浮窗"
        class="flex h-8 items-center gap-1 rounded-md border px-2.5 text-xs font-medium transition"
        :class="
          conn.miniHudOpen
            ? 'border-zinc-900 bg-zinc-900 text-white hover:bg-zinc-800 dark:border-zinc-400/80 dark:bg-[#232a38] dark:text-white dark:hover:bg-[#2b3344]'
            : 'border-zinc-300 bg-white text-zinc-700 hover:border-zinc-400 hover:bg-zinc-50 hover:text-zinc-950 dark:border-zinc-700/80 dark:bg-[#13161d] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#1c202a] dark:hover:text-white'
        "
        @click="conn.toggleMiniHud()"
      >
        <PictureInPicture2 class="h-3.5 w-3.5" />
        <span>悬浮窗</span>
      </button>

      <button
        :title="`主题：${props.themeLabel}（点击切换：跟随系统 / 浅色 / 深色）`"
        class="flex h-8 w-8 items-center justify-center rounded-md border border-zinc-300 bg-white text-zinc-700 transition hover:border-zinc-400 hover:bg-zinc-50 hover:text-zinc-950 dark:border-zinc-700/80 dark:bg-[#13161d] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#1c202a] dark:hover:text-white"
        @click="emit('cycle-theme')"
      >
        <Transition name="icon-pop" mode="out-in">
          <Monitor v-if="props.themeMode === 'system'" key="system" class="h-3.5 w-3.5" />
          <Sun v-else-if="props.themeMode === 'light'" key="light" class="h-3.5 w-3.5" />
          <Moon v-else key="dark" class="h-3.5 w-3.5" />
        </Transition>
      </button>

      <button
        :title="props.isFullscreen ? '退出全屏 (F11)' : '全屏显示 (F11)'"
        class="flex h-8 w-8 items-center justify-center rounded-md border transition"
        :class="
          props.isFullscreen
            ? 'border-zinc-900 bg-zinc-900 text-white hover:bg-zinc-800 dark:border-zinc-400/80 dark:bg-[#232a38] dark:text-white dark:hover:bg-[#2b3344]'
            : 'border-zinc-300 bg-white text-zinc-700 hover:border-zinc-400 hover:bg-zinc-50 hover:text-zinc-950 dark:border-zinc-700/80 dark:bg-[#13161d] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#1c202a] dark:hover:text-white'
        "
        @click="emit('toggle-fullscreen')"
      >
        <Transition name="icon-pop" mode="out-in">
          <Minimize2 v-if="props.isFullscreen" key="fs-on" class="h-3.5 w-3.5" />
          <Maximize2 v-else key="fs-off" class="h-3.5 w-3.5" />
        </Transition>
      </button>
    </div>
  </header>
</template>
