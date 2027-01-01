<script setup lang="ts">
import { Bell, Bot, ChevronUp, Sparkles, Terminal } from "lucide-vue-next";
import { watch } from "vue";
import { useConnectionStore } from "../../stores/connection";
import { type DrawerTab, useHexLogStore } from "../../stores/hexLog";
import { useMcpStore } from "../../stores/mcp";
import { useTelemetryStore } from "../../stores/telemetry";
import type { SettingsSection } from "../settings/safetyHelpers";
import EventLogTab from "./EventLogTab.vue";
import HexLogTab from "./HexLogTab.vue";
import McpAuditTab from "./McpAuditTab.vue";
import SimDrawerTab from "./SimDrawerTab.vue";

const emit = defineEmits<{
  (e: "open-settings", section: SettingsSection): void;
}>();

const conn = useConnectionStore();
const tel = useTelemetryStore();
const hexLog = useHexLogStore();
const mcp = useMcpStore();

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

function isTabActive(tab: DrawerTab): boolean {
  return hexLog.open && hexLog.activeTab === tab;
}

function jumpToSettings(section: SettingsSection) {
  hexLog.open = false;
  emit("open-settings", section);
}
</script>

<template>
  <!-- 全局通栏底部抽屉：集成 SERIAL HEX / 事件与声光 / 仿真演练 / MCP 审计，不挤压主界面 -->
  <aside
    class="drawer-shell fixed inset-x-0 bottom-0 z-40 flex flex-col transition-transform duration-[240ms] ease-[cubic-bezier(0.22,1,0.36,1)] will-change-transform"
    :data-open="hexLog.open || undefined"
    :class="hexLog.open ? 'translate-y-0' : 'translate-y-[236px]'"
  >
    <!-- 抽屉顶部把手与标签条 -->
    <div class="flex h-7 shrink-0 items-center justify-between px-3 text-xs">
      <div class="flex items-center gap-1">
        <button
          type="button"
          class="drawer-tab-btn inline-flex h-6 items-center gap-1.5 rounded px-2 text-[11px] font-medium transition"
          :data-active="isTabActive('hex') || undefined"
          @click="hexLog.toggleTab('hex')"
        >
          <Terminal class="h-3 w-3 shrink-0" />
          <span class="font-mono-num">SERIAL HEX ({{ hexLog.entries.length }})</span>
        </button>

        <button
          type="button"
          class="drawer-tab-btn inline-flex h-6 items-center gap-1.5 rounded px-2 text-[11px] font-medium transition"
          :data-active="isTabActive('events') || undefined"
          @click="hexLog.toggleTab('events')"
        >
          <Bell class="h-3 w-3" />
          <span>事件日志 ({{ tel.alerts.length }})</span>
        </button>

        <button
          v-if="conn.status.is_mock"
          type="button"
          class="drawer-tab-btn inline-flex h-6 items-center gap-1.5 rounded px-2 text-[11px] font-medium transition"
          :data-active="isTabActive('sim') || undefined"
          @click="hexLog.toggleTab('sim')"
        >
          <Sparkles class="h-3 w-3" />
          <span>仿真演练</span>
        </button>

        <button
          v-if="mcp.status.enabled"
          type="button"
          class="drawer-tab-btn inline-flex h-6 items-center gap-1.5 rounded px-2 text-[11px] font-medium transition"
          :data-active="isTabActive('mcp') || undefined"
          @click="hexLog.toggleTab('mcp')"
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
        type="button"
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
      class="flex h-[236px] shrink-0 flex-col border-t border-line-subtle bg-surface-drawer px-4 py-2.5"
    >
      <Transition name="panel-fade" mode="out-in">
        <HexLogTab v-if="hexLog.activeTab === 'hex'" key="hex" />
        <EventLogTab
          v-else-if="hexLog.activeTab === 'events'"
          key="events"
          @open-general-settings="jumpToSettings('general')"
        />
        <SimDrawerTab v-else-if="hexLog.activeTab === 'sim' && conn.status.is_mock" key="sim" />
        <McpAuditTab
          v-else-if="hexLog.activeTab === 'mcp' && mcp.status.enabled"
          key="mcp"
          @open-mcp-settings="jumpToSettings('mcp')"
        />
      </Transition>
    </div>
  </aside>
</template>
