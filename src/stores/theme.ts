import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import type { ThemeMode } from "../types/power";

const STORAGE_KEY = "axpp300s.theme_mode";

function parseThemeMode(raw: unknown): ThemeMode {
  if (raw === "light" || raw === "dark" || raw === "system") return raw;
  return "system";
}

function readStoredMode(): ThemeMode {
  try {
    return parseThemeMode(localStorage.getItem(STORAGE_KEY));
  } catch {
    return "system";
  }
}

function writeStoredMode(mode: ThemeMode) {
  try {
    localStorage.setItem(STORAGE_KEY, mode);
  } catch {
    // ignore storage errors
  }
}

function readMediaDark(): boolean {
  if (typeof window === "undefined" || !window.matchMedia) return true;
  return window.matchMedia("(prefers-color-scheme: dark)").matches;
}

export const useThemeStore = defineStore("theme", () => {
  const mode = ref<ThemeMode>(readStoredMode());
  const systemPrefersDark = ref<boolean>(readMediaDark());
  let mediaQuery: MediaQueryList | null = null;
  let mediaListener: ((e: MediaQueryListEvent) => void) | null = null;
  let storageListener: ((e: StorageEvent) => void) | null = null;

  const isDark = computed(() =>
    mode.value === "dark" || (mode.value === "system" && systemPrefersDark.value)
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

  function init() {
    if (typeof window === "undefined") return;
    if (window.matchMedia && !mediaQuery) {
      mediaQuery = window.matchMedia("(prefers-color-scheme: dark)");
      systemPrefersDark.value = mediaQuery.matches;
      mediaListener = (e: MediaQueryListEvent) => {
        systemPrefersDark.value = e.matches;
      };
      mediaQuery.addEventListener("change", mediaListener);
    }
    if (!storageListener) {
      storageListener = (e: StorageEvent) => {
        if (e.key === STORAGE_KEY && e.newValue) {
          applyModeLocally(parseThemeMode(e.newValue));
        }
      };
      window.addEventListener("storage", storageListener);
    }
  }

  function dispose() {
    if (mediaQuery && mediaListener) {
      mediaQuery.removeEventListener("change", mediaListener);
    }
    if (storageListener) {
      window.removeEventListener("storage", storageListener);
    }
    mediaQuery = null;
    mediaListener = null;
    storageListener = null;
  }

  function applyModeLocally(next: ThemeMode) {
    const valid = parseThemeMode(next);
    mode.value = valid;
    writeStoredMode(valid);
    if (valid === "system") {
      systemPrefersDark.value = readMediaDark();
      // 等待 WebView2 恢复系统主题后补采一次，避免跨窗口切回跟随系统时出现旧帧
      requestAnimationFrame(() => {
        systemPrefersDark.value = readMediaDark();
      });
    }
  }

  async function setMode(next: ThemeMode) {
    const valid = parseThemeMode(next);
    mode.value = valid;
    writeStoredMode(valid);

    if (isTauriEnv()) {
      try {
        await tauriApi.setThemeMode(valid);
      } catch {
        // 即使写入配置失败也保留前端 localStorage 记忆
      }
    }

    // 从强制深/浅切回跟随系统时，等 WebView2 恢复 Auto 后同步一次最新系统偏好
    if (valid === "system") {
      systemPrefersDark.value = readMediaDark();
      requestAnimationFrame(() => {
        systemPrefersDark.value = readMediaDark();
      });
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
    init,
    dispose,
    applyModeLocally,
    setMode,
    cycleMode,
  };
});
