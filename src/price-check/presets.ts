// The two presets written here (spec 0007, "Part 2"), on top of the Search
// Rows the vendored LazyPoe2 logic gives: `Key stats` and `Base item`. Pure.
// The rules follow Exiled Exchange 2's "pseudo" and "base item" presets
// (read from its source, no code taken); `Similar` and `Exact` stay
// LazyPoe2's own.
import { isFractured, type ParsedItem } from "../../vendor/lazypoe2/src/item/parser";
import {
  DEFAULT_TRADE_OPTIONS,
  presetPicks,
  startRarity,
  startStates,
  type ItemStates,
  type Picks,
  type SearchRarity,
  type TradeRow,
  type TradeRows,
} from "../../vendor/lazypoe2/src/item/trade";

/** The presets of the window; the first two are written here. */
export type Preset = "keyStats" | "base" | "similar" | "exact";

/** The filters a preset sets next to its ticks. */
export interface PresetFilters {
  sameBase: boolean;
  rarity: SearchRarity;
  states: ItemStates;
  /** Lowest item level searched; undefined: any. */
  minItemLevel?: number;
}

export interface PresetResult extends PresetFilters {
  picks: Picks;
}

/** Each ticked value of `Key stats` is searched from this share of the Item's. */
const KEY_STATS_PERCENT = 90;
/** `Base item` searches its Modifiers nearly as rolled. */
const BASE_PERCENT = 98;
/** A Modifier of at most this tier makes a base worth more. */
const BASE_TIER = 2;
/** A unique's rolled line is searched from its value less this share of its roll range. */
const UNIQUE_RANGE_SHARE = 0.1;
/** Physical DPS counts from this share of the total, elemental DPS from this one. */
const PHYSICAL_SHARE = 0.67;
const ELEMENTAL_SHARE = 0.15;
/** `#% increased Movement Speed` as a Modifier (the rows have no total for it). */
const MOVEMENT_SPEED = /\.stat_2250533757$/;
/** The totals that usually decide a price. */
const KEY_TOTAL = /^pseudo\.pseudo_total_(?:life|chaos_resistance|elemental_resistance|fire_resistance|cold_resistance|lightning_resistance)$/;
/** Items whose price is not in key values: they keep LazyPoe2's ticks. */
const NO_KEY_STATS = /Flask|Charm|Tablet|Relic|Waystone|Jewel/i;

const isMod = (r: TradeRow) => r.group === "prefix" || r.group === "suffix";

/** The key of the row for the Item's empty Modifier slots (see [`emptySlotsRow`]). */
export const EMPTY_SLOTS_KEY = "empty-slots";

/**
 * A row for the Modifier slots a Magic or Rare Item still has free, searched
 * with the Trade Site's own count ("# Empty Prefix Modifiers"…): what a base
 * is worth depends on the room left on it. Prefixes when the suffixes are
 * full, suffixes when the prefixes are, otherwise both together. Undefined
 * for an Item that is full, has no Modifier, cannot be changed any more, or
 * whose copy does not say which Modifiers are prefixes.
 */
export function emptySlotsRow(item: ParsedItem): TradeRow | undefined {
  if (item.rarity !== "Magic" && item.rarity !== "Rare") return undefined;
  if (!item.isAdvancedCopy || item.unidentified || item.corrupted || item.mirrored || item.sanctified || /Waystone/i.test(item.itemClass)) return undefined;
  const each = item.rarity === "Magic" ? 1 : /Jewel|Tablet|Relic/i.test(item.itemClass) ? 2 : 3;
  const prefixes = item.mods.filter((m) => m.kind === "prefix").length;
  const suffixes = item.mods.filter((m) => m.kind === "suffix").length;
  const used = prefixes + suffixes;
  if (used === 0 || used >= 2 * each) return undefined;
  const [what, label, free] =
    suffixes >= each ? ["prefix", "Empty Prefix Modifiers", each - prefixes] : prefixes >= each ? ["suffix", "Empty Suffix Modifiers", each - suffixes] : ["affix", "Empty Modifiers", 2 * each - used];
  return { key: EMPTY_SLOTS_KEY, group: "total", label, target: { kind: "stat", id: `pseudo.pseudo_number_of_empty_${what}_mods` }, value: free };
}

/** Item levels above this change nothing for what can roll. */
export function usefulItemLevel(item: ParsedItem): number | undefined {
  if (!item.itemLevel || /Jewel|Tablet|Waystone/i.test(item.itemClass)) return undefined;
  const cap = /Wand|Stave|Staff/i.test(item.itemClass) ? 81 : 82;
  return Math.min(item.itemLevel, cap);
}

/** The filters as a Price Check starts with them (LazyPoe2's defaults). */
export function startFilters(item: ParsedItem): PresetFilters {
  return { sameBase: DEFAULT_TRADE_OPTIONS.sameBase, rarity: startRarity(item, DEFAULT_TRADE_OPTIONS.rarityFilter), states: startStates(), minItemLevel: undefined };
}

/** Not corrupted, not mirrored: an untouched Item is not priced against touched ones. */
function untouched(item: ParsedItem): ItemStates {
  return { ...startStates(), corrupted: item.corrupted ? "any" : "false", mirrored: item.mirrored ? "any" : "false" };
}

/**
 * The Trade Site refuses a search it finds too complex ("Logging in will
 * increase this limit", and this app never logs in). It does not say what
 * counts how much. Seen on 2026-12-30: the empty slots, a row searched under
 * two stat ids and two more rows were refused next to all filters of
 * `Base item`, and accepted without the empty slots. From that size on
 * `Base item` leaves the two least important filters out.
 */
function tooComplex(found: TradeRows, picks: Picks): boolean {
  const rows = found.rows.filter((r) => picks[r.key]?.checked);
  const either = rows.filter((r) => r.target.kind === "stat" && r.target.alts).length;
  return rows.some((r) => r.key === EMPTY_SLOTS_KEY) && either > 0 && rows.length - either - 1 >= 2;
}

/** Every row unticked, each with its minimum at a share of the Item's value. */
const unticked = (found: TradeRows, percent: number): Picks => presetPicks(found, "base", { ...DEFAULT_TRADE_OPTIONS, minPercent: percent });

const tick = (picks: Picks, r: TradeRow) => {
  picks[r.key] = { ...picks[r.key], checked: true };
};

/** `Key stats` gives LazyPoe2's `Similar` for these: nothing on them is a key value. */
export function keyStatsApplies(item: ParsedItem): boolean {
  return (item.rarity === "Magic" || item.rarity === "Rare" || item.rarity === "Unique") && !item.unidentified && !NO_KEY_STATS.test(item.itemClass);
}

/**
 * `Key stats`: for a Magic or Rare Item only the values that usually decide
 * the price are ticked (totals of life and resistances, movement speed,
 * the defences, the DPS that matters), each from 90 % of the Item's value;
 * every Modifier stays visible and unticked. A unique keeps the rolled
 * lines of `Similar`, searched from the value less a tenth of the roll range.
 */
export function keyStats(found: TradeRows, item: ParsedItem): PresetResult {
  const similar = presetPicks(found, "similar", DEFAULT_TRADE_OPTIONS);
  if (!keyStatsApplies(item)) return { picks: similar, ...startFilters(item) };
  if (found.unique) {
    for (const r of found.rows) {
      const pick = similar[r.key];
      if (!pick || r.flag || !r.range || r.range[0] === r.range[1] || pick.min === undefined) continue;
      const [low, high] = r.range;
      const min = Math.max(low, r.value - (high - low) * UNIQUE_RANGE_SHARE);
      similar[r.key] = { ...pick, min: Math.abs(r.value) < 10 ? Math.round(min * 100) / 100 : Math.floor(min) };
    }
    return { picks: similar, ...startFilters(item), states: untouched(item) };
  }

  const picks = unticked(found, KEY_STATS_PERCENT);
  const byKey = new Map(found.rows.map((r) => [r.key, r]));
  const fromMod = (r: TradeRow) => !!r.parts?.some((k) => isMod(byKey.get(k) ?? r));
  const dps = (id: string) => found.rows.find((r) => r.group === "weapon" && r.target.id === id);
  const [total, physical, elemental] = [dps("dps"), dps("pdps"), dps("edps")];
  const all = total?.value ?? (physical?.value ?? 0) + (elemental?.value ?? 0);
  for (const r of found.rows) {
    if (r.group === "defence") tick(picks, r);
    // A total that only a rune fills is the rune's, not the Item's.
    else if (r.group === "total" && KEY_TOTAL.test(r.target.id) && fromMod(r)) tick(picks, r);
    else if (isMod(r) && MOVEMENT_SPEED.test(r.target.id)) tick(picks, r);
  }
  if (all > 0) {
    if (physical && physical.value >= all * PHYSICAL_SHARE) tick(picks, physical);
    if (elemental && elemental.value >= all * ELEMENTAL_SHARE) tick(picks, elemental);
    if (total && elemental && elemental.value > 0) tick(picks, total);
  }
  return { picks, sameBase: false, rarity: "any", states: untouched(item), minItemLevel: undefined };
}

/**
 * `Base item`: is the base itself worth something? The same base type at
 * the Item's level (up to the level that still matters), untouched, with
 * the implicit, the enchantments, the granted skills and only the
 * Modifiers of tier 1 and 2, nearly as rolled, and at least as many empty
 * Modifier slots as the Item has. A Magic Item is compared with Magic ones.
 */
export function baseItem(found: TradeRows, item: ParsedItem): PresetResult {
  const picks = unticked(found, BASE_PERCENT);
  const fractured = item.mods.some(isFractured);
  for (const r of found.rows) {
    if (isMod(r)) {
      // On a fractured Item the fractured Modifier is the base; which one it is, the rows do not say.
      if (!fractured && r.tier !== undefined && r.tier <= BASE_TIER) tick(picks, r);
    } else if (r.group === "implicit") {
      if (!fractured) tick(picks, r);
    } else if (r.group === "enchant" || r.group === "skill" || r.key === EMPTY_SLOTS_KEY) tick(picks, r);
  }
  const light = tooComplex(found, picks);
  return {
    picks,
    sameBase: true,
    rarity: item.rarity === "Magic" ? "magic" : "any",
    states: { ...untouched(item), sanctified: item.sanctified || light ? "any" : "false", fractured_item: fractured || light ? "any" : "false" },
    minItemLevel: usefulItemLevel(item),
  };
}
