import { describe, expect, it } from "vitest";
import divine from "../../vendor/lazypoe2/src/item/fixtures/currency-divine.txt?raw";
import gloves from "../../vendor/lazypoe2/src/item/fixtures/rare-gloves.txt?raw";
import { TRADE_DATA } from "../../vendor/lazypoe2/src/item/advanced-trade";
import { readItem } from "../item/item-data";
import { GROUP_MAX, GROUP_NAMES, agoText, categoryOf, changeText, currencyItem, exchangeId, priceGroup, priceText, type Price } from "./currency";

const bone = "Item Class: Stackable Currency\nRarity: Currency\nGnawed Jawbone\n--------\nStack Size: 12/20\n--------\nDesecrates a Rare Weapon or Quiver\n";

describe("which Items are Currency-like", () => {
  it("knows an orb and a stack of bones, and leaves equipment alone", () => {
    expect(currencyItem(readItem(divine)!)).toMatchObject({ name: "Divine Orb", category: "Currency" });
    expect(currencyItem(readItem(bone)!)).toEqual({ name: "Gnawed Jawbone", category: "Abyss", stack: 12 });
    expect(currencyItem(readItem(gloves)!)).toBeUndefined();
  });

  it("puts every name of the bundled exchange list in a category this tool asks for, but waystones", () => {
    for (const g of TRADE_DATA.exchange)
      for (const [, name] of g.entries) {
        const category = categoryOf(name);
        if (g.id === "Waystones") expect(category, name).toBeUndefined();
        else expect(category && category in GROUP_NAMES, name).toBe(true);
      }
  });

  it("takes poe.ninja's own category where it differs from the Trade Site's", () => {
    // The Trade Site lists soul cores under Vaal and idols under Ritual.
    expect(categoryOf("Soul Core of Tacati")).toBe("SoulCores");
    expect(categoryOf("Idol of Silk")).toBe("Idols");
    expect(categoryOf("Omen of Refreshment")).toBe("Ritual");
    expect(exchangeId("Gnawed Jawbone")).toBe("gnawed-jawbone");
    expect(exchangeId("Nothing Orb")).toBeUndefined();
  });
});

describe("the Price Group", () => {
  const p = (name: string, exalted: number): Price => ({ name, exalted });

  it("is the whole category, dearest first, when it is small", () => {
    const group = priceGroup([p("Gnawed Rib", 14), p("Ancient Rib", 900), p("Gnawed Jawbone", 7)], "Gnawed Jawbone");
    expect(group.map((x) => x.name)).toEqual(["Ancient Rib", "Gnawed Rib", "Gnawed Jawbone"]);
  });

  it("cuts a large category to the same tier and kind, and the other tiers of the family", () => {
    const elements = Array.from({ length: 20 }, (_, i) => `Thing${i}`);
    const prices = [
      ...elements.flatMap((e, i) => [p(`Lesser Essence of ${e}`, i + 1), p(`Greater Essence of ${e}`, 10 * (i + 1)), p(`Perfect Essence of ${e}`, 100 * (i + 1))]),
      p("Essence of Insanity", 5000),
    ];
    expect(prices.length).toBeGreaterThan(GROUP_MAX);
    const names = priceGroup(prices, "Greater Essence of Thing3").map((x) => x.name);
    expect(names).toHaveLength(22);
    expect(names).toContain("Lesser Essence of Thing3");
    expect(names).toContain("Perfect Essence of Thing3");
    expect(names).toContain("Greater Essence of Thing19");
    expect(names).not.toContain("Lesser Essence of Thing4");
    expect(names).not.toContain("Essence of Insanity");
    // An Item the answer doesn't list still gets its kin.
    expect(priceGroup(prices, "Greater Essence of Nowhere")).toHaveLength(20);
    // Runes: the tier and the last word.
    const runes = [...elements.flatMap((e) => [p(`Lesser ${e} Rune`, 1), p(`Greater ${e} Rune`, 2)]), p("Greater Thing0 Talisman", 3)];
    expect(priceGroup(runes, "Greater Thing1 Rune").map((x) => x.name)).not.toContain("Greater Thing0 Talisman");
    expect(priceGroup(runes, "Greater Thing1 Rune")).toHaveLength(21);
  });
});

describe("the words for a price", () => {
  it("shows exalted orbs below one divine orb and divine orbs from there", () => {
    expect(priceText(12.04, 378.7)).toEqual({ main: "12 ex" });
    expect(priceText(7.51, 378.7)).toEqual({ main: "7.51 ex" });
    expect(priceText(0.0437, 378.7)).toEqual({ main: "0.044 ex" });
    expect(priceText(378.7, 378.7)).toEqual({ main: "1 div", small: "379 ex" });
    expect(priceText(2950.07, 378.7)).toEqual({ main: "7.79 div", small: "2950 ex" });
  });

  it("has words for the change and the age", () => {
    expect([changeText(63.79), changeText(-0.15), changeText(-44.34)]).toEqual(["+64 %", "0 %", "−44 %"]);
    expect([agoText(0, 20_000), agoText(0, 60_000), agoText(0, 14 * 60_000 + 5)]).toEqual(["just now", "1 minute ago", "14 minutes ago"]);
  });
});
