// The Price Check's state for one Item (spec 0004): its Search Rows, what is
// ticked and bounded, the filters, and the query that results. Pure: no DOM,
// no Tauri. The rows, presets and query come from the logic vendored from
// LazyPoe2 (ADR 0005); this file only holds what the window adds around them.
// The presets `Key stats` and `Base item` are written here (`presets.ts`,
// spec 0007).
import {
  DEFAULT_TRADE_OPTIONS,
  ITEM_STATES,
  presetPicks,
  tradeQuery,
  tradeRows,
  type ItemStates,
  type Picks,
  type RowGroup,
  type SearchRarity,
  type StateChoice,
  type TradeOptions,
  type TradeRow,
  type TradeRows,
} from "../../vendor/lazypoe2/src/item/trade";
import { modData, readItem, type ParsedItem } from "../item/item-data";
import { baseItem, EMPTY_SLOTS_KEY, emptySlotsRow, keyStats, startFilters, usefulItemLevel, type Preset, type PresetResult } from "./presets";

export { ITEM_STATES, usefulItemLevel };
export type { ItemStates, Picks, Preset, SearchRarity, StateChoice, TradeRow };

/** The preset a Price Check starts with, by the Item's rarity (Settings, spec 0007). */
export interface FirstTicks {
  /** Rare, Unique and Normal Items. */
  rare: "keyStats" | "similar";
  magic: "base" | "keyStats" | "similar";
}
/** LazyPoe2's own first ticks, as in spec 0004. */
export const SIMILAR_FIRST: FirstTicks = { rare: "similar", magic: "similar" };

/** One Price Check: the Item and everything the user can change about its search. */
export interface Check {
  item: ParsedItem;
  found: TradeRows;
  picks: Picks;
  preset: Preset;
  sameBase: boolean;
  rarity: SearchRarity;
  states: ItemStates;
  /** Lowest item level searched; undefined: any. */
  minItemLevel?: number;
}

/** Why an Item gets no search (spec 0004, "Edge cases"). */
export type Refusal = "unsupported" | "unknown-base";

const options = (check: Pick<Check, "sameBase" | "rarity" | "states" | "minItemLevel">): TradeOptions => ({
  ...DEFAULT_TRADE_OPTIONS,
  sameBase: check.sameBase,
  rarity: check.rarity,
  states: check.states,
  minItemLevel: check.minItemLevel,
});

/** The ticks, bounds and filters of a preset for an Item. */
function presetOf(found: TradeRows, item: ParsedItem, preset: Preset): PresetResult {
  if (preset === "keyStats") return keyStats(found, item);
  // A unique is found by its name: it has no base to price.
  if (preset === "base" && !found.unique) return baseItem(found, item);
  const start = startFilters(item);
  return { picks: presetPicks(found, preset, options(start)), ...start };
}

/** Stackable Items and gems have no search. Currency-like ones get their own view (`currency.ts`), the rest a notice. */
export function isSupported(item: ParsedItem): boolean {
  return !item.gem && item.stackSize === undefined && !["Currency", "Gem"].includes(item.rarity);
}

/** Reads Item Text into a new Check with its first preset; `null` if it is not an Item's text. */
export function newCheck(itemText: string, first: FirstTicks = SIMILAR_FIRST): Check | null {
  const item = readItem(itemText);
  if (!item) return null;
  const found = tradeRows(item, modData);
  // The empty Modifier slots, as a row of the window's own after the totals (spec 0007).
  const empty = found.unique ? undefined : emptySlotsRow(item);
  if (empty) {
    let at = 0;
    found.rows.forEach((r, i) => {
      if (r.group === "total" || r.group === "defence" || r.group === "weapon") at = i + 1;
    });
    found.rows.splice(at, 0, empty);
  }
  const preset: Preset = item.rarity === "Magic" ? first.magic : first.rare;
  return { item, found, preset, ...presetOf(found, item, preset) };
}

export function refusal(check: Check): Refusal | null {
  if (!isSupported(check.item)) return "unsupported";
  return check.found.searchable ? null : "unknown-base";
}

const GROUPS: { id: RowGroup; title: string }[] = [
  { id: "weapon", title: "Weapon" },
  { id: "defence", title: "Defences" },
  { id: "total", title: "Totals" },
  { id: "socket", title: "Sockets" },
  { id: "implicit", title: "Implicit" },
  { id: "prefix", title: "Prefixes" },
  { id: "suffix", title: "Suffixes" },
  { id: "unique", title: "Modifiers" },
  { id: "enchant", title: "Enchantments" },
  { id: "skill", title: "Granted skills" },
  { id: "rune", title: "Runes" },
];

/** The Search Rows under their headings, in the window's order; empty groups left out. */
export function groupsOf(check: Check): { id: RowGroup; title: string; rows: TradeRow[] }[] {
  return GROUPS.map((g) => ({ ...g, rows: check.found.rows.filter((r) => r.group === g.id) })).filter((g) => g.rows.length);
}

/** A total, a defence, a DPS or a socket count shows its value; a modifier line already has it. */
export const isComputed = (r: TradeRow) => r.group === "weapon" || r.group === "defence" || r.group === "total" || r.group === "socket";

/** "37(33-38)% increased …" → "37% increased …": the roll range is the slider's business. */
export function rowLabel(r: TradeRow): string {
  const text = r.label.replace(/\(\s*[+-]?\d+(?:[.,]\d+)?\s*-\s*[+-]?\d+(?:[.,]\d+)?\s*\)/g, "");
  if (!isComputed(r)) return text;
  const value = Number.isInteger(r.value) ? String(r.value) : r.value.toFixed(1);
  return `${text}: ${value}${r.note ? ` (${r.note})` : ""}`;
}

/** A modifier's tier; for a total, a defence or a DPS, the tiers of the modifiers in it (best first). */
export function tiersOf(check: Check, r: TradeRow): number[] {
  if (r.tier) return [r.tier];
  const tiers = (r.parts ?? []).map((k) => check.found.rows.find((x) => x.key === k)?.tier).filter((t): t is number => !!t);
  return [...new Set(tiers)].sort((a, b) => a - b);
}

/** Slider bounds: the tier's roll range, or half the value up to the value. `null`: no slider. */
export function bounds(check: Check, r: TradeRow): [number, number] | null {
  // A negative roll with its range ("-13(-15--10)%"): a slider too; a "reduced" line or a flag: none.
  if (r.flag || (r.value <= 0 && !(r.negative && r.range))) return null;
  const min = check.picks[r.key]?.min ?? r.value;
  if (r.range) return [Math.min(r.range[0], r.value, min), Math.max(r.range[1], r.value)];
  return [Math.min(Math.floor(r.value / 2), min), Math.ceil(r.value)];
}

export const step = (r: TradeRow) => (r.group === "socket" ? 1 : Math.abs(r.value) < 10 ? 0.1 : 1);

/** A preset replaces every tick and bound, and sets the filters that belong to it. */
export function applyPreset(check: Check, preset: Preset): void {
  Object.assign(check, presetOf(check.found, check.item, preset), { preset });
}

export function toggle(check: Check, r: TradeRow): void {
  const p = check.picks[r.key] ?? { checked: false };
  check.picks[r.key] = { ...p, checked: !p.checked };
}

/** Ticks or unticks every row at once, values kept. */
export function tickAll(check: Check, on: boolean): void {
  for (const r of check.found.rows) check.picks[r.key] = { ...check.picks[r.key], checked: on };
}

/** The lowest or highest value searched (empty: no bound). Giving one ticks the row. */
export function setBound(check: Check, r: TradeRow, bound: "min" | "max", raw: string): void {
  const n = raw.trim() === "" ? undefined : Number(raw.trim().replace(",", "."));
  check.picks[r.key] = { ...check.picks[r.key], [bound]: n !== undefined && Number.isFinite(n) ? n : undefined, checked: true };
}

export const tickedCount = (check: Check) => check.found.rows.filter((r) => check.picks[r.key]?.checked).length;

/** The Trade Site's answer to a search with more filters than it allows without a login. */
export const isTooComplex = (message: string) => /query is too complex/i.test(message);

/** What can go from a search the Trade Site found too complex, the least important first. */
function lighterStep(check: Check): { label: string; apply: () => void } | null {
  const side = (["sanctified", "fractured_item"] as const).filter((id) => check.states[id] !== "any");
  if (side.length) {
    const names = side.map((id) => ITEM_STATES.find((s) => s.id === id)?.label ?? id);
    return { label: names.join(" and "), apply: () => (check.states = { ...check.states, ...Object.fromEntries(side.map((id) => [id, "any"])) }) };
  }
  const on = check.found.rows.filter((r) => check.picks[r.key]?.checked);
  // The last row left is the search itself.
  if (on.length < 2) return null;
  const row = on.find((r) => r.key === EMPTY_SLOTS_KEY) ?? on.filter((r) => r.target.kind === "stat" && r.target.alts).pop() ?? on[on.length - 1];
  return { label: rowLabel(row), apply: () => toggle(check, row) };
}

/** The name of what [`makeLighter`] would drop; undefined: nothing is left to drop. */
export const lighterLabel = (check: Check): string | undefined => lighterStep(check)?.label;

/** Drops one filter or row from the search. */
export function makeLighter(check: Check): void {
  lighterStep(check)?.apply();
}

/** The Trade Site search as ticked now. */
export function queryOf(check: Check): object {
  return tradeQuery(check.found, check.picks, options(check), check.item);
}

/** The search for `Trade site ↗`: every row is on the page with its bounds,
 *  but only the ticked ones are switched on, so the rest can be ticked there.
 *  Unticked defence and weapon rows are left out: the site has them as plain
 *  number fields, which cannot be switched off. */
export function siteQueryOf(check: Check): object {
  const all: Picks = {};
  for (const r of check.found.rows) all[r.key] = { ...check.picks[r.key], checked: true };
  const full = structuredClone(tradeQuery(check.found, all, options(check), check.item)) as {
    query: {
      stats?: { filters: { disabled: boolean }[]; disabled?: boolean }[];
      filters?: { equipment_filters?: { filters: Record<string, unknown> } };
    };
  };
  const stats = full.query.stats;
  if (!stats?.length) return full;
  let single = 0;
  let group = 1;
  for (const r of check.found.rows) {
    const off = !check.picks[r.key]?.checked;
    if (r.target.kind === "equipment") {
      const equipment = full.query.filters?.equipment_filters;
      if (off && equipment) {
        delete equipment.filters[r.target.id];
        if (!Object.keys(equipment.filters).length) delete full.query.filters!.equipment_filters;
      }
    } else if (r.target.alts) {
      const g = stats[group++];
      if (off && g) g.disabled = true;
    } else {
      const f = stats[0].filters[single++];
      if (off && f) f.disabled = true;
    }
  }
  return full;
}

// --- Listings ----------------------------------------------------------------------------------

const CURRENCIES: Record<string, string> = {
  exalted: "Exalted",
  divine: "Divine",
  chaos: "Chaos",
  regal: "Regal",
  vaal: "Vaal",
  alch: "Alchemy",
  aug: "Augmentation",
  transmute: "Transmutation",
  annul: "Annulment",
  mirror: "Mirror",
  chance: "Chance",
};

/** The Trade Site's currency id as a short name; an unknown id is shown as it is. */
export const currencyName = (id: string) => CURRENCIES[id] ?? id;

export function priceLabel(amount: number | undefined, currency: string): string {
  if (amount === undefined) return "no price";
  const n = Number.isInteger(amount) ? String(amount) : String(Math.round(amount * 100) / 100);
  return `${n} ${currencyName(currency)}`;
}

/** How long ago a Listing was indexed: `now`, `12 min`, `3 h`, `5 d`. */
export function ageLabel(iso: string, now: number): string {
  const then = Date.parse(iso);
  if (!Number.isFinite(then)) return "";
  const minutes = Math.max(0, Math.floor((now - then) / 60000));
  if (minutes < 1) return "now";
  if (minutes < 60) return `${minutes} min`;
  if (minutes < 48 * 60) return `${Math.floor(minutes / 60)} h`;
  return `${Math.floor(minutes / 1440)} d`;
}
