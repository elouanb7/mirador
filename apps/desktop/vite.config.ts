import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";

// The charter (tokens.css, bundle.css) is read straight from docs/charte: one source of truth.
const charter = fileURLToPath(new URL("../../docs/charte", import.meta.url));
// The translations, kept by the core and shared with the Mac app (see src/i18n.ts).
const locales = fileURLToPath(new URL("../../core/locales", import.meta.url));

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  resolve: {
    alias: { "@charter": charter, "@locales": locales },
  },
  server: {
    port: 1420,
    strictPort: true,
    host: "127.0.0.1",
    fs: { allow: [".", charter, locales] },
    watch: { ignored: ["**/src-tauri/**"] },
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: false,
  },
});
