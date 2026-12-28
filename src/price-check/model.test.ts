import { describe, expect, it } from "vitest";
import divine from "../../vendor/lazypoe2/src/item/fixtures/currency-divine.txt?raw";
import gloves from "../../vendor/lazypoe2/src/item/fixtures/rare-gloves.txt?raw";
import helmet from "../../vendor/lazypoe2/src/item/fixtures/unique-helmet.txt?raw";
import { tradeSearch } from "../../vendor/lazypoe2/src/item/trade";
import { modData, readItem } from "../item/item-data";
import { ageLabel, applyPreset, bounds, groupsOf, newCheck, priceLabel, queryOf, refusal, siteQueryOf, rowLabel, setBound, tickAll, tickedCount, tiersOf, toggle } from "./model";

const check = () => newCheck(gloves)!;

describe("price check model", () => {
  it("starts with LazyPoe2's Similar search", () => {
    const c = check();
    expect(c.preset).toBe("similar");
    expect(queryOf(c)).toEqual(tradeSearch(readItem(gloves)!, modData).query);
    expect(refusal(c)).toBeNull();
  });

  it("groups the rows in the window's order", () => {
    const titles = groupsOf(check()).map((g) => g.title);
    expect(titles).toContain("Defences");
    expect(titles).toContain("Prefixes");
    expect(titles.indexOf("Defences")).toBeLessThan(titles.indexOf("Prefixes"));
    expect(titles.indexOf("Prefixes")).toBeLessThan(titles.indexOf("Suffixes"));
  });

  it("shows modifier lines without their roll range and computed rows with their value", () => {
    const c = check();
    const rows = c.found.rows;
    const fire = rows.find((r) => r.label.includes("Fire Resistance") && r.group === "suffix")!;
    expect(rowLabel(fire)).toBe("+24% to Fire Resistance");
    expect(tiersOf(c, fire)).toEqual([5]);
    const defence = rows.find((r) => r.group === "defence")!;
    expect(rowLabel(defence)).toMatch(/: \d+/);
  });

  it("ticks, unticks and bounds rows", () => {
    const c = check();
    const row = c.found.rows.find((r) => r.group === "suffix")!;
    const before = c.picks[row.key].checked;
    toggle(c, row);
    expect(c.picks[row.key].checked).toBe(!before);
    tickAll(c, false);
    expect(tickedCount(c)).toBe(0);
    setBound(c, row, "min", "12,5");
    expect(c.picks[row.key]).toMatchObject({ checked: true, min: 12.5 });
    setBound(c, row, "max", "x");
    expect(c.picks[row.key].max).toBeUndefined();
    setBound(c, row, "min", "");
    expect(c.picks[row.key].min).toBeUndefined();
    tickAll(c, true);
    expect(tickedCount(c)).toBe(c.found.rows.length);
  });

  it("changes the query with presets and filters", () => {
    const c = check();
    const similar = JSON.stringify(queryOf(c));
    applyPreset(c, "base");
    expect(tickedCount(c)).toBeLessThan(c.found.rows.length);
    expect(JSON.stringify(queryOf(c))).not.toBe(similar);
    applyPreset(c, "exact");
    expect(tickedCount(c)).toBeGreaterThan(0);
    c.states.corrupted = "false";
    expect(JSON.stringify(queryOf(c))).toContain('"corrupted":{"option":"false"}');
    c.rarity = "rare";
    expect(JSON.stringify(queryOf(c))).toContain('"rarity":{"option":"rare"}');
  });

  it("gives a slider between the tier's lowest roll and the Item's value", () => {
    const c = check();
    const fire = c.found.rows.find((r) => r.label.includes("Fire Resistance") && r.group === "suffix")!;
    expect(bounds(c, fire)).toEqual([21, 25]);
  });

  it("searches a unique by name", () => {
    const c = newCheck(helmet)!;
    expect(c.found.unique).toBe(true);
    expect(JSON.stringify(queryOf(c))).toContain('"rarity":{"option":"unique"}');
    expect(refusal(c)).toBeNull();
  });

  it("refuses currency and text that is not an Item's", () => {
    expect(refusal(newCheck(divine)!)).toBe("unsupported");
    expect(newCheck("hello")).toBeNull();
  });

  it("refuses an Item whose base and kind are unknown", () => {
    // A magic Item's name line wraps its base; when no known base is in it and the class is unknown too, nothing can be searched.
    const text = "Item Class: Mystery Things\nRarity: Magic\nQqqq Zzzz of Nothing\n--------\nItem Level: 10\n";
    expect(refusal(newCheck(text)!)).toBe("unknown-base");
  });

  it("formats prices and ages", () => {
    expect(priceLabel(5, "exalted")).toBe("5 Exalted");
    expect(priceLabel(1.256, "divine")).toBe("1.26 Divine");
    expect(priceLabel(3, "some-new-orb")).toBe("3 some-new-orb");
    const now = Date.parse("2026-12-24T12:00:00Z");
    expect(ageLabel("2026-12-24T11:59:40Z", now)).toBe("now");
    expect(ageLabel("2026-12-24T11:48:00Z", now)).toBe("12 min");
    expect(ageLabel("2026-12-24T09:00:00Z", now)).toBe("3 h");
    expect(ageLabel("2026-12-19T12:00:00Z", now)).toBe("5 d");
    expect(ageLabel("", now)).toBe("");
  });

  it("gives the trade site every row, with only the ticked ones switched on", () => {
    const c = newCheck(gloves)!;
    type Q = { query: { stats: { type: string; filters: { id: string; disabled: boolean }[]; disabled?: boolean }[]; filters: { equipment_filters?: { filters: object } } } };
    const searched = queryOf(c) as Q;
    const site = siteQueryOf(c) as Q;
    const statRows = c.found.rows.filter((r) => r.target.kind === "stat");
    const plain = statRows.filter((r) => r.target.kind === "stat" && !r.target.alts);
    // Every stat row is there, in row order, and exactly the unticked ones are off.
    expect(site.query.stats[0].filters.map((f) => f.disabled)).toEqual(plain.map((r) => !c.picks[r.key]?.checked));
    expect(site.query.stats.length - 1).toBe(statRows.length - plain.length);
    expect(site.query.stats[0].filters.some((f) => f.disabled)).toBe(true);
    // What is switched on is exactly what Search sends.
    const on = (q: Q) => JSON.stringify(q.query.stats[0].filters.filter((f) => !f.disabled));
    expect(on(site)).toBe(on(searched));
    expect(site.query.filters.equipment_filters).toEqual(searched.query.filters.equipment_filters);
    // Building it changes nothing about the check.
    expect(queryOf(c)).toEqual(searched);

    tickAll(c, false);
    const none = siteQueryOf(c) as Q;
    expect(none.query.stats[0].filters.every((f) => f.disabled)).toBe(true);
    expect(none.query.filters.equipment_filters).toBeUndefined();
  });
});
