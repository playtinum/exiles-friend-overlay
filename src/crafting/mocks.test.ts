import { describe, expect, it } from "vitest";
import { MOCKS } from "./mocks";
import { CraftingModel } from "./model";

/** The state a mock's script leaves (each on its own copy, so sessions don't mix). */
function run(name: string): CraftingModel {
  const mock = MOCKS[name];
  const model = new CraftingModel();
  model.showChances = mock.showChances ?? true;
  expect(model.setItem(`${mock.text.trimEnd()}\n--------\nNote: mock ${name}\n`), name).toBe(true);
  mock.script?.(model);
  return model;
}

describe("the crafting mocks", () => {
  it("each show what their name says", () => {
    expect(run("rare").chosen).toBeNull();
    expect(run("search").found.length).toBeGreaterThan(0);
    expect(run("only-usable").onlyUsable).toBe(true);
    expect(run("method").stage?.type).toBe("mods");
    const marked = run("marked");
    expect([marked.stage?.type, marked.marks.length]).toEqual(["family", 1]);
    expect(marked.familyLists.some((g) => g.rows.some((r) => r.chance !== ""))).toBe(true);
    expect(run("no-chances").familyLists.every((g) => g.rows.every((r) => r.chance === ""))).toBe(true);
    expect(run("omens").omens).toEqual(["Omen of Whittling"]);
    expect(run("omen").targetsOfOmen.length).toBeGreaterThan(0);
    const steps = run("steps");
    expect(steps.session!.steps.map((s) => s.method.name)).toEqual(["Orb of Annulment", "Chaos Orb", "Divine Orb"]);
    expect(steps.materialsUsed).toHaveLength(3);
    expect(run("stopped").state?.stopped).toBeTruthy();
    expect(run("not-usable").status?.state).toBe("no");
    expect(run("assumptions").assumed).toContain("socketLimit");
    expect(run("number").stage?.type).toBe("number");
    expect(run("text").stage?.type).toBe("text");
    expect(run("instil").stage?.type).toBe("instil");
    expect(run("recipes").recipes.length).toBeGreaterThan(0);
    expect(run("magic").item?.rarity).toBe("Magic");
    expect(run("normal").item?.rarity).toBe("Normal");
    expect(run("unique").item?.rarity).toBe("Unique");
    expect(run("gem").item?.gem).toBeTruthy();
    expect(run("unidentified").ctx?.unsure).toMatch(/unidentified/);
    expect(run("simple-copy").ctx?.unsure).toMatch(/prefixes or suffixes/);
    expect(run("material").ctx?.blocked).toMatch(/material/);
    const unknown = run("unknown-base");
    unknown.choose("Chaos Orb");
    expect(unknown.status?.reason).toBe("Unknown base type.");
    expect(run("wide").marks).toHaveLength(1);
    const tall = run("tall");
    expect(tall.families.every((f) => tall.isOpen(f.id))).toBe(true);
  });
});
