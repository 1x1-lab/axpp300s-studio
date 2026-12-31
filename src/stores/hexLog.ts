import { defineStore } from "pinia";
import { ref } from "vue";
import type { HexLogEntry } from "../types/power";

export type DrawerTab = "hex" | "events" | "sim" | "mcp";

const MAX_HEX_LOGS = 250;

export const useHexLogStore = defineStore("hexLog", () => {
  const entries = ref<HexLogEntry[]>([]);
  const filterQueryFrames = ref(true); // 默认折叠高频 0xFF 遥测刷屏，专注查看控制指令与 ACK
  const open = ref(false);
  const activeTab = ref<DrawerTab>("hex");

  function push(entry: HexLogEntry) {
    if (filterQueryFrames.value && entry.direction === "RX" && entry.summary.startsWith("V=")) {
      return;
    }
    entries.value = [entry, ...entries.value].slice(0, MAX_HEX_LOGS);
  }

  function clear() {
    entries.value = [];
  }

  function toggleTab(tab: DrawerTab) {
    if (open.value && activeTab.value === tab) {
      open.value = false;
    } else {
      activeTab.value = tab;
      open.value = true;
    }
  }

  function openTab(tab: DrawerTab) {
    activeTab.value = tab;
    open.value = true;
  }

  return {
    entries,
    filterQueryFrames,
    open,
    activeTab,
    push,
    clear,
    toggleTab,
    openTab,
  };
});
