// The bundled icons (spec 0005, "Data and vendored code"): the index and the
// folder say the same, and every image is the one that was downloaded.
import { describe, expect, it } from "vitest";
import index from "./icons/index.json";

// Every image of the folder as a data URL, by Vite (as the page will bundle them).
const files = import.meta.glob<string>("./icons/*.png", { query: "?inline", import: "default", eager: true });
const entries = Object.entries(index as Record<string, { file: string; source: string; sha256: string }>);

async function sha256(dataUrl: string): Promise<string> {
  const bytes = Uint8Array.from(atob(dataUrl.slice(dataUrl.indexOf(",") + 1)), (c) => c.charCodeAt(0));
  const hash = await crypto.subtle.digest("SHA-256", bytes);
  return [...new Uint8Array(hash)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

describe("bundled crafting icons", () => {
  it("has every listed file, with its hash", async () => {
    expect(entries.length).toBeGreaterThan(150);
    for (const [name, icon] of entries) {
      const file = files[`./icons/${icon.file}`];
      expect(file, name).toBeTruthy();
      expect(await sha256(file), name).toBe(icon.sha256);
    }
  });

  it("has no file that is not listed", () => {
    const listed = new Set(entries.map(([, icon]) => `./icons/${icon.file}`));
    expect(Object.keys(files).filter((f) => !listed.has(f))).toEqual([]);
  });

  it("only names PNG files of this folder, and image paths without a host", () => {
    for (const [name, icon] of entries) {
      expect(icon.file, name).toMatch(/^[A-Za-z0-9._-]+\.png$/);
      expect(icon.source, name).not.toMatch(/^https?:|\.\./);
    }
  });
});
