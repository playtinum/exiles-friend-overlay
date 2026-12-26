import { resolve } from "node:path";
import { defineConfig } from "vite";

// The web UI: one entry page per window kind. Built into `dist`, which the
// Tauri app embeds (`frontendDist`); `npm run dev:web` serves the pages with
// their mock URLs in a plain browser (see the README).
export default defineConfig({
  root: "src",
  // Relative asset URLs, so the built pages work from any folder.
  base: "./",
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  preview: { port: 4173, strictPort: true },
  build: {
    outDir: "../dist",
    emptyOutDir: true,
    target: "es2022",
    rollupOptions: {
      input: {
        index: resolve(import.meta.dirname, "src/index.html"),
        settings: resolve(import.meta.dirname, "src/settings.html"),
        "price-check": resolve(import.meta.dirname, "src/price-check.html"),
      },
    },
  },
});
