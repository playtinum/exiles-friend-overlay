// The presets written here (spec 0007, "Part 2"), on the vendored fixtures.
import { describe, expect, it } from "vitest";
import sword from "../../vendor/lazypoe2/src/item/fixtures/magic-sword.txt?raw";
import boots from "../../vendor/lazypoe2/src/item/fixtures/rare-boots.txt?raw";
import crossbow from "../../vendor/lazypoe2/src/item/fixtures/rare-crossbow.txt?raw";
import gloves from "../../vendor/lazypoe2/src/item/fixtures/rare-gloves.txt?raw";
import flask from "../../vendor/lazypoe2/src/item/fixtures/normal-flask.txt?raw";
import helmet from "../../vendor/lazypoe2/src/item/fixtures/unique-helmet.txt?raw";
import { applyPreset, isTooComplex, lighterLabel, makeLighter, newCheck, queryOf, toggle, type Check, type FirstTicks } from "./model";

const FIRST: FirstTicks = { rare: "keyStats", magic: "base" };
const ticked = (c: Check) => c.found.rows.filter((r) => c.picks[r.key]?.checked).map((r) => r.key);
const pick = (c: Check, key: string) => c.picks[key];

describe("Key stats", () => {
  it("ticks the totals and defences of a Rare, and no Modifier", () => {
    const c = newCheck(gloves, FIRST)!;
    expect(c.preset).toBe("keyStats");
    expect(ticked(c)).toEqual(["d-ev", "d-es", "t-pseudo.pseudo_total_life", "t-pseudo.pseudo_total_elemental_resistance"]);
    // From 90 % of the Item's value, maximum open.
    expect(pick(c, "d-ev")).toEqual({ checked: true, min: 361 });
    expect(pick(c, "t-pseudo.pseudo_total_life")).toEqual({ checked: true, min: 32 });
    // Any base of the kind, any rarity, and an untouched Item against untouched ones.
    expect([c.sameBase, c.rarity, c.minItemLevel]).toEqual([false, "any", undefined]);
    expect(c.states).toEqual({ corrupted: "false", mirrored: "false", sanctified: "any", fractured_item: "any" });
    expect(JSON.stringify(queryOf(c))).toContain('"corrupted":{"option":"false"}');
  });

  it("leaves out a total that only a rune fills, and mana and attributes", () => {
    const c = newCheck(boots, FIRST)!;
    expect(ticked(c)).toEqual(["d-ev", "d-es", "t-pseudo.pseudo_total_life", "t-pseudo.pseudo_total_chaos_resistance"]);
  });

  it("ticks the DPS that matters on a weapon", () => {
    // Crossbow: 131 physical of 176 total (74 %), 45 elemental (26 %).
    expect(ticked(newCheck(crossbow, FIRST)!)).toEqual(["w-pdps", "w-edps", "w-dps"]);
    // Two-hand sword: 84 physical of 116 (72 %), 32 elemental (28 %).
    const c = newCheck(sword, { rare: "keyStats", magic: "keyStats" })!;
    expect(ticked(c)).toEqual(["w-pdps", "w-edps", "w-dps"]);
    expect(pick(c, "w-dps").min).toBe(104);
  });

  it("searches a unique's rolled lines from the value less a tenth of the roll range", () => {
    const c = newCheck(helmet, FIRST)!;
    const similar = newCheck(helmet)!;
    expect(ticked(c)).toEqual(ticked(similar));
    for (const r of c.found.rows) {
      const p = pick(c, r.key);
      if (!p.checked || !r.range || r.range[0] === r.range[1] || p.min === undefined) continue;
      expect(p.min).toBeGreaterThanOrEqual(r.range[0]);
      expect(p.min).toBeLessThanOrEqual(r.value);
    }
  });

  it("keeps LazyPoe2's ticks for Items without key values", () => {
    const c = newCheck(flask, FIRST)!;
    const similar = newCheck(flask)!;
    expect(c.picks).toEqual(similar.picks);
    expect(c.states.corrupted).toBe("any");
  });
});

describe("Base item", () => {
  it("is where a Magic Item starts: its base, at its level, among Magic ones", () => {
    const c = newCheck(sword, FIRST)!;
    expect(c.preset).toBe("base");
    // The implicit, and no Modifier: tier 7 and tier 3 do not make a base worth more.
    expect(ticked(c)).toEqual(["m0l0"]);
    expect([c.sameBase, c.rarity, c.minItemLevel]).toEqual([true, "magic", 38]);
    expect(c.states).toEqual({ corrupted: "false", mirrored: "false", sanctified: "false", fractured_item: "false" });
    const query = JSON.stringify(queryOf(c));
    expect(query).toContain('"ilvl":{"min":38}');
    expect(query).toContain('"rarity":{"option":"magic"}');
  });

  it("ticks only the Modifiers of tier 1 and 2 on a Rare, nearly as rolled", () => {
    const c = newCheck(gloves, FIRST)!;
    applyPreset(c, "base");
    // Tier 2, 2, 1, 1 prefixes and the tier 2 rarity suffix; not the tier 5 and tier 4 suffixes, no totals, no rune.
    expect(ticked(c)).toEqual(["m0l0", "m0l1", "m2l0", "m2l1", "m4l0"]);
    expect(pick(c, "m0l0")).toEqual({ checked: true, min: 122 });
    expect([c.sameBase, c.rarity, c.minItemLevel]).toEqual([true, "any", 71]);
  });

  it("gives the filters back when another preset is picked", () => {
    const c = newCheck(sword, FIRST)!;
    applyPreset(c, "similar");
    expect([c.sameBase, c.rarity, c.minItemLevel]).toEqual([false, "any", undefined]);
    expect(c.states.corrupted).toBe("any");
    expect(c.picks).toEqual(newCheck(sword)!.picks);
  });

  it("asks for the empty Modifier slots the Item has", () => {
    // Boots with 3 prefixes and 3 suffixes are full: no row.
    expect(newCheck(boots, FIRST)!.found.rows.some((r) => r.key === "empty-slots")).toBe(false);
    // The same boots without their last suffix: one empty suffix slot.
    const open = boots.replace(/\{ Suffix Modifier "[^\n]*\n[^{]*$/, "");
    expect(open).not.toBe(boots);
    const c = newCheck(open, FIRST)!;
    const row = c.found.rows.find((r) => r.key === "empty-slots")!;
    expect([row.label, row.value, row.target.id]).toEqual(["Empty Suffix Modifiers", 1, "pseudo.pseudo_number_of_empty_suffix_mods"]);
    // Key stats leaves it unticked, Base item ticks it with the count as the minimum.
    expect(pick(c, "empty-slots").checked).toBe(false);
    applyPreset(c, "base");
    expect(pick(c, "empty-slots")).toEqual({ checked: true, min: 1 });
    expect(JSON.stringify(queryOf(c))).toContain('{"id":"pseudo.pseudo_number_of_empty_suffix_mods","value":{"min":1}');
    // A unique has no slots to fill.
    expect(newCheck(helmet, FIRST)!.found.rows.some((r) => r.key === "empty-slots")).toBe(false);
  });

  /** As the amulet whose search the Trade Site refused on 2026-12-30: two empty prefixes, Spirit under two stat ids. */
  const amulet = (suffix: string) => `Item Class: Amulets
Rarity: Rare
Rift Noose
Stellar Amulet
--------
Item Level: 82
--------
{ Implicit Modifier — Attribute }
+7(5-7) to all Attributes (implicit)
--------
{ Prefix Modifier "Countess'" (Tier: 1) }
+48(47-50) to Spirit
${suffix}{ Suffix Modifier "of the Newt" (Tier: 8) — Life }
2(1-2) Life Regeneration per second
`;
  const CRITICAL = '{ Suffix Modifier "of Ferocity" (Tier: 2) — Damage, Critical }\n34(30-34)% increased Critical Damage Bonus\n';

  it("leaves two filters out when the search would be too complex for the Trade Site", () => {
    const c = newCheck(amulet(CRITICAL), FIRST)!;
    applyPreset(c, "base");
    // The rows the Trade Site refused, all still searched.
    expect(ticked(c)).toHaveLength(4);
    const query = JSON.stringify(queryOf(c));
    expect(query).toContain("pseudo_number_of_empty");
    expect(query).toContain('"type":"count"');
    expect(c.states).toEqual({ corrupted: "false", mirrored: "false", sanctified: "any", fractured_item: "any" });
    // One row less was accepted: the filters stay.
    const smaller = newCheck(amulet(""), FIRST)!;
    applyPreset(smaller, "base");
    expect(ticked(smaller)).toHaveLength(3);
    expect(smaller.states.fractured_item).toBe("false");
  });

  it("makes a refused search lighter, one step a click, and keeps the last row", () => {
    expect(isTooComplex("The trade site answered 400: Query is too complex. Please reduce the amount of filters used.")).toBe(true);
    expect(isTooComplex("The trade site answered 400: Unknown league")).toBe(false);
    const c = newCheck(amulet(""), FIRST)!;
    applyPreset(c, "base");
    const dropped: string[] = [];
    for (let label = lighterLabel(c); label; label = lighterLabel(c)) {
      dropped.push(label);
      makeLighter(c);
      expect(dropped.length).toBeLessThan(10);
    }
    expect(dropped).toHaveLength(3);
    expect(dropped[0]).toMatch(/Sanctified and Fractured/i);
    expect(dropped[1]).toMatch(/^Empty /);
    expect(dropped[2]).toMatch(/Spirit/);
    expect(ticked(c)).toHaveLength(1);
    // Nothing left to drop: no step, no change.
    makeLighter(c);
    expect(ticked(c)).toHaveLength(1);
    toggle(c, c.found.rows.find((r) => r.key === "empty-slots")!);
    expect(lighterLabel(c)).toMatch(/^Empty /);
  });

  it("leaves a unique to LazyPoe2's base preset", () => {
    const c = newCheck(helmet, FIRST)!;
    applyPreset(c, "base");
    expect(ticked(c)).toEqual([]);
    expect(c.minItemLevel).toBeUndefined();
  });
});
