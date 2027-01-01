<script setup lang="ts">
import { Bot, Check, Copy, Power, ScrollText, ShieldCheck, Terminal } from "lucide-vue-next";
import { ref, watch } from "vue";
import { useControlStore } from "../../stores/control";
import { useHexLogStore } from "../../stores/hexLog";
import { useMcpStore } from "../../stores/mcp";
import { HelpTip, UiButton, UiCard, UiSegmented, UiSwitch, type UiSegmentedOption } from "../ui";

const ctrl = useControlStore();
const mcp = useMcpStore();
const hexLog = useHexLogStore();

const draftMcpPort = ref(String(mcp.status.port));
const clientTab = ref<"http" | "sse" | "stdio">("http");
const copiedKey = ref<string | null>(null);

const CLIENT_TABS: UiSegmentedOption[] = [
  { value: "http", label: "Streamable HTTP", mono: true },
  { value: "sse", label: "Legacy SSE", mono: true },
  { value: "stdio", label: "Stdio 桥接" },
];

watch(
  () => mcp.status.port,
  (p) => {
    draftMcpPort.value = String(p);
  }
);

async function applyMcpPort() {
  const num = parseInt(draftMcpPort.value, 10);
  if (Number.isNaN(num) || num < 1024 || num > 65535) {
    ctrl.notify("MCP 端口须在 1024 ~ 65535 之间", "error");
    draftMcpPort.value = String(mcp.status.port);
    return;
  }
  await mcp.updateSettings({ port: num });
}

async function copyWithFeedback(text: string, label: string, key: string) {
  await mcp.copyText(text, label);
  copiedKey.value = key;
  setTimeout(() => {
    if (copiedKey.value === key) copiedKey.value = null;
  }, 1500);
}
</script>

<template>
  <div class="grid grid-cols-12 gap-3">
    <!-- 左卡：服务控制与权限 -->
    <UiCard class="col-span-5 flex flex-col justify-between gap-3">
      <div class="space-y-3">
        <div class="flex items-center justify-between gap-2">
          <div class="flex items-center gap-2">
            <Bot
              class="h-4 w-4 shrink-0"
              :class="mcp.status.running ? 'text-emerald-500' : 'text-zinc-400'"
            />
            <div>
              <div class="flex items-center gap-1.5">
                <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                  MCP AI 服务
                </h2>
                <HelpTip
                  text="仅监听本机 127.0.0.1 并校验本地 Origin，允许 AI 客户端调查波形、告警、串口帧并按权限操控上位机。"
                />
              </div>
              <p class="mt-0.5 text-[11px] text-zinc-500">
                Streamable HTTP · SSE · Stdio 桥接
              </p>
            </div>
          </div>

          <button
            type="button"
            :disabled="mcp.busy"
            class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md border px-3 text-xs font-semibold transition disabled:cursor-not-allowed disabled:opacity-40"
            :class="
              mcp.status.running
                ? 'border-emerald-600 bg-emerald-600 text-white enabled:hover:bg-emerald-700 dark:border-emerald-500/50 dark:bg-emerald-500/15 dark:text-emerald-300 dark:enabled:hover:border-emerald-400/75 dark:enabled:hover:bg-emerald-500/25'
                : 'border-zinc-900 bg-zinc-900 text-white enabled:hover:bg-zinc-700 dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white'
            "
            @click="mcp.updateSettings({ enabled: !mcp.status.enabled })"
          >
            <Power class="h-3.5 w-3.5" />
            <span>{{ mcp.status.running ? "运行中" : "启动服务" }}</span>
          </button>
        </div>

        <!-- 监听地址与端口 -->
        <div
          class="space-y-2 rounded-md border border-zinc-200 bg-zinc-50/70 p-3 text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
        >
          <div class="flex items-center justify-between gap-2">
            <div class="flex min-w-0 items-center gap-1.5 font-mono-num text-[11px]">
              <span
                class="h-2 w-2 shrink-0 rounded-full"
                :class="
                  mcp.status.running
                    ? 'bg-emerald-500'
                    : mcp.status.last_error
                      ? 'bg-red-500'
                      : 'bg-zinc-400'
                "
              />
              <span class="truncate font-semibold text-zinc-900 dark:text-zinc-100">
                {{ mcp.status.endpoint_url }}
              </span>
            </div>
            <UiButton
              variant="secondary"
              size="xs"
              @click="copyWithFeedback(mcp.status.endpoint_url, ' MCP 地址', 'url')"
            >
              <Check v-if="copiedKey === 'url'" class="h-3 w-3 text-emerald-500" />
              <Copy v-else class="h-3 w-3" />
              <span>{{ copiedKey === "url" ? "已复制" : "复制" }}</span>
            </UiButton>
          </div>

          <div class="flex items-center justify-between gap-2 border-t border-zinc-200/80 pt-2 dark:border-zinc-800">
            <span class="text-[11px] text-zinc-500">本机监听端口 (1024~65535)</span>
            <div class="flex items-center gap-1.5">
              <input
                v-model="draftMcpPort"
                type="text"
                inputmode="numeric"
                class="h-7 w-20 rounded border border-zinc-300 bg-white px-2 text-right font-mono-num text-xs text-zinc-900 focus:border-zinc-900 focus:outline-none dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-100 dark:focus:border-zinc-400"
                @keydown.enter="applyMcpPort"
              />
              <UiButton variant="secondary" size="sm" :disabled="mcp.busy" @click="applyMcpPort">
                <span>应用</span>
              </UiButton>
            </div>
          </div>
        </div>

        <p
          v-if="mcp.status.last_error"
          class="rounded-md border border-red-300 bg-red-50 px-3 py-1.5 text-[11px] text-red-700 dark:border-red-500/40 dark:bg-red-500/10 dark:text-red-400"
        >
          {{ mcp.status.last_error }}
        </p>

        <!-- 权限控制 -->
        <div class="space-y-2 text-xs">
          <div
            class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 dark:border-zinc-800 dark:bg-[#0d0f14]"
          >
            <div class="min-w-0">
              <div class="flex items-center gap-1 font-medium text-zinc-900 dark:text-zinc-100">
                <span>允许 AI 操控上位机</span>
                <HelpTip
                  text="关闭后进入只读诊断模式（AI 仅可查状态/波形/日志，急停与关闭输出始终放行）。"
                />
              </div>
              <div class="mt-0.5 text-[10px] text-zinc-500">
                {{ mcp.status.allow_control ? "完整控制模式（受安全护栏拦截）" : "只读诊断模式（急停放行）" }}
              </div>
            </div>
            <UiSwitch
              :model-value="mcp.status.allow_control"
              :disabled="mcp.busy"
              @toggle="(v) => mcp.updateSettings({ allow_control: v })"
            />
          </div>

          <div
            class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 transition dark:border-zinc-800 dark:bg-[#0d0f14]"
            :class="{ 'opacity-50': !mcp.status.allow_control }"
          >
            <div class="min-w-0">
              <div class="flex items-center gap-1 font-medium text-zinc-900 dark:text-zinc-100">
                <span>允许发送原始 Hex 帧</span>
                <HelpTip
                  variant="warn"
                  text="允许 AI 下发自定义十六进制协议帧，电压/电流原始帧同样受 Rust 安全上限硬锁保护。"
                />
              </div>
              <div class="mt-0.5 text-[10px] text-zinc-500">
                {{ mcp.status.allow_raw_hex ? "已开放底层原始协议帧" : "默认关闭防误发" }}
              </div>
            </div>
            <UiSwitch
              :model-value="mcp.status.allow_raw_hex"
              accent="amber"
              :disabled="mcp.busy || !mcp.status.allow_control"
              @toggle="(v) => mcp.updateSettings({ allow_raw_hex: v })"
            />
          </div>
        </div>
      </div>

      <div
        class="flex items-center justify-between border-t border-zinc-100 pt-3 text-[11px] text-zinc-500 dark:border-zinc-800/80"
      >
        <div class="flex items-center gap-3 font-mono-num">
          <span>请求 {{ mcp.status.total_requests }}</span>
          <span>SSE {{ mcp.status.active_sse_clients }}</span>
        </div>
        <UiButton
          v-if="mcp.status.enabled"
          variant="secondary"
          size="xs"
          @click="hexLog.openTab('mcp')"
        >
          <ScrollText class="h-3 w-3" />
          <span>查看审计日志 ({{ mcp.logs.length }})</span>
        </UiButton>
      </div>
    </UiCard>

    <!-- 右卡：AI 客户端接入配置 -->
    <UiCard class="col-span-7 flex flex-col justify-between gap-3 text-xs">
      <div class="space-y-3">
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
              AI 客户端接入配置
            </h3>
            <p class="mt-0.5 text-[11px] text-zinc-500">
              内置 32 个诊断与控制工具 · 5 个只读资源 · 3 个排查提示词模板
            </p>
          </div>
          <UiSegmented
            :model-value="clientTab"
            :options="CLIENT_TABS"
            size="md"
            @update:model-value="(v) => (clientTab = v as 'http' | 'sse' | 'stdio')"
          />
        </div>

        <Transition name="panel-fade" mode="out-in">
          <div v-if="clientTab === 'http'" key="http" class="space-y-3">
            <p class="text-[11px] text-zinc-500">
              推荐用于 <b>Antigravity / Cursor / VS Code / Windsurf / Cherry Studio / Claude Code</b>：
            </p>
            <div class="relative">
              <pre
                class="overflow-x-auto rounded-md border border-zinc-200 bg-zinc-950 p-3 font-mono-num text-[11px] leading-relaxed text-zinc-100 dark:border-zinc-800"
              >{{ mcp.streamableHttpConfigJson }}</pre>
              <button
                type="button"
                class="absolute top-2 right-2 inline-flex items-center gap-1 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-[10px] text-zinc-200 hover:bg-zinc-800"
                @click="copyWithFeedback(mcp.streamableHttpConfigJson, ' Streamable HTTP 配置', 'http')"
              >
                <Check v-if="copiedKey === 'http'" class="h-3 w-3 text-emerald-400" />
                <Copy v-else class="h-3 w-3" />
                <span>{{ copiedKey === "http" ? "已复制" : "复制 JSON" }}</span>
              </button>
            </div>
            <div
              class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50 px-3 py-2 dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              <div class="flex min-w-0 items-center gap-1.5 font-mono-num text-[11px] text-zinc-700 dark:text-zinc-300">
                <Terminal class="h-3.5 w-3.5 shrink-0 text-zinc-400" />
                <span class="truncate">{{ mcp.claudeCodeCliCmd }}</span>
              </div>
              <UiButton
                variant="secondary"
                size="xs"
                @click="copyWithFeedback(mcp.claudeCodeCliCmd, ' CLI 命令', 'cli')"
              >
                <span>{{ copiedKey === "cli" ? "已复制" : "复制命令" }}</span>
              </UiButton>
            </div>
          </div>

          <div v-else-if="clientTab === 'sse'" key="sse" class="space-y-3">
            <p class="text-[11px] text-zinc-500">
              兼容旧版 HTTP + SSE（<code>/sse</code> + <code>/messages</code>）协议客户端：
            </p>
            <div class="relative">
              <pre
                class="overflow-x-auto rounded-md border border-zinc-200 bg-zinc-950 p-3 font-mono-num text-[11px] leading-relaxed text-zinc-100 dark:border-zinc-800"
              >{{ mcp.sseConfigJson }}</pre>
              <button
                type="button"
                class="absolute top-2 right-2 inline-flex items-center gap-1 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-[10px] text-zinc-200 hover:bg-zinc-800"
                @click="copyWithFeedback(mcp.sseConfigJson, ' SSE 配置', 'sse')"
              >
                <Check v-if="copiedKey === 'sse'" class="h-3 w-3 text-emerald-400" />
                <Copy v-else class="h-3 w-3" />
                <span>{{ copiedKey === "sse" ? "已复制" : "复制 JSON" }}</span>
              </button>
            </div>
          </div>

          <div v-else key="stdio" class="space-y-3">
            <p class="text-[11px] text-zinc-500">
              适用于 <b>Claude Desktop</b> 等仅支持本地 <code>stdio</code> 的客户端，不弹窗直接桥接到当前运行中的上位机：
            </p>
            <div class="relative">
              <pre
                class="overflow-x-auto rounded-md border border-zinc-200 bg-zinc-950 p-3 font-mono-num text-[11px] leading-relaxed text-zinc-100 dark:border-zinc-800"
              >{{ mcp.stdioConfigJson }}</pre>
              <button
                type="button"
                class="absolute top-2 right-2 inline-flex items-center gap-1 rounded border border-zinc-700 bg-zinc-900 px-2 py-1 text-[10px] text-zinc-200 hover:bg-zinc-800"
                @click="copyWithFeedback(mcp.stdioConfigJson, ' Stdio 配置', 'stdio')"
              >
                <Check v-if="copiedKey === 'stdio'" class="h-3 w-3 text-emerald-400" />
                <Copy v-else class="h-3 w-3" />
                <span>{{ copiedKey === "stdio" ? "已复制" : "复制 JSON" }}</span>
              </button>
            </div>
          </div>
        </Transition>
      </div>

      <div
        class="flex items-start gap-2 rounded-md border border-zinc-200/80 bg-zinc-50/70 px-3 py-2 text-[11px] text-zinc-500 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400"
      >
        <ShieldCheck class="mt-0.5 h-3.5 w-3.5 shrink-0 text-emerald-500" />
        <span>
          所有 AI 发起的调压、限流及烧机操作均实时同步到界面并受「保护与同步」中的安全上限硬锁拦截。
        </span>
      </div>
    </UiCard>
  </div>
</template>
