// The Listings of one Price Check (spec 0004, "The search"): one search and
// one fetch by themselves, more only on a click; replies for an older Item
// are dropped; a limit or an error is shown, never retried. No DOM: the
// window passes in how to reach the Trade Site and is told when to redraw.
import { instantBuyoutFromSearch } from "../../vendor/lazypoe2/src/item/listing-sale-type";
import { hasListingPrice } from "../../vendor/lazypoe2/src/item/listing-currency-filter";
import { toListing, type Listing } from "../../vendor/lazypoe2/src/item/trade-listing";

export type { Listing };

/** How the window reaches the Trade Site (the Rust commands, or a mock). */
export interface TradeApi {
  search(league: string, query: object): Promise<{ id: string; total: number; result: string[] }>;
  fetch(searchId: string, ids: string[]): Promise<unknown[]>;
}

export type Notice =
  | { kind: "none" }
  | { kind: "no-league" }
  | { kind: "error"; message: string }
  /** A Trade Site limit: no request before `until` (ms, as `Date.now()`). */
  | { kind: "wait"; until: number };

export interface Results {
  searchId: string;
  total: number;
  ids: string[];
  /** How many of `ids` were asked for. */
  fetched: number;
  listings: Listing[];
  /** The query these Listings answer, to tell when the ticks changed since. */
  query: string;
}

const BATCH = 10;

export class PriceSearch {
  results: Results | null = null;
  loading = false;
  notice: Notice = { kind: "none" };
  /** Counts the searches: a newer one makes the replies of older ones obsolete. */
  private generation = 0;

  constructor(
    private api: TradeApi,
    private changed: () => void,
    private now: () => number = Date.now,
  ) {}

  /** The ticks changed since the Listings were searched. */
  stale(query: object): boolean {
    return !!this.results && this.results.query !== JSON.stringify(query);
  }

  /** Seconds left of a limit, 0 when requests may go again. */
  waitSeconds(): number {
    return this.notice.kind === "wait" ? Math.max(0, Math.ceil((this.notice.until - this.now()) / 1000)) : 0;
  }

  /** Drops everything (the window closed, or an Item without a search). */
  clear(): void {
    this.generation++;
    this.results = null;
    this.loading = false;
    this.notice = { kind: "none" };
    this.changed();
  }

  /** One search, then fetches until `wanted` priced Listings are there (10 a request, at most 3). */
  async run(league: string, query: object, wanted: number): Promise<void> {
    const mine = ++this.generation;
    if (!league.trim()) {
      this.results = null;
      this.loading = false;
      this.notice = { kind: "no-league" };
      return this.changed();
    }
    if (this.waitSeconds() > 0) return this.changed();
    this.loading = true;
    this.notice = { kind: "none" };
    this.changed();
    try {
      const found = await this.api.search(league, query);
      if (mine !== this.generation) return;
      this.results = { searchId: found.id, total: found.total, ids: found.result ?? [], fetched: 0, listings: [], query: JSON.stringify(query) };
      for (let batch = 0; batch < 3 && this.results.listings.length < wanted && this.results.fetched < this.results.ids.length; batch++) {
        await this.fetchBatch(mine);
        if (mine !== this.generation || this.notice.kind !== "none") return;
      }
      this.results.listings.splice(wanted);
    } catch (e) {
      if (mine === this.generation) this.fail(e);
    } finally {
      if (mine === this.generation) {
        this.loading = false;
        this.changed();
      }
    }
  }

  /** `Load 10 more`: one more fetch of the same search. */
  async more(): Promise<void> {
    if (!this.results || this.loading || this.waitSeconds() > 0) return;
    const mine = this.generation;
    this.loading = true;
    this.notice = { kind: "none" };
    this.changed();
    await this.fetchBatch(mine);
    if (mine === this.generation) {
      this.loading = false;
      this.changed();
    }
  }

  hasMore(): boolean {
    return !!this.results && this.results.fetched < this.results.ids.length;
  }

  private async fetchBatch(mine: number): Promise<void> {
    const r = this.results;
    if (!r) return;
    const ids = r.ids.slice(r.fetched, r.fetched + BATCH);
    if (!ids.length) return;
    try {
      const raw = await this.api.fetch(r.searchId, ids);
      // Another Item's search started meanwhile: this reply is no longer wanted.
      if (mine !== this.generation || this.results !== r) return;
      r.fetched += ids.length;
      const instant = instantBuyoutFromSearch(r.query);
      // A Listing without a price is left out and not counted as shown.
      r.listings.push(...(Array.isArray(raw) ? raw : []).filter(hasListingPrice).map((x) => toListing(x, instant)));
    } catch (e) {
      if (mine === this.generation) this.fail(e);
    }
  }

  private fail(e: unknown): void {
    const text = typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
    const wait = /^wait:(\d+)$/.exec(text);
    this.notice = wait ? { kind: "wait", until: this.now() + Number(wait[1]) * 1000 } : { kind: "error", message: text };
  }
}
