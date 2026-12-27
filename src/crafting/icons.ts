// The bundled icons (spec 0005, "Bundled icons"): images inside the app,
// looked up by name in the index. The engine's own `icon` URLs (the game's
// image host) are never used, so the page loads nothing from outside.
import { currencyById } from "../../vendor/lazypoe2/src/item/currency";
import type { CraftMethod } from "../../vendor/lazypoe2/src/item/craft-catalogue";
import index from "./icons/index.json";

const urls = import.meta.glob<string>("./icons/*.png", { query: "?url", import: "default", eager: true });
const files = index as Record<string, { file: string }>;

/** The bundled image of a Craft Method, Omen or Material, by its name; none: no icon is shown. */
export function iconOf(name: string): string | undefined {
  const entry = files[name];
  return entry && urls[`./icons/${entry.file}`];
}

/** A method's icon: its own, or for a graded basic orb (`Greater Chaos Orb`) the orb's. */
export function methodIcon(method: CraftMethod): string | undefined {
  const own = iconOf(method.name);
  if (own) return own;
  const { engine } = method;
  return engine.by === "currency" && !["desecrate", "reforge"].includes(engine.currency) ? iconOf(currencyById(engine.currency).name) : undefined;
}
