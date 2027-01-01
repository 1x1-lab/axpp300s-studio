<script setup lang="ts">
import {
  Activity,
  CheckCircle2,
  Monitor,
  Moon,
  Palette,
  Sun,
  Volume2,
  VolumeX,
} from "lucide-vue-next";
import { audioAlert } from "../../services/audioAlert";
import { useConnectionStore } from "../../stores/connection";
import { useTelemetryStore } from "../../stores/telemetry";
import { useThemeStore } from "../../stores/theme";
import type { ThemeMode } from "../../types/power";
import { HelpTip, UiCard } from "../ui";

const conn = useConnectionStore();
const tel = useTelemetryStore();
const themeStore = useThemeStore();

const themeOptions: { mode: ThemeMode; label: string; desc: string }[] = [
  { mode: "system", label: "跟随系统", desc: "自动同步 Windows 深浅模式" },
  { mode: "light", label: "浅色模式", desc: "高对比亮色仪表台" },
  { mode: "dark", label: "深色模式", desc: "暗室/热成像低眩光主题" },
];

const pollRateOptions = [
  { hz: 5, period: "200ms", title: "5 Hz · 低负载", desc: "串口占用最低，适合 9600 低波特率或长时间监控" },
  { hz: 10, period: "100ms", title: "10 Hz · 推荐", desc: "默认均衡档，日常上电调试与曲线刷新流畅稳定" },
  { hz: 20, period: "50ms", title: "20 Hz · 高速", desc: "高密度采样，适合 115200 捕获瞬态冲击与脉冲烧机" },
];

const audioPreviewButtons = [
  {
    key: "connected",
    label: "试听：串口连接",
    iconColor: "text-sky-500",
    hoverClass: "hover:border-zinc-900 hover:text-zinc-950 dark:hover:border-zinc-500 dark:hover:text-zinc-100",
    play: () => audioAlert.playConnected(),
  },
  {
    key: "cc",
    label: "试听：进入 CC 限流",
    iconColor: "text-amber-500",
    hoverClass: "hover:border-zinc-900 hover:text-zinc-950 dark:hover:border-zinc-500 dark:hover:text-zinc-100",
    play: () => audioAlert.playEnteredCc(),
  },
  {
    key: "cleared",
    label: "试听：短路解除",
    iconColor: "text-emerald-500",
    hoverClass: "hover:border-emerald-500 hover:text-emerald-700 dark:hover:border-emerald-400 dark:hover:text-emerald-400",
    checkIcon: true,
    play: () => audioAlert.playShortCleared(),
  },
  {
    key: "warn",
    label: "试听：异常强告警",
    iconColor: "text-red-500",
    hoverClass: "hover:border-red-500 hover:text-red-600 dark:hover:border-red-400 dark:hover:text-red-400",
    play: () => audioAlert.playWarning(),
  },
];
</script>

<template>
  <div class="grid grid-cols-12 gap-3">
    <!-- 左卡：外观与主题 -->
    <UiCard class="col-span-6 flex flex-col gap-3">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Palette class="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
          <div>
            <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
              外观与主题
            </h2>
            <p class="mt-0.5 text-[11px] text-zinc-500">
              自动记忆主题选择，同步切换窗口标题栏与实时波形配色
            </p>
          </div>
        </div>
        <span
          class="rounded border border-zinc-200 bg-zinc-50 px-2 py-0.5 font-mono-num text-[10px] font-medium text-zinc-600 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-400"
        >
          {{ themeStore.label }}
        </span>
      </div>

      <div class="grid grid-cols-3 gap-2">
        <button
          v-for="opt in themeOptions"
          :key="opt.mode"
          type="button"
          class="flex flex-col items-start gap-1.5 rounded-md border p-3 text-left transition"
          :class="
            themeStore.mode === opt.mode
              ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#1e2533] dark:text-zinc-50 dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.07)]'
              : 'border-zinc-200 bg-zinc-50/70 text-zinc-700 hover:border-zinc-400 hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#171b24]'
          "
          @click="themeStore.setMode(opt.mode)"
        >
          <div class="flex items-center gap-1.5 text-xs font-semibold">
            <Monitor v-if="opt.mode === 'system'" class="h-3.5 w-3.5 shrink-0" />
            <Sun v-else-if="opt.mode === 'light'" class="h-3.5 w-3.5 shrink-0" />
            <Moon v-else class="h-3.5 w-3.5 shrink-0" />
            <span>{{ opt.label }}</span>
          </div>
          <div
            class="text-[10px] leading-snug"
            :class="
              themeStore.mode === opt.mode
                ? 'text-zinc-300 dark:text-zinc-400'
                : 'text-zinc-400 dark:text-zinc-500'
            "
          >
            {{ opt.desc }}
          </div>
        </button>
      </div>
    </UiCard>

    <!-- 右卡：声光提示与试听 -->
    <UiCard class="col-span-6 flex flex-col gap-3">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <VolumeX v-if="tel.muted" class="h-4 w-4 text-zinc-400" />
          <Volume2 v-else class="h-4 w-4 text-zinc-600 dark:text-zinc-300" />
          <div>
            <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
              声光提示与试听
            </h2>
            <p class="mt-0.5 text-[11px] text-zinc-500">
              离线 Web Audio 本地合成，不离显微镜即可感知限流与短路解除
            </p>
          </div>
        </div>

        <button
          type="button"
          class="inline-flex h-7 items-center gap-1.5 rounded-md border px-2.5 text-xs font-medium transition"
          :class="
            tel.muted
              ? 'border-zinc-300 bg-zinc-100 text-zinc-500 hover:border-zinc-500 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-400 dark:hover:border-zinc-500 dark:hover:bg-[#1c202a] dark:hover:text-zinc-200'
              : 'border-zinc-900 bg-zinc-900 text-white hover:bg-zinc-700 dark:border-emerald-500/45 dark:bg-emerald-500/15 dark:text-emerald-300 dark:hover:border-emerald-400/70 dark:hover:bg-emerald-500/25'
          "
          @click="tel.toggleMute()"
        >
          <VolumeX v-if="tel.muted" class="h-3.5 w-3.5" />
          <Volume2 v-else class="h-3.5 w-3.5" />
          <span>{{ tel.muted ? "已静音" : "提示音开启" }}</span>
        </button>
      </div>

      <div class="grid grid-cols-2 gap-2">
        <button
          v-for="btn in audioPreviewButtons"
          :key="btn.key"
          type="button"
          class="inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 text-xs font-medium text-zinc-700 transition hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:bg-[#171b24]"
          :class="btn.hoverClass"
          @click="btn.play()"
        >
          <CheckCircle2 v-if="btn.checkIcon" class="h-3.5 w-3.5" :class="btn.iconColor" />
          <Volume2 v-else class="h-3.5 w-3.5" :class="btn.iconColor" />
          <span>{{ btn.label }}</span>
        </button>
      </div>
    </UiCard>

    <!-- 下方通栏：遥测轮询采样频率 (0xFF) -->
    <UiCard class="col-span-12 flex flex-col gap-3">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <Activity class="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
          <div>
            <div class="flex items-center gap-1.5">
              <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
                遥测采样频率 (0xFF)
              </h2>
              <HelpTip
                text="控制上位机定时向电源发送 0xFF 状态查询帧的频率，直接决定实时数显、波形刷新密度与短路解除检测响应速度。"
              />
            </div>
            <p class="mt-0.5 text-[11px] text-zinc-500">
              按所选频率轮询电压、电流、功率、温度与 CV/CC 状态，连接串口后即时生效
            </p>
          </div>
        </div>
        <span
          class="rounded border border-zinc-200 bg-zinc-50 px-2 py-0.5 font-mono-num text-[10px] font-semibold text-zinc-700 dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300"
        >
          {{ conn.status.poll_hz }} Hz
        </span>
      </div>

      <div class="grid grid-cols-3 gap-2">
        <button
          v-for="opt in pollRateOptions"
          :key="opt.hz"
          type="button"
          class="flex flex-col items-start gap-1.5 rounded-md border p-3 text-left transition"
          :class="
            conn.status.poll_hz === opt.hz
              ? 'border-zinc-900 bg-zinc-900 text-white dark:border-zinc-500/80 dark:bg-[#1e2533] dark:text-zinc-50 dark:shadow-[inset_0_1px_0_rgba(255,255,255,0.07)]'
              : 'border-zinc-200 bg-zinc-50/70 text-zinc-700 hover:border-zinc-400 hover:bg-white dark:border-zinc-800 dark:bg-[#0d0f14] dark:text-zinc-300 dark:hover:border-zinc-600 dark:hover:bg-[#171b24]'
          "
          @click="conn.setPollHz(opt.hz)"
        >
          <div class="flex w-full items-center justify-between gap-2 text-xs font-semibold">
            <span class="font-mono-num">{{ opt.title }}</span>
            <span
              class="rounded px-1.5 py-0.5 font-mono-num text-[10px]"
              :class="
                conn.status.poll_hz === opt.hz
                  ? 'bg-white/15 text-zinc-100 dark:bg-zinc-700/80 dark:text-zinc-100'
                  : 'bg-zinc-200/70 text-zinc-500 dark:bg-zinc-800 dark:text-zinc-400'
              "
            >
              {{ opt.period }}
            </span>
          </div>
          <div
            class="text-[10px] leading-snug"
            :class="
              conn.status.poll_hz === opt.hz
                ? 'text-zinc-300 dark:text-zinc-400'
                : 'text-zinc-400 dark:text-zinc-500'
            "
          >
            {{ opt.desc }}
          </div>
        </button>
      </div>
    </UiCard>
  </div>
</template>
