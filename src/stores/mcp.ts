import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { isTauriEnv, tauriApi } from "../services/tauriApi";
import type { McpLogEntry, McpServerStatus, McpSettings } from "../types/power";
import { useControlStore } from "./control";

const MAX_LOGS = 200;

export const useMcpStore = defineStore("mcp", () => {
  const status = ref<McpServerStatus>({
    enabled: true,
    running: false,
    port: 19300,
    allow_control: true,
    allow_raw_hex: false,
    endpoint_url: "http://127.0.0.1:19300/mcp",
    sse_url: "http://127.0.0.1:19300/sse",
    health_url: "http://127.0.0.1:19300/health",
    executable_path: "axpp300s-studio.exe",
    active_sse_clients: 0,
    total_requests: 0,
    last_error: null,
  });

  const logs = ref<McpLogEntry[]>([]);
  const busy = ref(false);

  const streamableHttpConfigJson = computed(() =>
    JSON.stringify(
      {
        mcpServers: {
          "axpp300s-studio": {
            url: status.value.endpoint_url,
          },
        },
      },
      null,
      2
    )
  );

  const sseConfigJson = computed(() =>
    JSON.stringify(
      {
        mcpServers: {
          "axpp300s-studio": {
            url: status.value.sse_url,
          },
        },
      },
      null,
      2
    )
  );

  const stdioConfigJson = computed(() =>
    JSON.stringify(
      {
        mcpServers: {
          "axpp300s-studio": {
            command: status.value.executable_path,
            args: ["--mcp-stdio", "--port", String(status.value.port)],
          },
        },
      },
      null,
      2
    )
  );

  const claudeCodeCliCmd = computed(
    () => `claude mcp add --transport http axpp300s-studio ${status.value.endpoint_url}`
  );

  function applyStatus(next: McpServerStatus) {
    status.value = next;
  }

  function pushLog(entry: McpLogEntry) {
    logs.value = [entry, ...logs.value].slice(0, MAX_LOGS);
  }

  async function load() {
    if (!isTauriEnv()) return;
    try {
      const [st, list] = await Promise.all([
        tauriApi.getMcpStatus(),
        tauriApi.getMcpLogs(),
      ]);
      status.value = st;
      logs.value = list;
    } catch {
      // 忽略初始化失败
    }
  }

  async function updateSettings(patch: Partial<McpSettings>) {
    const ctrl = useControlStore();
    const next: McpSettings = {
      enabled: patch.enabled ?? status.value.enabled,
      port: patch.port ?? status.value.port,
      allow_control: patch.allow_control ?? status.value.allow_control,
      allow_raw_hex: patch.allow_raw_hex ?? status.value.allow_raw_hex,
    };
    busy.value = true;
    try {
      status.value = await tauriApi.updateMcpSettings(next);
      ctrl.notify(
        status.value.running
          ? `MCP 服务已就绪 (${status.value.endpoint_url})`
          : "MCP 服务已停止",
        status.value.running ? "ok" : "warn"
      );
    } catch (e) {
      ctrl.notify(String(e), "error");
      // 刷新后端实际状态以保持 UI 同步
      try {
        status.value = await tauriApi.getMcpStatus();
      } catch {
        // ignore
      }
    } finally {
      busy.value = false;
    }
  }

  async function clearLogs() {
    logs.value = [];
    if (isTauriEnv()) {
      try {
        await tauriApi.clearMcpLogs();
      } catch {
        // ignore
      }
    }
  }

  async function copyText(text: string, label: string) {
    const ctrl = useControlStore();
    try {
      await navigator.clipboard.writeText(text);
      ctrl.notify(`已复制${label}`, "ok");
    } catch {
      // 回退 execCommand
      try {
        const ta = document.createElement("textarea");
        ta.value = text;
        ta.style.position = "fixed";
        ta.style.opacity = "0";
        document.body.appendChild(ta);
        ta.select();
        document.execCommand("copy");
        document.body.removeChild(ta);
        ctrl.notify(`已复制${label}`, "ok");
      } catch {
        ctrl.notify("复制失败，请手动在配置向导中复制", "error");
      }
    }
  }

  return {
    status,
    logs,
    busy,
    streamableHttpConfigJson,
    sseConfigJson,
    stdioConfigJson,
    claudeCodeCliCmd,
    applyStatus,
    pushLog,
    load,
    updateSettings,
    clearLogs,
    copyText,
  };
});
