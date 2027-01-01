<script setup lang="ts">
import { useClipboard } from "@vueuse/core";
import { Check, Copy, Cpu, Globe, Info, Keyboard, Scale, ShieldCheck } from "lucide-vue-next";
import { computed, onMounted, ref } from "vue";
import { type AppRuntimeInfo, tauriApi } from "../../services/tauriApi";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { useMcpStore } from "../../stores/mcp";
import { UiButton, UiCard } from "../ui";

const REPO_URL = "https://github.com/1x1-lab/axpp300s-studio";
const REPO_DISPLAY = "github.com/1x1-lab/axpp300s-studio";
const HARDWARE_AUTHOR_NAME = "AxinDIY";
const HARDWARE_AUTHOR_URL = "http://axindiy.com/";
const HARDWARE_AUTHOR_DISPLAY = "http://axindiy.com/";
const LICENSE_NAME = "Apache-2.0";

const conn = useConnectionStore();
const ctrl = useControlStore();
const mcp = useMcpStore();
const { copy: clipboardCopy } = useClipboard({ legacy: true });

const appInfo = ref<AppRuntimeInfo>({
  name: __APP_NAME__,
  version: __APP_VERSION__,
  tauriVersion: null,
  identifier: __APP_IDENTIFIER__,
});

const copiedKey = ref<string | null>(null);

onMounted(async () => {
  appInfo.value = await tauriApi.getAppInfo();
});

const runtimeLabel = computed(() =>
  appInfo.value.tauriVersion
    ? `Tauri v${appInfo.value.tauriVersion} · Vue 3`
    : "浏览器预览模式 · Vue 3"
);

const diagnosticText = computed(() => {
  const linkState = conn.status.connected
    ? conn.status.is_mock
      ? "MOCK-PP300S (仿真)"
      : `${conn.status.port_name} @ ${conn.status.baud_rate}bps`
    : "未连接";
  const mcpState = mcp.status.running
    ? `${mcp.status.endpoint_url} (${mcp.status.allow_control ? "可控制" : "只读"})`
    : "已关闭";

  return [
    `${appInfo.value.name} v${appInfo.value.version}`,
    `运行框架: ${runtimeLabel.value}`,
    `应用标识: ${appInfo.value.identifier}`,
    `设备连接: ${linkState}`,
    `MCP 服务: ${mcpState}`,
    `硬件作者: ${HARDWARE_AUTHOR_NAME} (${HARDWARE_AUTHOR_URL})`,
    `开源协议: ${LICENSE_NAME}`,
    `项目仓库: ${REPO_URL}`,
  ].join("\n");
});

async function copyWithFeedback(text: string, label: string, key: string) {
  try {
    await clipboardCopy(text);
    ctrl.notify(`已复制${label}`, "ok");
    copiedKey.value = key;
    setTimeout(() => {
      if (copiedKey.value === key) copiedKey.value = null;
    }, 1500);
  } catch {
    ctrl.notify("复制失败，请手动复制", "error");
  }
}

const shortcuts = [
  {
    key: "Esc",
    title: "全局急停断电",
    desc: "任意界面下最高优先级切断电源输出，并立即中止正在进行的脉冲 / 缓升烧机任务",
  },
  {
    key: "F11",
    title: "切换全屏显示",
    desc: "快速进入或退出主工作台全屏模式，便于查看高密度多轨遥测波形",
  },
];
</script>

<template>
  <div class="grid grid-cols-12 gap-3">
    <!-- 顶部通栏：应用标识与版本号 -->
    <UiCard class="col-span-12">
      <div class="flex flex-wrap items-center justify-between gap-4">
        <div class="flex min-w-0 items-center gap-3.5">
          <!-- 应用矢量图标 -->
          <div
            class="flex h-12 w-12 shrink-0 items-center justify-center overflow-hidden rounded-xl border border-zinc-200/80 bg-[#0c1526] shadow-xs dark:border-zinc-700/80"
          >
            <svg
              xmlns="http://www.w3.org/2000/svg"
              viewBox="0 0 512 512"
              class="h-11 w-11"
              aria-hidden="true"
            >
              <defs>
                <linearGradient id="about-bg-grad" x1="0%" y1="0%" x2="0%" y2="100%">
                  <stop offset="0%" stop-color="#1a2a48" />
                  <stop offset="100%" stop-color="#0c1526" />
                </linearGradient>
                <linearGradient id="about-ring-grad" x1="0%" y1="0%" x2="100%" y2="100%">
                  <stop offset="0%" stop-color="#22d3ee" />
                  <stop offset="55%" stop-color="#06b6d4" />
                  <stop offset="100%" stop-color="#0891b2" />
                </linearGradient>
                <linearGradient id="about-bolt-grad" x1="25%" y1="0%" x2="75%" y2="100%">
                  <stop offset="0%" stop-color="#fde047" />
                  <stop offset="48%" stop-color="#fbbf24" />
                  <stop offset="100%" stop-color="#f59e0b" />
                </linearGradient>
              </defs>
              <rect
                x="48"
                y="48"
                width="416"
                height="416"
                rx="96"
                fill="url(#about-bg-grad)"
                stroke="url(#about-ring-grad)"
                stroke-width="32"
              />
              <polygon
                points="288,96 144,288 240,288 224,416 368,224 272,224"
                fill="url(#about-bolt-grad)"
              />
            </svg>
          </div>

          <div class="min-w-0">
            <div class="flex flex-wrap items-center gap-2">
              <h2 class="text-sm font-bold tracking-tight text-zinc-950 dark:text-zinc-50">
                {{ appInfo.name }}
              </h2>
              <span
                class="inline-flex items-center rounded border border-zinc-900 bg-zinc-900 px-2 py-0.5 font-mono-num text-[11px] font-semibold text-white dark:border-sky-500/45 dark:bg-sky-500/15 dark:text-sky-300"
              >
                v{{ appInfo.version }}
              </span>
              <span
                class="inline-flex items-center rounded border border-emerald-200 bg-emerald-50 px-1.5 py-0.5 font-mono-num text-[10px] font-medium text-emerald-700 dark:border-emerald-500/35 dark:bg-emerald-500/10 dark:text-emerald-300"
              >
                100% 离线
              </span>
              <span
                class="inline-flex items-center rounded border border-zinc-200 bg-zinc-50 px-1.5 py-0.5 font-mono-num text-[10px] font-medium text-zinc-600 dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-400"
              >
                Built-in MCP
              </span>
              <span
                class="inline-flex items-center rounded border border-zinc-200 bg-zinc-50 px-1.5 py-0.5 font-mono-num text-[10px] font-medium text-zinc-600 dark:border-zinc-700 dark:bg-[#0d0f14] dark:text-zinc-400"
              >
                {{ LICENSE_NAME }}
              </span>
            </div>
            <p class="mt-1 text-xs text-zinc-500 dark:text-zinc-400">
              专为 AX PP300 / PP300S 可编程电源打造的嵌入式短路调试离线桌面上位机
            </p>
          </div>
        </div>

        <UiButton
          variant="secondary"
          size="sm"
          @click="copyWithFeedback(diagnosticText, '版本与环境信息', 'diag')"
        >
          <Check v-if="copiedKey === 'diag'" class="h-3.5 w-3.5 text-emerald-500" />
          <Copy v-else class="h-3.5 w-3.5" />
          <span>{{ copiedKey === "diag" ? "已复制版本信息" : "复制版本信息" }}</span>
        </UiButton>
      </div>
    </UiCard>

    <!-- 左卡：版本与运行环境 -->
    <UiCard class="col-span-6 flex flex-col gap-3">
      <div class="flex items-center gap-2">
        <Info class="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
        <div>
          <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
            版本与运行环境
          </h3>
          <p class="mt-0.5 text-[11px] text-zinc-500">
            当前安装包版本与底层桌面运行框架参数
          </p>
        </div>
      </div>

      <div
        class="divide-y divide-zinc-200/80 rounded-md border border-zinc-200 bg-zinc-50/70 text-xs dark:divide-zinc-800/80 dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div class="flex items-center justify-between gap-3 px-3 py-2.5">
          <span class="text-zinc-500 dark:text-zinc-400">应用版本</span>
          <span class="font-mono-num font-semibold text-zinc-900 dark:text-zinc-100">
            v{{ appInfo.version }}
          </span>
        </div>

        <div class="flex items-center justify-between gap-3 px-3 py-2.5">
          <span class="text-zinc-500 dark:text-zinc-400">运行框架</span>
          <span class="font-mono-num text-[11px] font-medium text-zinc-800 dark:text-zinc-200">
            {{ runtimeLabel }}
          </span>
        </div>

        <div class="flex items-center justify-between gap-3 px-3 py-2.5">
          <span class="text-zinc-500 dark:text-zinc-400">应用标识</span>
          <span class="font-mono-num text-[11px] text-zinc-700 dark:text-zinc-300">
            {{ appInfo.identifier }}
          </span>
        </div>

        <div class="flex items-center justify-between gap-3 px-3 py-2.5">
          <span class="flex items-center gap-1.5 text-zinc-500 dark:text-zinc-400">
            <Cpu class="h-3.5 w-3.5 text-zinc-400" />
            <span>适配电源</span>
          </span>
          <span class="font-mono-num text-[11px] font-medium text-zinc-800 dark:text-zinc-200">
            AX PP300 / AX PP300S
          </span>
        </div>

        <div class="flex items-center justify-between gap-2 px-3 py-2">
          <span class="flex shrink-0 items-center gap-1.5 text-zinc-500 dark:text-zinc-400">
            <Globe class="h-3.5 w-3.5 text-zinc-400" />
            <span>硬件作者</span>
          </span>
          <div class="flex min-w-0 items-center gap-1.5">
            <span
              class="truncate font-mono-num text-[11px] text-zinc-700 dark:text-zinc-300"
              :title="`${HARDWARE_AUTHOR_NAME} · ${HARDWARE_AUTHOR_URL}`"
            >
              {{ HARDWARE_AUTHOR_NAME }} · {{ HARDWARE_AUTHOR_DISPLAY }}
            </span>
            <UiButton
              variant="secondary"
              size="xs"
              @click="copyWithFeedback(HARDWARE_AUTHOR_URL, '硬件作者网站', 'hw-author')"
            >
              <Check v-if="copiedKey === 'hw-author'" class="h-3 w-3 text-emerald-500" />
              <Copy v-else class="h-3 w-3" />
              <span>{{ copiedKey === "hw-author" ? "已复制" : "复制" }}</span>
            </UiButton>
          </div>
        </div>

        <div class="flex items-center justify-between gap-3 px-3 py-2.5">
          <span class="flex items-center gap-1.5 text-zinc-500 dark:text-zinc-400">
            <Scale class="h-3.5 w-3.5 text-zinc-400" />
            <span>开源协议</span>
          </span>
          <span class="font-mono-num text-[11px] font-medium text-zinc-800 dark:text-zinc-200">
            Apache License 2.0 (Copyright 2027 Skyxxl)
          </span>
        </div>

        <div class="flex items-center justify-between gap-2 px-3 py-2">
          <span class="shrink-0 text-zinc-500 dark:text-zinc-400">项目仓库</span>
          <div class="flex min-w-0 items-center gap-1.5">
            <span class="truncate font-mono-num text-[11px] text-zinc-700 dark:text-zinc-300">
              {{ REPO_DISPLAY }}
            </span>
            <UiButton
              variant="secondary"
              size="xs"
              @click="copyWithFeedback(REPO_URL, '仓库地址', 'repo')"
            >
              <Check v-if="copiedKey === 'repo'" class="h-3 w-3 text-emerald-500" />
              <Copy v-else class="h-3 w-3" />
              <span>{{ copiedKey === "repo" ? "已复制" : "复制" }}</span>
            </UiButton>
          </div>
        </div>
      </div>
    </UiCard>

    <!-- 右卡：快捷键与离线安全说明 -->
    <UiCard class="col-span-6 flex flex-col justify-between gap-3">
      <div class="space-y-3">
        <div class="flex items-center gap-2">
          <Keyboard class="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
          <div>
            <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
              常用快捷键
            </h3>
            <p class="mt-0.5 text-[11px] text-zinc-500">
              硬件台面调试高频操作直达键位
            </p>
          </div>
        </div>

        <div class="space-y-2">
          <div
            v-for="item in shortcuts"
            :key="item.key"
            class="flex items-start gap-3 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 dark:border-zinc-800 dark:bg-[#0d0f14]"
          >
            <kbd
              class="mt-0.5 inline-flex min-w-[44px] shrink-0 items-center justify-center rounded border border-zinc-300 bg-white px-2 py-0.5 font-mono-num text-[11px] font-semibold text-zinc-800 shadow-2xs dark:border-zinc-700 dark:bg-[#171b24] dark:text-zinc-200"
            >
              {{ item.key }}
            </kbd>
            <div class="min-w-0">
              <div class="text-xs font-semibold text-zinc-900 dark:text-zinc-100">
                {{ item.title }}
              </div>
              <p class="mt-0.5 text-[11px] leading-relaxed text-zinc-500 dark:text-zinc-400">
                {{ item.desc }}
              </p>
            </div>
          </div>
        </div>
      </div>

      <div
        class="flex items-start gap-2.5 rounded-md border border-emerald-200/80 bg-emerald-50/60 px-3 py-2.5 text-[11px] leading-relaxed text-emerald-900/90 dark:border-emerald-500/30 dark:bg-emerald-500/8 dark:text-emerald-200/90"
      >
        <ShieldCheck class="mt-0.5 h-4 w-4 shrink-0 text-emerald-600 dark:text-emerald-400" />
        <div>
          所有电源参数、预设配置与审计日志均仅保存在本机，无云端遥测与联网依赖；内置 MCP 服务仅监听
          <span class="font-mono-num font-semibold">127.0.0.1</span>
          并受安全护栏硬锁保护。
        </div>
      </div>
    </UiCard>
  </div>
</template>
