// The seam between Exiles Friend and the Item logic vendored from LazyPoe2
// (ADR 0005): the bundled mod data, and reading Item Text against it. Pages
// import from here, not from vendor/ directly. No DOM and no Tauri calls, so
// the Price Check and the later Crafting Module can both use it.
import bundled from "../../vendor/lazypoe2/src/data/mod-data.json";
import { resolveFrench } from "../../vendor/lazypoe2/src/item/french";
import { parseItem, type ParsedItem } from "../../vendor/lazypoe2/src/item/parser";
import type { ModData } from "../../vendor/lazypoe2/src/item/possible-mods";

export type { ParsedItem, ModData };

type Stamped = ModData & { version: string; generatedAt: string };

/** The mod data built into this version (synced from LazyPoe2, never downloaded at runtime). */
export const modData = bundled as unknown as Stamped;

/** Which game data the mod data was built from, for the Settings window. */
export const modDataVersion = { version: modData.version, date: modData.generatedAt.slice(0, 10) };

/**
 * Parses Item Text copied from the game; `null` if it is not an Item's text.
 * As LazyPoe2's `readItem`: the parser's result resolved against the mod data.
 */
export function readItem(text: string): ParsedItem | null {
  const item = parseItem(text);
  return item && resolveFrench(item, modData);
}
