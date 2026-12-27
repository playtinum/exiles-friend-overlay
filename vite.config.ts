import { resolve } from "node:path";
import { defineConfig, type Plugin } from "vite";

// The web UI: one entry page per window kind. Built into `dist`, which the
// Tauri app embeds (`frontendDist`); `npm run dev:web` serves the pages with
// their mock URLs in a plain browser (see the README).
// The built Crafting page allows no remote host (spec 0005, "Network"):
// scripts, styles and images come from the app itself, and requests go to
// the app and to Tauri's own command channel only. Not in the dev server,
// whose hot reload needs more.
const CRAFTING_CSP =
  "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; form-action 'none'";
const craftingCsp = (): Plugin => ({
  name: "crafting-csp",
  apply: "build",
  transformIndexHtml: {
    order: "post",
    handler: (html, ctx) =>
      ctx.path.endsWith("crafting.html") ? html.replace("<head>", `<head>\n    <meta http-equiv="Content-Security-Policy" content="${CRAFTING_CSP}" />`) : html,
  },
});

export default defineConfig({
  plugins: [craftingCsp()],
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
        crafting: resolve(import.meta.dirname, "src/crafting.html"),
      },
    },
  },
});
