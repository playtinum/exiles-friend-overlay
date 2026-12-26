import { describe, expect, it } from "vitest";
import gloves from "../../vendor/lazypoe2/src/item/fixtures/rare-gloves.txt?raw";
import { tradeSearch } from "../../vendor/lazypoe2/src/item/trade";
import { modData, modDataVersion, readItem } from "./item-data";

describe("item data", () => {
  it("has the bundled mod data", () => {
    expect(modDataVersion.version).toMatch(/^\d+(\.\d+)+$/);
    expect(modDataVersion.date).toMatch(/^\d{4}-\d{2}-\d{2}$/);
    expect(modData.mods.length).toBeGreaterThan(1000);
  });

  it("reads Item Text and builds a searchable trade query from it", () => {
    const item = readItem(gloves);
    expect(item).not.toBeNull();
    expect(item!.rarity).toBe("Rare");
    const { query, found } = tradeSearch(item!, modData);
    expect(found.searchable).toBe(true);
    expect(found.rows.length).toBeGreaterThan(0);
    expect(JSON.stringify(query)).toContain('"query"');
  });

  it("rejects text that is not an Item's", () => {
    expect(readItem("hello")).toBeNull();
    expect(readItem("")).toBeNull();
  });
});
