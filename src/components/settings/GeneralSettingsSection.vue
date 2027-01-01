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

const audioPreviewButtons: Array<{
  key: string;
  label: string;
  tone: "info" | "warn" | "ok" | "danger";
  hoverTone: "neutral" | "ok" | "danger";
  checkIcon?: boolean;
  play: () => void;
}> = [
  {
    key: "connected",
    label: "试听：串口连接",
    tone: "info",
    hoverTone: "neutral",
    play: () => audioAlert.playConnected(),
  },
  {
    key: "cc",
    label: "试听：进入 CC 限流",
    tone: "warn",
    hoverTone: "neutral",
    play: () => audioAlert.playEnteredCc(),
  },
  {
    key: "cleared",
    label: "试听：短路解除",
    tone: "ok",
    hoverTone: "ok",
    checkIcon: true,
    play: () => audioAlert.playShortCleared(),
  },
  {
    key: "warn",
    label: "试听：异常强告警",
    tone: "danger",
    hoverTone: "danger",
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
          class="rounded border border-line-subtle bg-surface-inset px-2 py-0.5 font-mono-num text-[10px] font-medium text-ink-muted"
        >
          {{ themeStore.label }}
        </span>
      </div>

      <div class="grid grid-cols-3 gap-2">
        <button
          v-for="opt in themeOptions"
          :key="opt.mode"
          type="button"
          :data-active="themeStore.mode === opt.mode || undefined"
          class="choice-card flex flex-col items-start gap-1.5 rounded-md p-3 text-left"
          @click="themeStore.setMode(opt.mode)"
        >
          <div class="flex items-center gap-1.5 text-xs font-semibold">
            <Monitor v-if="opt.mode === 'system'" class="h-3.5 w-3.5 shrink-0" />
            <Sun v-else-if="opt.mode === 'light'" class="h-3.5 w-3.5 shrink-0" />
            <Moon v-else class="h-3.5 w-3.5 shrink-0" />
            <span>{{ opt.label }}</span>
          </div>
          <div class="choice-card-desc text-[10px] leading-snug">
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
          :data-state="tel.muted ? 'muted' : 'active-ok'"
          class="toggle-action-btn inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-xs font-medium"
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
          class="tone-hover-btn inline-flex h-9 items-center justify-center gap-1.5 rounded-md border border-line-subtle bg-surface-subtle px-3 text-xs font-medium text-ink-control transition hover:bg-surface-hover"
          :data-tone="btn.hoverTone"
          @click="btn.play()"
        >
          <CheckCircle2 v-if="btn.checkIcon" class="tone-icon h-3.5 w-3.5" :data-tone="btn.tone" />
          <Volume2 v-else class="tone-icon h-3.5 w-3.5" :data-tone="btn.tone" />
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
          class="rounded border border-line-subtle bg-surface-inset px-2 py-0.5 font-mono-num text-[10px] font-semibold text-ink-control"
        >
          {{ conn.status.poll_hz }} Hz
        </span>
      </div>

      <div class="grid grid-cols-3 gap-2">
        <button
          v-for="opt in pollRateOptions"
          :key="opt.hz"
          type="button"
          :data-active="conn.status.poll_hz === opt.hz || undefined"
          class="choice-card flex flex-col items-start gap-1.5 rounded-md p-3 text-left"
          @click="conn.setPollHz(opt.hz)"
        >
          <div class="flex w-full items-center justify-between gap-2 text-xs font-semibold">
            <span class="font-mono-num">{{ opt.title }}</span>
            <span class="choice-card-badge rounded px-1.5 py-0.5 font-mono-num text-[10px]">
              {{ opt.period }}
            </span>
          </div>
          <div class="choice-card-desc text-[10px] leading-snug">
            {{ opt.desc }}
          </div>
        </button>
      </div>
    </UiCard>
  </div>
</template>
