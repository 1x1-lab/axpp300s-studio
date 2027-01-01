import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import tailwindcss from "@tailwindcss/vite";
import vue from "@vitejs/plugin-vue";
import { defineConfig } from "vite";

const host = process.env.TAURI_DEV_HOST;
const lessVarsPath = fileURLToPath(
  new URL("./src/styles/variables.less", import.meta.url)
).replace(/\\/g, "/");

function readJsonFile<T>(relativePath: string): T | null {
  try {
    const filePath = fileURLToPath(new URL(relativePath, import.meta.url));
    return JSON.parse(readFileSync(filePath, "utf8")) as T;
  } catch {
    return null;
  }
}

const pkg = readJsonFile<{ version?: string }>("./package.json");
const tauriConf = readJsonFile<{
  productName?: string;
  version?: string;
  identifier?: string;
}>("./src-tauri/tauri.conf.json");

const appName = tauriConf?.productName ?? "AX PP300S Studio";
const appVersion =
  process.env.APP_DISPLAY_VERSION?.trim() ||
  tauriConf?.version ||
  pkg?.version ||
  "0.1.0";
const appIdentifier = tauriConf?.identifier ?? "com.axpp300s.studio";

export default defineConfig({
  plugins: [vue(), tailwindcss()],
  define: {
    __APP_NAME__: JSON.stringify(appName),
    __APP_VERSION__: JSON.stringify(appVersion),
    __APP_IDENTIFIER__: JSON.stringify(appIdentifier),
  },
  css: {
    preprocessorOptions: {
      less: {
        additionalData: `@import (reference) "${lessVarsPath}";`,
      },
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
