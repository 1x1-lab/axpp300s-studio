import { usePreferredDark, useStorage } from "@vueuse/core";
import { defineStore } from "pinia";
import { computed, watch } from "vue";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import type { ThemeMode } from "../types/power";

const STORAGE_KEY = "axpp300s.theme_mode";

function parseThemeMode(raw: unknown): ThemeMode {
  if (raw === "light" || raw === "dark" || raw === "system") return raw;
  return "system";
}

export const useThemeStore = defineStore("theme", () => {
  const mode = useStorage<ThemeMode>(STORAGE_KEY, "system", undefined, {
    serializer: {
      read: (v) => parseThemeMode(v),
      write: (v) => parseThemeMode(v),
    },
  });
  const systemPrefersDark = usePreferredDark();

  const isDark = computed(
    () => mode.value === "dark" || (mode.value === "system" && systemPrefersDark.value)
  );

  const label = computed(() => {
    if (mode.value === "system") {
      return `跟随系统（当前${systemPrefersDark.value ? "深色" : "浅色"}）`;
    }
    return mode.value === "dark" ? "深色模式" : "浅色模式";
  });

  watch(
    isDark,
    (dark) => {
      if (typeof document !== "undefined") {
        const root = document.documentElement;
        root.classList.add("theme-switching");
        root.classList.toggle("dark", dark);
        void root.offsetHeight;
        requestAnimationFrame(() => {
          root.classList.remove("theme-switching");
        });
      }
    },
    { immediate: true }
  );

  function applyModeLocally(next: ThemeMode) {
    mode.value = parseThemeMode(next);
  }

  async function setMode(next: ThemeMode) {
    const valid = parseThemeMode(next);
    mode.value = valid;

    if (isTauriEnv()) {
      try {
        await tauriApi.setThemeMode(valid);
      } catch {
        // 即使写入配置失败也保留前端 localStorage 记忆
      }
    }
  }

  async function cycleMode() {
    const order: ThemeMode[] = ["system", "light", "dark"];
    const next = order[(order.indexOf(mode.value) + 1) % order.length];
    await setMode(next);
  }

  return {
    mode,
    systemPrefersDark,
    isDark,
    label,
    applyModeLocally,
    setMode,
    cycleMode,
  };
});
