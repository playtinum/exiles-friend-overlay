// Currency-like Items in the Price Check (spec 0007, part 3; ADR 0008): which
// poe.ninja category an Item belongs to, and how its prices and its Price
// Group are shown. Pure: the request is the Rust side's (`currency_prices`).
import catalogue from "../../vendor/lazypoe2/src/data/crafting-catalogue.json";
import { TRADE_DATA } from "../../vendor/lazypoe2/src/item/advanced-trade";
import type { ParsedItem } from "../item/item-data";

/** poe.ninja's economy categories, with the name the window shows for each Price Group. */
export const GROUP_NAMES: Record<string, string> = {
  Currency: "Currency",
  Fragments: "Fragments",
  Abyss: "Abyssal Bones",
  UncutGems: "Uncut Gems",
  Essences: "Essences",
  SoulCores: "Soul Cores",
  Idols: "Idols",
  Runes: "Runes",
  Ritual: "Ritual",
  Expedition: "Expedition",
  Delirium: "Delirium",
  Breach: "Breach",
  Verisium: "Verisium",
  Forgemarks: "Forgemarks & Bloodmarks",
};

/**
 * For a name the catalogue doesn't have: the poe.ninja category that holds
 * most of the Trade Site's exchange category. Waystones have none.
 */
const OF_EXCHANGE: Record<string, string> = {
  Currency: "Currency",
  Fragments: "Fragments",
  Forgemarks: "Forgemarks",
  Verisium: "Verisium",
  Runes: "Runes",
  Expedition: "Expedition",
  Vaal: "SoulCores",
  Delirium: "Delirium",
  Breach: "Breach",
  Ritual: "Ritual",
  Abyss: "Abyss",
  Essences: "Essences",
  UncutGems: "UncutGems",
};

const CATALOGUE = new Map((catalogue as { entries: { name: string; category?: string }[] }).entries.map((e) => [e.name, e.category]));
const EXCHANGE = new Map(TRADE_DATA.exchange.flatMap((g) => g.entries.map((e) => [e[1], { id: e[0], group: g.id }] as const)));

/** The poe.ninja category of a name, if it is one this tool asks for. */
export function categoryOf(name: string): string | undefined {
  const known = CATALOGUE.get(name);
  if (known && known in GROUP_NAMES) return known;
  const exchange = EXCHANGE.get(name);
  return exchange ? OF_EXCHANGE[exchange.group] : undefined;
}

/** The Trade Site's exchange id of a name, for the `Trade site` link. */
export const exchangeId = (name: string): string | undefined => EXCHANGE.get(name)?.id;

export interface CurrencyItem {
  name: string;
  /** poe.ninja's category: what is asked for. */
  category: string;
  /** How many are in the copied stack. */
  stack: number;
}

/** The Item as a Currency-like Item, or undefined for equipment, gems and anything without a category. */
export function currencyItem(item: ParsedItem): CurrencyItem | undefined {
  if (item.gem || item.mods.length || ["Magic", "Rare", "Unique"].includes(item.rarity)) return undefined;
  for (const name of [item.name, item.baseType]) {
    const category = name ? categoryOf(name) : undefined;
    if (name && category) return { name, category, stack: Math.max(1, item.stackSize ?? 1) };
  }
  return undefined;
}

export interface Price {
  name: string;
  /** For one piece, in exalted orbs. */
  exalted: number;
  /** The change over the last 7 days, in percent. */
  change7d?: number;
}

/** What `currency_prices` answers. */
export interface CurrencyPrices {
  league: string;
  category: string;
  /** Milliseconds since 1970. */
  fetchedAt: number;
  cached: boolean;
  /** One divine orb in exalted orbs. */
  divine: number;
  prices: Price[];
}

/** A Price Group above this size is cut to the checked Item's kin (spec 0007, decision 4). */
export const GROUP_MAX = 35;
const TIERS = ["Lesser", "Greater", "Perfect"];

/** `Greater Essence of the Body` → tier `Greater`, kind `Essence`, family `Essence of the Body`. */
function kin(name: string): { tier: string; kind: string; family: string } {
  const words = name.split(" ");
  const tier = TIERS.includes(words[0]!) ? words[0]! : "";
  const family = tier ? words.slice(1).join(" ") : name;
  const of = family.indexOf(" of ");
  return { tier, family, kind: of > 0 ? family.slice(0, of) : family.split(" ").at(-1)! };
}

/**
 * The Price Group of a checked name, dearest first: the whole category, or for
 * a large one the Items of the same tier and kind (every Greater Essence) and
 * the other tiers of the same family (the Lesser and Perfect one of it).
 */
export function priceGroup(prices: Price[], checked: string): Price[] {
  let group = prices;
  if (prices.length > GROUP_MAX) {
    const mine = kin(checked);
    group = prices.filter((p) => {
      if (p.name === checked) return true;
      const k = kin(p.name);
      return k.family === mine.family || (k.tier === mine.tier && k.kind === mine.kind);
    });
  }
  return [...group].sort((a, b) => b.exalted - a.exalted || a.name.localeCompare(b.name));
}

const round = (v: number): string => {
  if (v >= 100) return String(Math.round(v));
  if (v >= 10) return String(Math.round(v * 10) / 10);
  if (v >= 1) return String(Math.round(v * 100) / 100);
  return String(Number(v.toPrecision(2)));
};

/** `12 ex` below one divine orb; from there `1.4 div` with the exalted value beside it. */
export function priceText(exalted: number, divine: number): { main: string; small?: string } {
  if (divine > 0 && exalted >= divine) return { main: `${round(exalted / divine)} div`, small: `${round(exalted)} ex` };
  return { main: `${round(exalted)} ex` };
}

export function changeText(change: number): string {
  const whole = Math.round(change);
  return `${whole > 0 ? "+" : whole < 0 ? "−" : ""}${Math.abs(whole)} %`;
}

export function agoText(fetchedAt: number, now: number): string {
  const minutes = Math.max(0, Math.floor((now - fetchedAt) / 60000));
  if (minutes < 1) return "just now";
  return minutes === 1 ? "1 minute ago" : `${minutes} minutes ago`;
}
