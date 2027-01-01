<script setup lang="ts">
import { AlertTriangle, CheckCircle2, Info, ShieldAlert } from "lucide-vue-next";
import { Toaster } from "vue-sonner";
import { useThemeStore } from "../../stores/theme";

const themeStore = useThemeStore();
</script>

<template>
  <Toaster
    class="app-sonner"
    position="bottom-right"
    :theme="themeStore.isDark ? 'dark' : 'light'"
    :offset="{ bottom: 40, right: 16 }"
    :visible-toasts="4"
    :gap="8"
    close-button
    close-button-position="top-right"
  >
    <template #success-icon>
      <CheckCircle2 class="h-4 w-4 text-emerald-500" />
    </template>
    <template #warning-icon>
      <AlertTriangle class="h-4 w-4 text-amber-500" />
    </template>
    <template #error-icon>
      <ShieldAlert class="h-4 w-4 text-red-500" />
    </template>
    <template #info-icon>
      <Info class="h-4 w-4 text-ink-muted" />
    </template>
  </Toaster>
</template>
