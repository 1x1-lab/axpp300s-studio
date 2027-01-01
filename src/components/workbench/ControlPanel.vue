<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { useConnectionStore } from "../../stores/connection";
import { useControlStore } from "../../stores/control";
import { useShortDebugStore } from "../../stores/shortDebug";
import { HelpTip, UiCard } from "../ui";
import HwProtectionAccordion from "./HwProtectionAccordion.vue";
import SetpointCard from "./SetpointCard.vue";

const conn = useConnectionStore();
const ctrl = useControlStore();
const shortStore = useShortDebugStore();

const draftV = ref("3.30");
const draftI = ref("0.30");
const dirtyV = ref(false);
const dirtyI = ref(false);

const V_NUDGES = [-1, -0.1, -0.01, 0.01, 0.1, 1];
const I_NUDGES = [-0.5, -0.1, -0.05, 0.05, 0.1, 0.5];

watch(
  () => ctrl.shadow,
  (s) => {
    if (!dirtyV.value && s.vset_mv !== null) draftV.value = (s.vset_mv / 1000).toFixed(2);
    if (!dirtyI.value && s.iset_ma !== null) draftI.value = (s.iset_ma / 1000).toFixed(2);
  },
  { deep: true, immediate: true }
);

const maxVAllowed = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_voltage_mv / 1000 : 30.0
);
const maxIAllowed = computed(() =>
  shortStore.safety.ceiling_lock_enabled ? shortStore.safety.max_current_ma / 1000 : 10.1
);

watch([maxVAllowed, maxIAllowed], ([mv, mi]) => {
  if (Number(draftV.value) > mv) draftV.value = mv.toFixed(2);
  if (Number(draftI.value) > mi) draftI.value = mi.toFixed(2);
});

async function submitSetpoint(kind: "v" | "i") {
  const isV = kind === "v";
  const draftRef = isV ? draftV : draftI;
  const dirtyRef = isV ? dirtyV : dirtyI;
  const hardMax = isV ? 30 : 10.1;
  const maxAllowed = isV ? maxVAllowed.value : maxIAllowed.value;
  const label = isV ? "电压" : "电流";
  const unit = isV ? "V" : "A";

  const num = Number(draftRef.value);
  if (Number.isNaN(num) || num < 0 || num > hardMax) {
    ctrl.notify(`${label}范围须在 0.00 ~ ${hardMax.toFixed(2)} ${unit}`, "error");
    return;
  }
  if (num > maxAllowed) {
    ctrl.notify(
      `安全${label}天花板已锁定 ≤ ${maxAllowed.toFixed(2)}${unit}，拒绝下发 ${num.toFixed(2)}${unit}！`,
      "error"
    );
    return;
  }
  try {
    if (isV) await ctrl.setVoltageV(num);
    else await ctrl.setCurrentA(num);
    draftRef.value = num.toFixed(2);
    dirtyRef.value = false;
  } catch {
    // 错误已提示
  }
}

async function nudgeSetpoint(kind: "v" | "i", delta: number) {
  const isV = kind === "v";
  const draftRef = isV ? draftV : draftI;
  const dirtyRef = isV ? dirtyV : dirtyI;
  const max = isV ? maxVAllowed.value : maxIAllowed.value;
  const label = isV ? "电压" : "电流";
  const unit = isV ? "V" : "A";

  const rawBase = Number(draftRef.value);
  const base = Number.isFinite(rawBase) ? rawBase : 0;
  const rawNext = Number((base + delta).toFixed(2));
  const next = Number(Math.min(max, Math.max(0, rawNext)).toFixed(2));

  if (Math.abs(next - base) < 1e-9) {
    if (delta > 0) {
      ctrl.notify(
        shortStore.safety.ceiling_lock_enabled
          ? `已达安全${label}上限 ${max.toFixed(2)} ${unit}，无法继续增加`
          : `已达最大${label}量程 ${max.toFixed(2)} ${unit}`,
        "warn"
      );
    } else if (delta < 0) {
      ctrl.notify(`已达最小设定${label} 0.00 ${unit}`, "warn");
    }
    return;
  }

  const hitMax = delta > 0 && rawNext > max + 1e-9;
  draftRef.value = next.toFixed(2);
  dirtyRef.value = false;

  if (conn.status.connected) {
    try {
      if (isV) await ctrl.setVoltageV(next, hitMax);
      else await ctrl.setCurrentA(next, hitMax);
      if (hitMax) {
        ctrl.notify(
          shortStore.safety.ceiling_lock_enabled
            ? `已触及安全${label}上限：已限幅下发 ${next.toFixed(2)} ${unit}`
            : `已触及最大量程：已限幅下发 ${next.toFixed(2)} ${unit}`,
          "warn"
        );
      }
    } catch {
      // 错误已提示
    }
  } else if (hitMax) {
    ctrl.notify(`已限幅至上限 ${next.toFixed(2)} ${unit}`, "warn");
  }
}
</script>

<template>
  <UiCard padding="sm" class="flex flex-col gap-2">
    <!-- 标题栏 -->
    <div class="flex items-center justify-between gap-2">
      <div class="flex items-center gap-1.5">
        <h3 class="text-xs font-semibold tracking-[0.06em] text-zinc-900 uppercase dark:text-zinc-100">
          精准参数设定
        </h3>
        <HelpTip
          text="电压范围 0~30.00V，电流范围 0~10.10A。输入后按 Enter 或点「下发」生效防误触。VSET/ISET/OVP/OCP/DELAY/REV 需电源处于「数字或曲线界面」，OPP/OTP/输出开关全界面有效。"
        />
      </div>
      <span class="font-mono-num text-[10px] tracking-wider text-zinc-400 uppercase">
        DIGITAL / CURVE
      </span>
    </div>

    <SetpointCard
      label="电压"
      code="VSET"
      unit="V"
      :model-value="draftV"
      :dirty="dirtyV"
      :max-allowed="maxVAllowed"
      :ceiling-locked="shortStore.safety.ceiling_lock_enabled"
      :connected="conn.status.connected"
      :busy="ctrl.busy"
      :nudges="V_NUDGES"
      @update:model-value="(v) => (draftV = v)"
      @dirty="dirtyV = true"
      @submit="submitSetpoint('v')"
      @nudge="(d) => nudgeSetpoint('v', d)"
    />

    <SetpointCard
      label="电流"
      code="ISET"
      unit="A"
      :model-value="draftI"
      :dirty="dirtyI"
      :max-allowed="maxIAllowed"
      :ceiling-locked="shortStore.safety.ceiling_lock_enabled"
      :connected="conn.status.connected"
      :busy="ctrl.busy"
      :nudges="I_NUDGES"
      @update:model-value="(v) => (draftI = v)"
      @dirty="dirtyI = true"
      @submit="submitSetpoint('i')"
      @nudge="(d) => nudgeSetpoint('i', d)"
    />

    <HwProtectionAccordion />
  </UiCard>
</template>
