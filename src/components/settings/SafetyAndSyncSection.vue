<script setup lang="ts">
import { ref, watch } from "vue";
import ConnectSyncCard from "./ConnectSyncCard.vue";
import HwGuardCard from "./HwGuardCard.vue";
import SafetyGuardCard from "./SafetyGuardCard.vue";

const emit = defineEmits<{
  (e: "dirty-change", dirty: boolean): void;
}>();

const hwCardRef = ref<InstanceType<typeof HwGuardCard> | null>(null);
const safetyDirty = ref(false);
const hwDirty = ref(false);

watch(
  [safetyDirty, hwDirty],
  ([s, h]) => emit("dirty-change", s || h),
  { immediate: true }
);
</script>

<template>
  <div class="flex flex-col gap-3">
    <div class="grid grid-cols-12 gap-3">
      <SafetyGuardCard
        @dirty-change="(d) => (safetyDirty = d)"
        @hw-guard-synced="hwCardRef?.reloadFromShadow()"
      />
      <HwGuardCard
        ref="hwCardRef"
        @dirty-change="(d) => (hwDirty = d)"
      />
    </div>
    <ConnectSyncCard />
  </div>
</template>
