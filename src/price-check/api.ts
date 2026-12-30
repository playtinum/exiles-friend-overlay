// How the Price Check page talks to the Rust side (spec 0004, "Contracts"),
// or to a mock when the page runs in a plain browser.
import type { CurrencyPrices } from "./currency";
import type { TradeApi } from "./search";

/** A new Price Check, as the Rust side sends it. */
export interface CheckPayload {
  itemText: string;
  /** League id as the Trade Site names it; empty: none chosen. */
  league: string;
  listings: 10 | 20;
  /** How the window was placed: in the Panel Slot (as tall as the game) or beside the cursor (as tall as its content). */
  position?: "panel" | "cursor";
  /** The preset a check starts with (Settings): for Rare, Unique and Normal Items, and for Magic ones. */
  firstTicks?: "keyStats" | "similar";
  firstTicksMagic?: "base" | "keyStats" | "similar";
  /** The Crafting Module is on: the `Craft` button is shown. */
  crafting?: boolean;
  /** `Currency prices from poe.ninja` is switched on (spec 0007, part 3). */
  currencyPrices?: boolean;
}

export interface Api extends TradeApi {
  /** The last payload, for a page that loaded after its event. */
  initial(): Promise<CheckPayload | null>;
  onItem(handler: (payload: CheckPayload) => void): void;
  /** The window was hidden: drop the Listings, stop anything running. */
  onClosed(handler: () => void): void;
  openTradeSite(league: string, query: object): Promise<void>;
  /** The prices of one poe.ninja category; from the Rust side's memory when younger than 30 minutes. */
  currencyPrices(league: string, category: string): Promise<CurrencyPrices>;
  /** Opens the Trade Site's exchange for one Item (its exchange id) in the browser. */
  openTradeExchange(league: string, id: string): Promise<void>;
  /** The panel's height in CSS pixels, so the window fits it. */
  reportSize(height: number): void;
  /** A number field was clicked: the window needs the keyboard. */
  focus(): void;
  close(): void;
  /** Opens the Crafting window with this Item and closes this window; nothing is sent to the game. */
  openCrafting(): Promise<void>;
  /** A line for the app's log file. */
  log(message: string): void;
}

interface Tauri {
  core: { invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> };
  event: { listen<T>(event: string, handler: (e: { payload: T }) => void): Promise<unknown> };
}

export const tauri = (window as unknown as { __TAURI__?: Tauri }).__TAURI__;

export function tauriApi(t: Tauri): Api {
  const quiet = (p: Promise<unknown>) => void p.catch(() => {});
  return {
    search: (league, query) => t.core.invoke("trade_search", { league, query }),
    fetch: (searchId, ids) => t.core.invoke("trade_fetch", { searchId, ids }),
    initial: () => t.core.invoke("get_price_check"),
    onItem: (handler) => quiet(t.event.listen<CheckPayload>("price-check://item", (e) => handler(e.payload))),
    onClosed: (handler) => quiet(t.event.listen("price-check://closed", () => handler())),
    openTradeSite: (league, query) => t.core.invoke("open_trade_site", { league, query }),
    currencyPrices: (league, category) => t.core.invoke("currency_prices", { league, category }),
    openTradeExchange: (league, id) => t.core.invoke("open_trade_exchange", { league, id }),
    reportSize: (height) => quiet(t.core.invoke("report_price_check_size", { height })),
    focus: () => quiet(t.core.invoke("focus_price_check")),
    close: () => quiet(t.core.invoke("close_price_check")),
    openCrafting: () => t.core.invoke("open_crafting_from_price_check"),
    log: (message) => quiet(t.core.invoke("log_message", { message })),
  };
}
