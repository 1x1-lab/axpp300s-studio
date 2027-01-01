<script setup lang="ts">
import { AlertTriangle, Check, ShieldAlert, ShieldCheck, Sliders, Upload, X } from "lucide-vue-next";
import { computed, ref, watch } from "vue";
import { useConnectionStore } from "../stores/connection";
import { useControlStore, type ShadowPreviewItem } from "../stores/control";
import { useShortDebugStore } from "../stores/shortDebug";
import { useTelemetryStore } from "../stores/telemetry";

const conn = useConnectionStore();
const ctrl = useControlStore();
const shortStore = useShortDebugStore();
const tel = useTelemetryStore();

const includeHwGuard = ref(true);
const includeSetpoints = ref(true);
const skipFutureConfirm = ref(false);

watch(
  () => ctrl.overrideModalOpen,
  (open) => {
    if (open) {
      includeHwGuard.value = ctrl.hwGuardPreviewItems.length > 0;
      includeSetpoints.value = ctrl.setpointPreviewItems.length > 0;
      skipFutureConfirm.value = false;
    }
  }
);

function isBlockedByCeiling(item: ShadowPreviewItem): boolean {
  if (!shortStore.safety.ceiling_lock_enabled) return false;
  if (item.rawMv !== undefined && item.rawMv > shortStore.safety.max_voltage_mv) return true;
  if (item.rawMa !== undefined && item.rawMa > shortStore.safety.max_current_ma) return true;
  return false;
}

const selectedItems = computed(() => {
  const out: ShadowPreviewItem[] = [];
  if (includeHwGuard.value) out.push(...ctrl.hwGuardPreviewItems);
  if (includeSetpoints.value) out.push(...ctrl.setpointPreviewItems);
  return out;
});

const blockedCount = computed(
  () => selectedItems.value.filter((item) => isBlockedByCeiling(item)).length
);

const deviceLabel = computed(() => {
  if (conn.status.is_mock) return "MOCK-PP300S 模拟电源";
  if (conn.status.port_name) {
    return `${conn.status.port_name} (${conn.status.baud_rate} bps)`;
  }
  return "当前电源设备";
});

function handleConfirm() {
  void ctrl.executeShadowOverride(skipFutureConfirm.value, {
    include_hw_guard: includeHwGuard.value,
    include_setpoints: includeSetpoints.value,
  });
}
</script>

<template>
  <Teleport to="body">
    <Transition name="modal-pop">
      <div
        v-if="ctrl.overrideModalOpen"
        class="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-[2px]"
        @click.self="!ctrl.overriding && (ctrl.overrideModalOpen = false)"
      >
        <div
          class="modal-panel flex max-h-[86vh] w-full max-w-[520px] flex-col overflow-hidden rounded-xl border border-zinc-200/90 bg-white bg-clip-padding shadow-2xl dark:border-zinc-700/90 dark:bg-[#111318]"
        >
        <!-- 标题栏 -->
        <div
          class="flex shrink-0 items-center justify-between border-b border-zinc-200 px-4 py-3 dark:border-zinc-800"
        >
          <div class="flex items-center gap-2">
            <Upload class="h-4 w-4 text-zinc-700 dark:text-zinc-200" />
            <div>
              <h3 class="text-sm font-semibold text-zinc-900 dark:text-zinc-100">
                确认将上位机配置覆盖到电源
              </h3>
              <p class="font-mono-num text-[11px] text-zinc-500">
                {{
                  ctrl.overrideTriggerSource === "connect"
                    ? `已连接 ${deviceLabel}，检测到软件内存在已保存配置`
                    : `目标设备：${deviceLabel}`
                }}
              </p>
            </div>
          </div>
          <button
            :disabled="ctrl.overriding"
            class="rounded-md p-1 text-zinc-400 hover:bg-zinc-100 hover:text-zinc-900 disabled:opacity-40 dark:hover:bg-zinc-800 dark:hover:text-zinc-100"
            @click="ctrl.overrideModalOpen = false"
          >
            <X class="h-4 w-4" />
          </button>
        </div>

        <!-- 内容区 -->
        <div class="min-h-0 flex-1 space-y-3 overflow-y-auto p-4 text-xs">
          <!-- 输出开启高风险警告 -->
          <div
            v-if="tel.outputOn"
            class="flex items-start gap-2 rounded-lg border border-red-300 bg-red-50/80 px-3 py-2 text-[11px] leading-relaxed text-red-800 dark:border-red-500/45 dark:bg-red-500/10 dark:text-red-300"
          >
            <ShieldAlert class="mt-0.5 h-4 w-4 shrink-0" />
            <span>
              检测到电源当前处于 <b>输出 ON</b> 状态！覆盖参数将实时改变输出电压/保护阈值，请先确认被测负载安全。
            </span>
          </div>

          <!-- 安全天花板拦截提示 -->
          <div
            v-if="blockedCount > 0"
            class="flex items-start gap-2 rounded-lg border border-amber-300 bg-amber-50/80 px-3 py-2 text-[11px] leading-relaxed text-amber-900 dark:border-amber-500/45 dark:bg-amber-500/10 dark:text-amber-300"
          >
            <AlertTriangle class="mt-0.5 h-4 w-4 shrink-0" />
            <span>
              当前安全天花板已锁定（≤{{ (shortStore.safety.max_voltage_mv / 1000).toFixed(2) }}V / ≤{{
                (shortStore.safety.max_current_ma / 1000).toFixed(2)
              }}A），标红的 {{ blockedCount }} 项参数下发时将被 Rust 后端安全拦截。
            </span>
          </div>

          <!-- 分组 1：硬件护栏与定时（电源本机保护） -->
          <div
            v-if="ctrl.hwGuardPreviewItems.length > 0"
            class="overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-800"
          >
            <label
              class="flex cursor-pointer items-center justify-between border-b border-zinc-100 bg-zinc-50 px-3 py-2 dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              <div class="flex items-center gap-2">
                <input
                  v-model="includeHwGuard"
                  type="checkbox"
                  class="h-3.5 w-3.5 accent-zinc-900 dark:accent-zinc-200"
                />
                <ShieldCheck class="h-3.5 w-3.5 text-emerald-500" />
                <span class="font-semibold text-zinc-900 dark:text-zinc-100">
                  硬件护栏与定时（电源本机保护）
                </span>
              </div>
              <span class="font-mono-num text-[10px] text-zinc-400">
                {{ ctrl.hwGuardPreviewItems.length }} 项 · 优先写入
              </span>
            </label>

            <div
              class="divide-y divide-zinc-100 transition dark:divide-zinc-800/70"
              :class="{ 'opacity-40': !includeHwGuard }"
            >
              <div
                v-for="item in ctrl.hwGuardPreviewItems"
                :key="item.key"
                class="flex items-center justify-between gap-3 px-3 py-1.5"
              >
                <div class="flex items-center gap-2">
                  <span class="font-medium text-zinc-800 dark:text-zinc-200">{{ item.label }}</span>
                  <span
                    class="rounded border border-zinc-200 bg-zinc-50 px-1.5 py-0.5 text-[10px] text-zinc-400 dark:border-zinc-800 dark:bg-[#0d0f14]"
                  >
                    {{ item.scope }}
                  </span>
                </div>
                <span class="font-mono-num font-semibold text-zinc-950 dark:text-zinc-100">
                  {{ item.valueText }}
                </span>
              </div>
            </div>
          </div>

          <!-- 分组 2：电源输出设定 -->
          <div
            v-if="ctrl.setpointPreviewItems.length > 0"
            class="overflow-hidden rounded-lg border border-zinc-200 dark:border-zinc-800"
          >
            <label
              class="flex cursor-pointer items-center justify-between border-b border-zinc-100 bg-zinc-50 px-3 py-2 dark:border-zinc-800 dark:bg-[#0d0f14]"
            >
              <div class="flex items-center gap-2">
                <input
                  v-model="includeSetpoints"
                  type="checkbox"
                  class="h-3.5 w-3.5 accent-zinc-900 dark:accent-zinc-200"
                />
                <Sliders class="h-3.5 w-3.5 text-zinc-500 dark:text-zinc-400" />
                <span class="font-semibold text-zinc-900 dark:text-zinc-100">
                  电源输出设定（限流 → 电压）
                </span>
              </div>
              <span class="font-mono-num text-[10px] text-zinc-400">
                {{ ctrl.setpointPreviewItems.length }} 项 · 不会开启输出
              </span>
            </label>

            <div
              class="divide-y divide-zinc-100 transition dark:divide-zinc-800/70"
              :class="{ 'opacity-40': !includeSetpoints }"
            >
              <div
                v-for="item in ctrl.setpointPreviewItems"
                :key="item.key"
                class="flex items-center justify-between gap-3 px-3 py-1.5"
              >
                <div class="flex items-center gap-2">
                  <span class="font-medium text-zinc-800 dark:text-zinc-200">{{ item.label }}</span>
                  <span
                    class="rounded border border-zinc-200 bg-zinc-50 px-1.5 py-0.5 text-[10px] text-zinc-400 dark:border-zinc-800 dark:bg-[#0d0f14]"
                  >
                    {{ item.scope }}
                  </span>
                </div>
                <div class="flex items-center gap-1.5 font-mono-num">
                  <span
                    v-if="isBlockedByCeiling(item)"
                    class="rounded bg-red-50 px-1.5 py-0.5 text-[10px] font-semibold text-red-600 dark:bg-red-500/15 dark:text-red-400"
                  >
                    超安全上限
                  </span>
                  <span
                    class="font-semibold"
                    :class="
                      isBlockedByCeiling(item)
                        ? 'text-red-600 line-through dark:text-red-400'
                        : 'text-zinc-950 dark:text-zinc-100'
                    "
                  >
                    {{ item.valueText }}
                  </span>
                </div>
              </div>
            </div>
          </div>

          <p class="text-[11px] leading-relaxed text-zinc-500">
            提示：先写硬件保护再写限流与电压；<span class="font-mono-num text-zinc-700 dark:text-zinc-300">OVP/OCP/DELAY/REV/ISET/VSET</span> 需电源处于「数字或曲线界面」，<span class="font-mono-num text-zinc-700 dark:text-zinc-300">OPP/OTP</span> 全界面有效。本操作不会自动打开输出 (0x08)。
          </p>

          <label
            v-if="ctrl.connectSync.confirm_before_sync"
            class="flex cursor-pointer items-center gap-2 text-[11px] text-zinc-600 dark:text-zinc-400"
          >
            <input
              v-model="skipFutureConfirm"
              type="checkbox"
              class="h-3.5 w-3.5 accent-zinc-900 dark:accent-zinc-200"
            />
            <span>下次不再弹窗，直接覆盖下发（随时可在「设置」中重新开启弹窗确认）</span>
          </label>
        </div>

        <!-- 底部按钮 -->
        <div
          class="flex shrink-0 items-center justify-end gap-2 border-t border-zinc-200 bg-zinc-50/70 px-4 py-3 dark:border-zinc-800 dark:bg-[#0d0f14]"
        >
          <button
            :disabled="ctrl.overriding"
            class="h-8 rounded-md border border-zinc-300 bg-white px-3.5 text-xs font-medium text-zinc-700 hover:bg-zinc-100 disabled:opacity-40 dark:border-zinc-700 dark:bg-[#14171f] dark:text-zinc-300 dark:hover:bg-zinc-800"
            @click="ctrl.overrideModalOpen = false"
          >
            暂不下发
          </button>
          <button
            :disabled="ctrl.overriding || !conn.status.connected || selectedItems.length === 0"
            class="inline-flex h-8 items-center gap-1.5 rounded-md px-4 text-xs font-semibold transition disabled:opacity-40"
            :class="
              tel.outputOn
                ? 'bg-red-600 text-white hover:bg-red-700'
                : 'bg-zinc-900 text-white enabled:hover:bg-zinc-700 dark:border dark:border-zinc-500/75 dark:bg-[#283040] dark:text-zinc-50 dark:enabled:hover:border-zinc-400 dark:enabled:hover:bg-[#333d52] dark:enabled:hover:text-white'
            "
            @click="handleConfirm"
          >
            <Check class="h-3.5 w-3.5" />
            <span>
              {{ ctrl.overriding ? "正在下发..." : `确认覆盖 ${selectedItems.length} 项到电源` }}
            </span>
          </button>
        </div>
        </div>
      </div>
    </Transition>
  </Teleport>
</template>
