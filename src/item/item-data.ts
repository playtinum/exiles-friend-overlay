// The seam between Exiles Friend and the Item logic vendored from LazyPoe2
// (ADR 0005): the bundled mod data, and reading Item Text against it. Pages
// import from here, not from vendor/ directly. No DOM and no Tauri calls, so
// the Price Check and the Crafting Module both use it.
//
// The data object is the one of vendor/lazypoe2/src/mod-data.ts (written
// here, see its header), which the vendored crafting engine imports itself:
// pages and engine read the same object.
import { modData, readItem } from "../../vendor/lazypoe2/src/mod-data";
import type { ParsedItem } from "../../vendor/lazypoe2/src/item/parser";
import type { ModData } from "../../vendor/lazypoe2/src/item/possible-mods";

export type { ParsedItem, ModData };

/**
 * `modData`: the mod data built into this version (synced from LazyPoe2,
 * never downloaded at runtime). `readItem`: parses Item Text copied from the
 * game, `null` if it is not an Item's text.
 */
export { modData, readItem };

/** Which game data the mod data was built from, for the Settings window. */
export const modDataVersion = { version: modData.version, date: modData.generatedAt.slice(0, 10) };
