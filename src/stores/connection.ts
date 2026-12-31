import { defineStore } from "pinia";
import { ref } from "vue";
import { audioAlert } from "../services/audioAlert";
import { tauriApi } from "../services/tauriApi";
import type { ConnectionStatus, PortInfo } from "../types/power";

export const COMMON_BAUDS = [115200, 9600, 57600, 38400, 19200];

export const useConnectionStore = defineStore("connection", () => {
  const ports = ref<PortInfo[]>([]);
  const selectedPort = ref<string>("");
  const selectedBaud = ref<number>(115200);
  const probing = ref(false);
  const connecting = ref(false);
  const lastError = ref<string | null>(null);
  const miniHudOpen = ref(false);

  const status = ref<ConnectionStatus>({
    connected: false,
    is_mock: false,
    port_name: null,
    baud_rate: 115200,
    poll_hz: 10,
  });

  async function refreshPorts() {
    lastError.value = null;
    try {
      const list = await tauriApi.listSerialPorts();
      ports.value = list;
      if (!selectedPort.value && list.length > 0) {
        selectedPort.value = list[0].port_name;
      } else if (
        selectedPort.value &&
        list.length > 0 &&
        !list.some((p) => p.port_name === selectedPort.value)
      ) {
        selectedPort.value = list[0].port_name;
      }
    } catch (e) {
      lastError.value = String(e);
    }
  }

  async function probeBaud(): Promise<number | null> {
    if (!selectedPort.value) {
      lastError.value = "请先选择一个串口";
      return null;
    }
    probing.value = true;
    lastError.value = null;
    try {
      const baud = await tauriApi.probePortBaud(selectedPort.value);
      selectedBaud.value = baud;
      audioAlert.playTick();
      return baud;
    } catch (e) {
      lastError.value = String(e);
      return null;
    } finally {
      probing.value = false;
    }
  }

  async function connectSerial() {
    if (!selectedPort.value) {
      lastError.value = "请先选择串口或启用模拟电源";
      return;
    }
    connecting.value = true;
    lastError.value = null;
    try {
      status.value = await tauriApi.connectSerial(selectedPort.value, selectedBaud.value);
      if (status.value.connected) {
        audioAlert.playConnected();
      }
    } catch (e) {
      lastError.value = String(e);
    } finally {
      connecting.value = false;
    }
  }

  async function connectMock() {
    connecting.value = true;
    lastError.value = null;
    try {
      status.value = await tauriApi.connectMock();
      if (status.value.connected) {
        audioAlert.playConnected();
      }
    } catch (e) {
      lastError.value = String(e);
    } finally {
      connecting.value = false;
    }
  }

  async function disconnect() {
    const wasConnected = status.value.connected;
    lastError.value = null;
    try {
      status.value = await tauriApi.disconnectDevice();
      if (wasConnected && !status.value.connected) {
        audioAlert.playDisconnected();
      }
    } catch (e) {
      lastError.value = String(e);
    }
  }

  async function setPollHz(hz: number) {
    try {
      const applied = await tauriApi.setPollRateHz(hz);
      status.value.poll_hz = applied;
    } catch (e) {
      lastError.value = String(e);
    }
  }

  async function toggleMiniHud() {
    try {
      miniHudOpen.value = await tauriApi.toggleMiniHud();
    } catch (e) {
      lastError.value = String(e);
    }
  }

  function applyStatus(next: ConnectionStatus) {
    status.value = next;
    if (next.port_name && !next.is_mock) {
      selectedPort.value = next.port_name;
    }
    if (next.baud_rate) {
      selectedBaud.value = next.baud_rate;
    }
  }

  return {
    ports,
    selectedPort,
    selectedBaud,
    probing,
    connecting,
    lastError,
    miniHudOpen,
    status,
    refreshPorts,
    probeBaud,
    connectSerial,
    connectMock,
    disconnect,
    setPollHz,
    toggleMiniHud,
    applyStatus,
  };
});
