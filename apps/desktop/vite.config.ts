import tailwindcss from "@tailwindcss/vite";
import react from "@vitejs/plugin-react";
import { defineConfig } from "vitest/config";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  // Keep Rust errors visible when Tauri runs Vite.
  clearScreen: false,
  server: {
    // Must match devUrl in tauri.conf.json.
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    // Windows renders with Edge WebView2, macOS with the system's Safari engine.
    target: process.env.TAURI_ENV_PLATFORM === "darwin" ? "safari16.4" : "chrome111",
  },
  // The limit is for a test that hangs, and not for a computer that is busy.
  test: { environment: "jsdom", testTimeout: 30_000 },
});
