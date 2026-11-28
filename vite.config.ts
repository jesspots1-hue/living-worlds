import { resolve } from "node:path";
import { defineConfig } from "vitest/config";

// Two pages: the wallpaper (one instance per monitor) and the control panel.
export default defineConfig({
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: {
    target: "es2022",
    rollupOptions: {
      input: {
        wallpaper: resolve(import.meta.dirname, "wallpaper.html"),
        panel: resolve(import.meta.dirname, "panel.html"),
      },
    },
  },
  test: {
    include: ["src/**/*.test.ts"],
    environment: "node",
  },
});
