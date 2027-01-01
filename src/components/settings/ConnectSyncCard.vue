<script setup lang="ts">
import { Upload } from "lucide-vue-next";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { HelpTip, UiButton, UiCard, UiSwitch } from "../ui";

const conn = useConnectionStore();
const ctrl = useControlStore();
</script>

<template>
  <UiCard class="flex flex-col gap-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div class="flex items-center gap-2">
        <Upload class="h-4 w-4 text-zinc-500 dark:text-zinc-400" />
        <div>
          <div class="flex items-center gap-1.5">
            <h2 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
              连接后配置覆盖
            </h2>
            <HelpTip
              text="连接电源成功后自动按「硬件护栏 → 限流 → 电压」顺序将当前软件配置覆盖下发到电源，绝不会自动开启输出开关 (0x08)。"
            />
          </div>
          <p class="mt-0.5 text-[11px] text-zinc-500">
            自动同步硬件护栏与电压/电流设定到电源本机，可自由开关下发前确认弹窗
          </p>
        </div>
      </div>

      <UiButton
        variant="primary"
        size="md"
        :disabled="!conn.status.connected || ctrl.overriding || ctrl.shadowPreviewItems.length === 0"
        @click="ctrl.requestManualShadowOverride()"
      >
        <Upload class="h-3.5 w-3.5" />
        <span>{{ ctrl.overriding ? "下发中..." : "立即覆盖到电源" }}</span>
      </UiButton>
    </div>

    <div class="grid grid-cols-2 gap-3 text-xs">
      <div
        class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div class="min-w-0">
          <div class="font-medium text-zinc-900 dark:text-zinc-100">连接后自动覆盖配置</div>
          <div class="mt-0.5 text-[10px] text-zinc-500">
            {{ ctrl.connectSync.sync_on_connect ? "连接电源后自动触发覆盖下发" : "仅手动点击时下发" }}
          </div>
        </div>
        <UiSwitch
          :model-value="ctrl.connectSync.sync_on_connect"
          @toggle="(v) => ctrl.updateConnectSync({ sync_on_connect: v })"
        />
      </div>

      <div
        class="flex items-center justify-between gap-2 rounded-md border border-zinc-200 bg-zinc-50/70 px-3 py-2.5 dark:border-zinc-800 dark:bg-[#0d0f14]"
      >
        <div class="min-w-0">
          <div class="font-medium text-zinc-900 dark:text-zinc-100">下发前弹窗确认</div>
          <div
            class="mt-0.5 text-[10px]"
            :class="
              ctrl.connectSync.confirm_before_sync
                ? 'text-zinc-500'
                : 'text-amber-600 dark:text-amber-400'
            "
          >
            {{
              ctrl.connectSync.confirm_before_sync
                ? "下发前展示完整参数清单并等待确认（推荐）"
                : "已关闭弹窗，连接后直接覆盖下发"
            }}
          </div>
        </div>
        <UiSwitch
          :model-value="ctrl.connectSync.confirm_before_sync"
          @toggle="(v) => ctrl.updateConnectSync({ confirm_before_sync: v })"
        />
      </div>
    </div>

    <div
      class="grid grid-cols-12 gap-2 rounded-md border border-zinc-200/80 bg-zinc-50/60 px-3 py-2 font-mono-num text-[11px] dark:border-zinc-800 dark:bg-[#0d0f14]"
    >
      <div class="col-span-8 flex flex-wrap items-center gap-1.5">
        <span class="font-sans text-[10px] font-medium text-zinc-400">已存硬件护栏：</span>
        <span v-if="ctrl.hwGuardPreviewItems.length === 0" class="font-sans text-[11px] text-zinc-400">
          未配置
        </span>
        <span
          v-for="item in ctrl.hwGuardPreviewItems"
          :key="item.key"
          class="rounded border border-emerald-200/80 bg-emerald-50/70 px-1.5 py-0.5 text-[10.5px] text-emerald-800 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300"
        >
          {{ item.key.toUpperCase() }} {{ item.valueText }}
        </span>
      </div>
      <div class="col-span-4 flex flex-wrap items-center gap-1.5 border-l border-zinc-200 pl-2.5 dark:border-zinc-800">
        <span class="font-sans text-[10px] font-medium text-zinc-400">输出设定：</span>
        <span v-if="ctrl.setpointPreviewItems.length === 0" class="font-sans text-[11px] text-zinc-400">
          未记录
        </span>
        <span
          v-for="item in ctrl.setpointPreviewItems"
          :key="item.key"
          class="rounded border border-zinc-200 bg-white px-1.5 py-0.5 text-[10.5px] text-zinc-700 dark:border-zinc-700/80 dark:bg-[#14171f] dark:text-zinc-300"
        >
          {{ item.key.toUpperCase() }} {{ item.valueText }}
        </span>
      </div>
    </div>
  </UiCard>
</template>
