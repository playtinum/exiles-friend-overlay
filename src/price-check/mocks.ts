// Mock states of the Price Check window for UI work in a plain browser
// (spec 0004, "Browser mocks"): price-check.html?mock=<name>, or without a
// name the gallery of all of them. Never used inside Tauri.
import divine from "../../vendor/lazypoe2/src/item/fixtures/currency-divine.txt?raw";
import crossbow from "../../vendor/lazypoe2/src/item/fixtures/rare-crossbow.txt?raw";
import sword from "../../vendor/lazypoe2/src/item/fixtures/magic-sword.txt?raw";
import boots from "../../vendor/lazypoe2/src/item/fixtures/rare-boots.txt?raw";
import gloves from "../../vendor/lazypoe2/src/item/fixtures/rare-gloves.txt?raw";
import helmet from "../../vendor/lazypoe2/src/item/fixtures/unique-helmet.txt?raw";
import type { Api, CheckPayload } from "./api";
import type { CurrencyPrices } from "./currency";

export interface Mock {
  payload: CheckPayload;
  /** What a search answers: Listings found, never (still searching), or an error string. */
  search: { total: number } | "never" | { fail: string };
  /** After the first Listings arrived, untick a row (the "ticks changed" notice). */
  thenUntick?: boolean;
  /** What poe.ninja answers for a Currency-like Item: prices (the default), never, or an error string. */
  prices?: "never" | { fail: string };
}

const stackOf = (name: string, count: number) => `Item Class: Stackable Currency\nRarity: Currency\n${name}\n--------\nStack Size: ${count}/20\n--------\nRight click this item then left click an item to apply it.\n`;

/** One divine orb in exalted orbs, and prices as poe.ninja gave them for the Abyssal Bones on 2026-12-30. */
const DIVINE = 378.7;
const BONES: [string, number, number][] = [
  ["Altered Collarbone", 469.59, 63.79], ["Amanamu's Gaze", 3366.64, 4.12], ["Ancient Collarbone", 931.6, -6.16], ["Ancient Jawbone", 2950.07, 28.1], ["Ancient Rib", 946.75, -41.26],
  ["Gnawed Jawbone", 7.51, -0.15], ["Kurgal's Gaze", 289.78, -73.6], ["Preserved Cranium", 144.51, 40.59], ["Preserved Jawbone", 4.31, -44.34], ["Tecrod's Gaze", 11595.79, 39.81],
  ["Gnawed Collarbone", 10.72, -20.62], ["Gnawed Rib", 14.02, 130.8], ["Preserved Collarbone", 34.17, -83.54], ["Preserved Rib", 6.97, -64.98], ["Ulaman's Gaze", 3351.49, 4.29],
];
/** Made-up essences, enough of them for the cut of a large Price Group. */
const ESSENCE_KINDS = ["the Body", "the Mind", "Enhancement", "Abrasion", "Flames", "Ice", "Electricity", "Ruin", "Battle", "Sorcery", "Haste", "the Infinite", "Seeking", "Insulation", "Thawing", "Grounding", "Alacrity", "Opulence", "Command", "Delirium"];
const ESSENCES: [string, number, number][] = ESSENCE_KINDS.flatMap((kind, i): [string, number, number][] => [
  [`Lesser Essence of ${kind}`, 0.2 + i * 0.05, -3 + i],
  [`Essence of ${kind}`, 1 + i * 0.4, 5 - i],
  [`Greater Essence of ${kind}`, 4 + i * 2.5, i * 2 - 12],
  [`Perfect Essence of ${kind}`, 90 + i * 31, 8 - i * 3],
]);

function mockPrices(league: string, category: string): CurrencyPrices {
  const list = category === "Essences" ? ESSENCES : category === "Abyss" ? BONES : [];
  return { league, category, fetchedAt: Date.now() - 14 * 60_000, cached: true, divine: DIVINE, prices: list.map(([name, exalted, change7d]) => ({ name, exalted, change7d })) };
}

const check = (itemText: string, league = "Standard", listings: 10 | 20 = 10): CheckPayload => ({ itemText, league, listings });

/** A Magic amulet with Spirit, which is searched under two stat ids. */
const AMULET = `Item Class: Amulets
Rarity: Magic
Countess' Stellar Amulet
--------
Item Level: 82
--------
{ Implicit Modifier — Attribute }
+7(5-7) to all Attributes (implicit)
--------
{ Prefix Modifier "Countess'" (Tier: 1) }
+50(47-50) to Spirit
`;

export const MOCKS: Record<string, Mock> = {
  rare: { payload: check(gloves), search: { total: 143 } },
  "rare-craft": { payload: { ...check(gloves), crafting: true }, search: { total: 143 } },
  similar: { payload: { ...check(gloves), firstTicks: "similar" }, search: { total: 143 } },
  "key-stats-boots": { payload: check(boots), search: { total: 88 } },
  "key-stats-weapon": { payload: check(crossbow), search: { total: 61 } },
  "base-empty": { payload: { ...check(sword.replace(/\{ Suffix Modifier[\s\S]*$/, "")), firstTicksMagic: "base" }, search: { total: 12 } },
  "magic-base": { payload: check(sword), search: { total: 24 } },
  "magic-key-stats": { payload: { ...check(sword), firstTicksMagic: "keyStats" }, search: { total: 24 } },
  docked: { payload: { ...check(gloves), position: "panel" }, search: { total: 143 } },
  unique: { payload: check(helmet), search: { total: 37 } },
  searching: { payload: check(gloves), search: "never" },
  "no-listings": { payload: check(gloves), search: { total: 0 } },
  stale: { payload: check(gloves), search: { total: 143 }, thenUntick: true },
  "rate-limited": { payload: check(gloves), search: { fail: "wait:42" } },
  "no-league": { payload: check(gloves, ""), search: { total: 0 } },
  "unknown-base": { payload: check("Item Class: Mystery Things\nRarity: Magic\nQqqq Zzzz of Nothing\n--------\nItem Level: 10\n"), search: { total: 0 } },
  unsupported: { payload: check(stackOf("Mysterious Pebble", 3)), search: { total: 0 } },
  currency: { payload: { ...check(stackOf("Gnawed Jawbone", 1)), currencyPrices: true }, search: { total: 0 } },
  "currency-stack": { payload: { ...check(stackOf("Ancient Rib", 12), "Standard"), currencyPrices: true, position: "panel" }, search: { total: 0 } },
  "currency-large": { payload: { ...check(stackOf("Greater Essence of the Body", 3)), currencyPrices: true }, search: { total: 0 } },
  "currency-loading": { payload: { ...check(stackOf("Gnawed Jawbone", 1)), currencyPrices: true }, search: { total: 0 }, prices: "never" },
  "currency-off": { payload: check(divine), search: { total: 0 } },
  "currency-unlisted": { payload: { ...check(stackOf("Preserved Vertebrae", 2)), currencyPrices: true }, search: { total: 0 } },
  "currency-failed": { payload: { ...check(stackOf("Gnawed Jawbone", 1)), currencyPrices: true }, search: { total: 0 }, prices: { fail: "poe.ninja did not answer." } },
  error: { payload: check(gloves, "Old League"), search: { fail: "The trade site answered 400: Unknown league" } },
  "too-complex": { payload: { ...check(AMULET), firstTicksMagic: "base" }, search: { fail: "The trade site answered 400: Query is too complex. Please reduce the amount of filters used. Logging in will increase this limit." } },
  "not-set-up": { payload: check(gloves), search: { fail: "Trade site requests are not set up in this build." } },
  tall: { payload: check(crossbow, "Standard", 20), search: { total: 412 } },
};

const SELLERS = ["Whisperwind", "Kraityn_the_Second", "ExaltedAndy", "NoLifeRanger", "mapping4ever", "Gwennen", "TujenHaggles", "RogHelper", "DannigDeals", "Zana_Was_Right"];
const MODS = ["+# to maximum Life", "#% increased Evasion and Energy Shield", "+#% to Fire Resistance", "+#% to Cold Resistance", "#% increased Rarity of Items found", "+# to Dexterity"];

/** A Listing as the Trade Site's fetch answers it (only the parts the window reads). */
function listing(id: string, n: number) {
  const prices: [number, string][] = [[1, "exalted"], [2, "exalted"], [5, "exalted"], [8, "exalted"], [15, "exalted"], [30, "exalted"], [1, "divine"], [1.5, "divine"], [3, "divine"], [12, "divine"]];
  const [amount, currency] = prices[Math.min(prices.length - 1, Math.floor(n / 2))];
  const minutes = [2, 14, 55, 180, 420, 1500, 4000, 9000][n % 8];
  return {
    id,
    listing: {
      indexed: new Date(Date.now() - minutes * 60000).toISOString(),
      account: { name: `${SELLERS[n % SELLERS.length]}#${1000 + n * 37}` },
      price: { amount: amount + (n % 2 ? 0 : 0), currency },
    },
    item: {
      name: ["Vortex Grip", "Dire Claw", "Storm Hold", "Ghoul Touch"][n % 4],
      typeLine: "Utility Wraps",
      ilvl: 68 + (n % 14),
      corrupted: n % 7 === 3,
      properties: [{ name: "Evasion Rating", values: [[String(300 + n * 9), 1]] }, { name: "Energy Shield", values: [[String(90 + n * 4), 1]] }],
      implicitMods: [],
      explicitMods: MODS.slice(0, 3 + (n % 4)).map((m, i) => ({ description: m.replace("#", String(12 + ((n * 7 + i * 5) % 60))), mods: [{ tier: `${i < 3 ? "P" : "S"}${1 + ((n + i) % 6)}` }] })),
    },
  };
}

export function mockApi(mock: Mock, log: (text: string) => void = () => {}): Api & { deliver(): void; item?: (p: CheckPayload) => void } {
  const api = {
    item: undefined as ((p: CheckPayload) => void) | undefined,
    async search() {
      log("search");
      if (mock.search === "never") return new Promise<never>(() => {});
      await new Promise((r) => setTimeout(r, 150));
      if ("fail" in mock.search) throw mock.search.fail;
      const total = mock.search.total;
      return { id: "mock-search", total, result: Array.from({ length: Math.min(total, 100) }, (_, i) => `mock${i}`) };
    },
    async fetch(_searchId: string, ids: string[]) {
      log(`fetch ${ids.length}`);
      await new Promise((r) => setTimeout(r, 100));
      return ids.map((id) => listing(id, Number(id.replace("mock", ""))));
    },
    async currencyPrices(league: string, category: string) {
      log(`currency prices ${category}`);
      if (mock.prices === "never") return new Promise<never>(() => {});
      await new Promise((r) => setTimeout(r, 150));
      if (mock.prices) throw mock.prices.fail;
      return mockPrices(league, category);
    },
    async openTradeExchange(league: string, id: string) {
      log(`open trade exchange ${id} (${league})`);
    },
    initial: async () => mock.payload,
    onItem(handler: (p: CheckPayload) => void) {
      api.item = handler;
    },
    onClosed() {},
    async openTradeSite(league: string) {
      log(`open trade site (${league})`);
    },
    reportSize() {},
    focus: () => log("focus"),
    close: () => log("close"),
    openCrafting: async () => log("open crafting"),
    log: (message: string) => log(`log: ${message}`),
    deliver: () => api.item?.(mock.payload),
  };
  return api;
}
