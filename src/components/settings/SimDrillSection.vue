<script setup lang="ts">
import { CheckCircle2, PlugZap } from "lucide-vue-next";
import { MOCK_LOAD_SCENARIOS } from "../../constants/mockScenarios";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { useShortDebugStore } from "../../stores/shortDebug";
import { useTelemetryStore } from "../../stores/telemetry";
import { UiCard } from "../ui";

const conn = useConnectionStore();
const ctrl = useControlStore();
const tel = useTelemetryStore();
const shortStore = useShortDebugStore();

async function handleMockConnect() {
  if (conn.status.connected && conn.status.is_mock) {
    await conn.disconnect();
    ctrl.notify("已退出仿真电源模式", "warn");
  } else {
    await conn.connectMock();
    if (conn.lastError) ctrl.notify(conn.lastError, "error");
    else ctrl.notify("仿真电源已在线（默认 0.45Ω 短路场景）", "ok");
  }
}
</script>

<template>
  <div class="flex flex-col gap-3">
    <UiCard class="flex flex-col gap-3">
      <div class="flex items-center justify-between gap-2">
        <div class="flex items-center gap-2">
          <PlugZap
            class="h-4 w-4"
            :class="conn.status.is_mock ? 'text-emerald-500' : 'text-zinc-400'"
          />
          <div>
            <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
              内置物理仿真电源 (MOCK-PP300S)
            </h2>
            <p class="mt-0.5 text-[11px] text-zinc-500">
              无需连接实体硬件即可演练死短路、漏电、脉冲烧机、短路解除自动断电与 MCP 自动化测试
            </p>
          </div>
        </div>

        <button
          type="button"
          :disabled="conn.connecting"
          class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md border px-3.5 text-xs font-semibold transition disabled:cursor-not-allowed disabled:opacity-40"
          :class="
            conn.status.connected && conn.status.is_mock
              ? 'border-emerald-600 bg-emerald-600 text-white enabled:hover:bg-emerald-700 dark:border-emerald-500/50 dark:bg-emerald-500/15 dark:text-emerald-300 dark:enabled:hover:border-emerald-400/75 dark:enabled:hover:bg-emerald-500/25'
              : 'border-zinc-900 bg-zinc-900 text-white enabled:hover:bg-zinc-700 dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white'
          "
          @click="handleMockConnect"
        >
          <PlugZap class="h-3.5 w-3.5" />
          <span>{{ conn.status.is_mock ? "退出模拟电源" : "启动模拟电源" }}</span>
        </button>
      </div>

      <div
        v-if="conn.status.is_mock"
        class="grid grid-cols-4 gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 font-mono-num text-xs dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div>
          <div class="text-[10px] text-zinc-400">VOUT</div>
          <div class="font-semibold text-zinc-900 dark:text-zinc-100">
            {{ tel.voltageV.toFixed(3) }} V
          </div>
        </div>
        <div>
          <div class="text-[10px] text-zinc-400">IOUT</div>
          <div class="font-semibold text-blue-600 dark:text-sky-400">
            {{ tel.currentA.toFixed(3) }} A
          </div>
        </div>
        <div>
          <div class="text-[10px] text-zinc-400">R_EQ</div>
          <div class="font-semibold text-red-600 dark:text-red-400">
            {{ tel.resistanceOhm !== null ? `${tel.resistanceOhm.toFixed(2)} Ω` : "OPEN" }}
          </div>
        </div>
        <div>
          <div class="text-[10px] text-zinc-400">STATE</div>
          <div class="font-semibold text-zinc-900 dark:text-zinc-100">
            {{ tel.outputOn ? `ON · ${tel.mode}` : "STANDBY" }}
          </div>
        </div>
      </div>
    </UiCard>

    <UiCard class="flex flex-col gap-3">
      <div class="flex items-center justify-between">
        <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          仿真板卡负载场景切换
        </h3>
        <span class="text-[11px] text-zinc-400">
          {{ conn.status.is_mock ? "点击即时切换板卡等效阻抗" : "请先启动上方模拟电源" }}
        </span>
      </div>

      <div class="grid grid-cols-5 gap-2">
        <button
          v-for="sc in MOCK_LOAD_SCENARIOS"
          :key="sc.id"
          type="button"
          :disabled="!conn.status.is_mock"
          class="flex flex-col items-start gap-1 rounded-md border border-zinc-200 bg-zinc-50/70 p-2.5 text-left transition enabled:hover:bg-white disabled:opacity-40 dark:border-zinc-800 dark:bg-[#0d0f14] dark:enabled:hover:bg-[#171b24]"
          :class="sc.hoverBorderClass"
          @click="shortStore.setMockProfile(sc.profile)"
        >
          <span class="font-mono-num text-xs font-semibold" :class="sc.accentClass">
            {{ sc.ohmLabel }}
          </span>
          <span class="text-[11px] font-medium text-zinc-800 dark:text-zinc-200">{{ sc.title }}</span>
          <span class="text-[10px] text-zinc-400">{{ sc.subtitle }}</span>
        </button>

        <button
          type="button"
          :disabled="!conn.status.is_mock"
          class="flex flex-col items-start justify-between gap-1 rounded-md border border-emerald-300 bg-emerald-50/80 p-2.5 text-left text-emerald-800 transition enabled:hover:border-emerald-500 enabled:hover:bg-emerald-100/80 disabled:opacity-40 dark:border-emerald-500/40 dark:bg-emerald-500/12 dark:text-emerald-300 dark:enabled:hover:border-emerald-400 dark:enabled:hover:bg-emerald-500/20"
          @click="shortStore.triggerMockShortCleared()"
        >
          <div class="flex items-center gap-1 text-xs font-semibold">
            <CheckCircle2 class="h-3.5 w-3.5" />
            <span>吹掉电容</span>
          </div>
          <span class="text-[10px] text-emerald-700/80 dark:text-emerald-400/80">触发 CC→CV 解除检测</span>
        </button>
      </div>
    </UiCard>
  </div>
</template>
