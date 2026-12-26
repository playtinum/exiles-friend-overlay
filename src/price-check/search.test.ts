import { describe, expect, it } from "vitest";
import { PriceSearch, type TradeApi } from "./search";

const listing = (id: string, amount?: number) => ({
  id,
  listing: { indexed: "2026-12-24T10:00:00Z", account: { name: "Seller#1234" }, ...(amount ? { price: { amount, currency: "exalted" } } : {}) },
  item: { ilvl: 80, typeLine: "Utility Wraps" },
});

function fakeApi(total: number, opts: { unpriced?: number[]; fail?: string } = {}) {
  const calls = { search: 0, fetch: [] as string[][] };
  const ids = Array.from({ length: total }, (_, i) => `id${i}`);
  const api: TradeApi = {
    async search() {
      calls.search++;
      if (opts.fail) throw opts.fail;
      return { id: "search1", total, result: ids.slice(0, 100) };
    },
    async fetch(_searchId, wanted) {
      calls.fetch.push(wanted);
      return wanted.map((id) => listing(id, opts.unpriced?.includes(Number(id.slice(2))) ? undefined : Number(id.slice(2)) + 1));
    },
  };
  return { api, calls };
}

const query = { query: { status: { option: "securable" } } };

describe("price search", () => {
  it("sends one search and one fetch for 10 Listings", async () => {
    const { api, calls } = fakeApi(143);
    let redraws = 0;
    const s = new PriceSearch(api, () => redraws++);
    await s.run("Standard", query, 10);
    expect(calls.search).toBe(1);
    expect(calls.fetch).toHaveLength(1);
    expect(s.results!.listings).toHaveLength(10);
    expect(s.results!.total).toBe(143);
    expect(s.results!.listings[0]).toMatchObject({ amount: 1, currency: "exalted", seller: "Seller", instant: true });
    expect(s.loading).toBe(false);
    expect(s.hasMore()).toBe(true);
    expect(redraws).toBeGreaterThan(1);
  });

  it("fetches twice for 20 Listings and once more on Load more", async () => {
    const { api, calls } = fakeApi(143);
    const s = new PriceSearch(api, () => {});
    await s.run("Standard", query, 20);
    expect(calls.fetch).toHaveLength(2);
    expect(s.results!.listings).toHaveLength(20);
    await s.more();
    expect(calls.fetch).toHaveLength(3);
    expect(s.results!.listings).toHaveLength(30);
  });

  it("leaves out Listings without a price", async () => {
    const { api, calls } = fakeApi(12, { unpriced: [0, 1, 2] });
    const s = new PriceSearch(api, () => {});
    await s.run("Standard", query, 10);
    // 7 priced of the first 10, so the last 2 are fetched too: 9 priced in all.
    expect(calls.fetch).toHaveLength(2);
    expect(s.results!.listings).toHaveLength(9);
    expect(s.hasMore()).toBe(false);
  });

  it("sends nothing without a League", async () => {
    const { api, calls } = fakeApi(5);
    const s = new PriceSearch(api, () => {});
    await s.run("  ", query, 10);
    expect(calls.search).toBe(0);
    expect(s.notice).toEqual({ kind: "no-league" });
  });

  it("shows a limit and sends nothing until it is over", async () => {
    const { api, calls } = fakeApi(5, { fail: "wait:42" });
    let now = 1_000_000;
    const s = new PriceSearch(api, () => {}, () => now);
    await s.run("Standard", query, 10);
    expect(s.notice).toEqual({ kind: "wait", until: now + 42_000 });
    expect(s.waitSeconds()).toBe(42);
    await s.run("Standard", query, 10);
    expect(calls.search).toBe(1);
    now += 42_000;
    expect(s.waitSeconds()).toBe(0);
    await s.run("Standard", query, 10);
    expect(calls.search).toBe(2);
  });

  it("shows the Trade Site's error", async () => {
    const { api } = fakeApi(5, { fail: "The trade site answered 400: Unknown league" });
    const s = new PriceSearch(api, () => {});
    await s.run("Nope", query, 10);
    expect(s.notice).toEqual({ kind: "error", message: "The trade site answered 400: Unknown league" });
    expect(s.results).toBeNull();
    expect(s.loading).toBe(false);
  });

  it("drops the replies of an older Item", async () => {
    let release!: (v: { id: string; total: number; result: string[] }) => void;
    const calls: string[] = [];
    const api: TradeApi = {
      search: (league) => {
        calls.push(league);
        return league === "slow" ? new Promise((r) => (release = r)) : Promise.resolve({ id: "fast", total: 1, result: ["a"] });
      },
      fetch: async (_id, ids) => ids.map((id) => listing(id, 3)),
    };
    const s = new PriceSearch(api, () => {});
    const first = s.run("slow", query, 10);
    await s.run("fast", query, 10);
    release({ id: "old", total: 9, result: ["x"] });
    await first;
    expect(s.results!.searchId).toBe("fast");
    expect(s.loading).toBe(false);
  });

  it("tells when the ticks changed since the search", async () => {
    const { api } = fakeApi(3);
    const s = new PriceSearch(api, () => {});
    expect(s.stale(query)).toBe(false);
    await s.run("Standard", query, 10);
    expect(s.stale(query)).toBe(false);
    expect(s.stale({ query: { other: 1 } })).toBe(true);
    s.clear();
    expect(s.results).toBeNull();
  });
});
