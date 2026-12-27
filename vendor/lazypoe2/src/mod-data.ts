// Written for Exiles Friend Overlay, not copied from LazyPoe2 (see ../SOURCE.md):
// upstream's mod-data.ts is the mod data store, with Vue, Tauri events and a
// daily download from GitHub. Only what item/currency.ts and the vendored
// tests import is kept: the bundled data as one object, and `readItem`.
// Exiles Friend never downloads mod data at runtime (ADR 0005).
import bundled from "./data/mod-data.json";
import { resolveFrench } from "./item/french";
import { parseItem, type ParsedItem } from "./item/parser";
import type { ModData } from "./item/possible-mods";

type Stamped = ModData & { schema?: number; version: string; generatedAt: string };

/** The data in use: the copy built into this version. Always the same object. */
export const modData = bundled as unknown as Stamped;

/** Parses copied Item Text against the data in use. */
export function readItem(text: string): ParsedItem | null {
  const item = parseItem(text);
  return item && resolveFrench(item, modData);
}
