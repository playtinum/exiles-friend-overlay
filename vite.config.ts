import { closeSync, openSync, readSync } from "node:fs";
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
// The built Siege Planner page (spec 0006, "Network") allows no remote host
// either. Its pictures are blobs, and its tiles set their portrait and grid
// place as inline styles.
const SIEGE_PLANNER_CSP =
  "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self' ipc: http://ipc.localhost; object-src 'none'; base-uri 'none'; form-action 'none'";
const PAGE_CSP: Record<string, string> = { "crafting.html": CRAFTING_CSP, "siege-planner.html": SIEGE_PLANNER_CSP };
const craftingCsp = (): Plugin => ({
  name: "crafting-csp",
  apply: "build",
  transformIndexHtml: {
    order: "post",
    handler: (html, ctx) => {
      const csp = PAGE_CSP[ctx.path.split("/").pop() ?? ""];
      return csp ? html.replace("<head>", `<head>\n    <meta http-equiv="Content-Security-Policy" content="${csp}" />`) : html;
    },
  },
});

// The game data the Crafting Module works from, for the line in Settings:
// read from the head of the bundled mod data, which is too large to load there.
const craftingData = (): { version: string; date: string } => {
  const file = openSync(resolve(import.meta.dirname, "vendor/lazypoe2/src/data/mod-data.json"), "r");
  const head = Buffer.alloc(400);
  readSync(file, head, 0, 400, 0);
  closeSync(file);
  const text = head.toString("utf8");
  return {
    version: /"version":"([^"]+)"/.exec(text)?.[1] ?? "",
    date: /"generatedAt":"(\d{4}-\d{2}-\d{2})/.exec(text)?.[1] ?? "",
  };
};

export default defineConfig({
  plugins: [craftingCsp()],
  define: { __CRAFTING_DATA__: JSON.stringify(craftingData()) },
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
        "siege-planner": resolve(import.meta.dirname, "src/siege-planner.html"),
      },
    },
  },
});
