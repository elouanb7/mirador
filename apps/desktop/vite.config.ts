import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { fileURLToPath } from "node:url";

// The charter (tokens.css, bundle.css) is read straight from docs/charte: one source of truth.
const charter = fileURLToPath(new URL("../../docs/charte", import.meta.url));
// The translations, kept by the core and shared with the Mac app (see src/i18n.ts).
const locales = fileURLToPath(new URL("../../core/locales", import.meta.url));

// The bench's server (scripts/bench), behind this one so that no other site can call it.
const bench = process.env.MIRADOR_BENCH_PORT;

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  // Each run of the bench keeps its own cache: several can run side by side.
  cacheDir: process.env.MIRADOR_BENCH_CACHE,
  resolve: {
    alias: { "@charter": charter, "@locales": locales },
  },
  server: {
    port: Number(process.env.MIRADOR_BENCH_PAGE ?? 1420),
    strictPort: true,
    host: "127.0.0.1",
    fs: { allow: [".", charter, locales] },
    watch: { ignored: ["**/src-tauri/**"] },
    proxy: bench
      ? { "/bench/": { target: `http://127.0.0.1:${bench}`, rewrite: (path) => path.replace("/bench", "") } }
      : undefined,
  },
  envPrefix: ["VITE_", "TAURI_ENV_"],
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    sourcemap: false,
  },
});
