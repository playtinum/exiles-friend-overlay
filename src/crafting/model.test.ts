import { describe, expect, it } from "vitest";
import gloves from "../../vendor/lazypoe2/src/item/fixtures/rare-gloves.txt?raw";
import sword from "../../vendor/lazypoe2/src/item/fixtures/magic-sword.txt?raw";
import amulet from "../../vendor/lazypoe2/src/item/fixtures/distorted-amulet.txt?raw";
import divine from "../../vendor/lazypoe2/src/item/fixtures/currency-divine.txt?raw";
import { craftContext, craftMethods, methodStatus } from "../../vendor/lazypoe2/src/item/craft-catalogue";
import { newSession, startCraft } from "../../vendor/lazypoe2/src/item/craft-simulation";
import { INSTIL_PASSIVES } from "../../vendor/lazypoe2/src/item/instilling";
import { modData, readItem } from "../item/item-data";
import { CraftingModel, MARKS, stateText } from "./model";
import { fill, logText, materialText } from "./text";

/** A model on a fresh copy of an Item Text (a trailing line makes the text, and so the session, its own). */
let copies = 0;
function modelOf(text: string): CraftingModel {
  const model = new CraftingModel();
  expect(model.setItem(`${text.trimEnd()}\n--------\nNote: copy ${++copies}\n`)).toBe(true);
  return model;
}
const lines = (model: CraftingModel) => model.item!.mods.map((m) => m.lines.join(" / "));

describe("the item", () => {
  it("keeps what is shown when the text is not an item's", () => {
    const model = modelOf(gloves);
    const before = model.item;
    expect(model.setItem("hello")).toBe(false);
    expect(model.item).toBe(before);
  });

  it("groups the modifiers with their slots", () => {
    const model = modelOf(gloves);
    expect(model.modGroups.map((g) => [g.title, g.mods.length, g.slot?.max])).toEqual([
      ["Prefixes", 3, 3],
      ["Suffixes", 3, 3],
    ]);
    expect(model.values).toEqual([
      ["Evasion Rating", 402],
      ["Energy Shield", 127],
    ]);
    expect(model.extras).toEqual([{ line: "+18% to Lightning Resistance", change: "" }]);
  });
});

describe("the method list", () => {
  it("marks every method as the engine does", () => {
    const model = modelOf(gloves);
    const item = readItem(gloves)!;
    const ctx = craftContext(item, modData);
    expect(model.methods.length).toBeGreaterThan(700);
    for (const method of craftMethods(modData)) {
      const theirs = methodStatus(method, ctx);
      const ours = model.statusOf(method);
      expect([method.name, ours.state, ours.reason]).toEqual([method.name, theirs.state, theirs.reason]);
    }
  });

  it("lists the families with usable methods first, and unfolds them all for a search", () => {
    const model = modelOf(gloves);
    const orbs = model.families.find((f) => f.id === "orbs")!;
    expect(orbs.usable).toBeGreaterThan(0);
    const states = orbs.methods.map((m) => model.statusOf(m).state);
    expect(states).toEqual([...states].sort((a, b) => "yes maybe no info".indexOf(a) - "yes maybe no info".indexOf(b)));
    expect(model.isOpen("orbs")).toBe(false);
    model.toggleFamily("orbs");
    expect(model.isOpen("orbs")).toBe(true);
    model.query = "chaos orb";
    expect(model.isOpen("omens")).toBe(true);
    expect(model.found.map((m) => m.name)).toContain("Chaos Orb");
    expect(model.found.length).toBeLessThan(40);
  });

  it("leaves only what works with the chip on", () => {
    const model = modelOf(gloves);
    model.onlyUsable = true;
    expect(model.found.length).toBeGreaterThan(0);
    expect(model.found.every((m) => model.usable(m))).toBe(true);
  });

  it("starts with only what works, and shows everything on an Item nothing works on", () => {
    const model = modelOf(gloves);
    expect(model.onlyUsable).toBe(true);
    expect(model.found.every((m) => model.usable(m))).toBe(true);
    expect(model.hidden).toBeGreaterThan(0);
    model.onlyUsable = false;
    expect(model.hidden).toBe(0);
    expect(model.found.length).toBe(model.methods.length);
  });

  it("offers what works next after a step, until the next step is begun", () => {
    const model = modelOf(gloves);
    expect(model.next).toEqual([]);
    model.choose("Chaos Orb");
    expect(model.next).toEqual([]);
    const steps = () => model.session!.steps.length;
    for (let i = 0; i < 20 && steps() === 0; i++) {
      const stage = model.stage!;
      if (stage.type === "mods") model.toggleMark(stage.options.find((o) => !o.blocked)!.index);
      else if (stage.type === "family") {
        const family = [...stage.prefixes, ...stage.suffixes][0];
        model.pickTier(family, family.tiers[0]);
      } else throw new Error(`unexpected stage ${stage.type}`);
    }
    expect(steps()).toBe(1);
    // The step is added and the same method is ready again: every usable method is offered, its family unfolded.
    const next = model.next;
    expect(next.length).toBeGreaterThan(0);
    expect(next.flatMap((f) => f.methods).every((m) => model.usable(m))).toBe(true);
    expect(next.flatMap((f) => f.methods).map((m) => m.name)).toContain("Orb of Annulment");
    expect(model.isOpen("orbs")).toBe(true);
    // Marking a Modifier begins the next step: the offer goes.
    const stage = model.stage!;
    if (stage.type === "mods") {
      model.toggleMark(stage.options.find((o) => !o.blocked)!.index);
      expect(model.next).toEqual([]);
    }
    // Another method opened from the offer: gone until that step is added.
    model.choose("Orb of Annulment");
    expect(model.next).toEqual([]);
    model.undo();
    expect(model.next).toEqual([]);
  });

  it("has words for the four marks", () => {
    expect(Object.keys(MARKS)).toEqual(["yes", "maybe", "no", "info"]);
    expect(stateText("no")).toBe("Doesn't work on this item");
  });
});

describe("a Chaos Orb step", () => {
  it("leaves the same item, log and materials as the engine's own chain", () => {
    const model = modelOf(gloves);
    model.choose("Chaos Orb");
    expect(model.stage?.type).toBe("mods");
    expect(model.marking?.random).toBe(true);
    expect(model.markChance).not.toBe("");
    const index = model.marking!.options.find((o) => !o.blocked)!.index;
    model.toggleMark(index);
    expect(model.marks).toEqual([index]);
    expect(model.stage?.type).toBe("family");
    const list = model.familyLists[0];
    const { family } = list.rows[0];
    model.pickTier(family, family.tiers[0]);

    // The engine, asked directly.
    const item = readItem(gloves)!;
    const state = newSession(item).start;
    const ctx = craftContext(item, modData, [], state.assumptions);
    const chaos = craftMethods(modData).find((m) => m.name === "Chaos Orb")!;
    let stage = startCraft(chaos, methodStatus(chaos, ctx), ctx, state);
    if (stage.type !== "mods") throw new Error("mods expected");
    stage = stage.next([index]);
    if (stage.type !== "family") throw new Error("family expected");
    const theirs = [...stage.prefixes, ...stage.suffixes].find((f) => f.type === family.type && f.kind === family.kind)!;
    const done = stage.next(theirs, theirs.tiers[0]);
    if (done.type !== "done") throw new Error("done expected");

    expect(model.session!.steps).toHaveLength(1);
    const step = model.session!.steps[0];
    expect(step.log).toEqual(done.log);
    expect(step.materials).toEqual([{ name: "Chaos Orb", count: 1 }]);
    expect(step.materials).toEqual(done.materials);
    expect(lines(model)).toEqual(done.state.item.mods.map((m) => m.lines.join(" / ")));
    // The new modifier took the removed one's place and is tagged.
    expect((model.item!.mods[index] as { change?: string }).change).toBe("Added");
    // The step is over: the method starts again on the new item.
    expect(model.stage?.type).toBe("mods");
    expect(model.marks).toEqual([]);
    expect(model.begun).toBe(false);
  });

  it("shows no chance when chances are off, or the stage is not weighted", () => {
    const model = modelOf(gloves);
    model.showChances = false;
    model.choose("Chaos Orb");
    expect(model.markChance).toBe("");
    model.toggleMark(model.marking!.options.find((o) => !o.blocked)!.index);
    expect(model.familyLists.every((g) => g.rows.every((r) => r.chance === ""))).toBe(true);
    model.showChances = true;
    expect(model.familyLists.some((g) => g.rows.some((r) => /%|\?/.test(r.chance)))).toBe(true);
  });

  it("unmarks on a second click and starts again on request", () => {
    const model = modelOf(gloves);
    model.choose("Chaos Orb");
    const index = model.marking!.options.find((o) => !o.blocked)!.index;
    model.toggleMark(index);
    model.toggleMark(index);
    expect(model.marks).toEqual([]);
    expect(model.stage?.type).toBe("mods");
    model.toggleMark(index);
    model.restart();
    expect(model.marks).toEqual([]);
    expect(model.stage?.type).toBe("mods");
  });
});

describe("steps", () => {
  it("waits for its button when a mark leaves nothing else to choose", () => {
    const model = modelOf(gloves);
    model.choose("Orb of Annulment");
    model.toggleMark(model.marking!.options.find((o) => !o.blocked)!.index);
    expect(model.stage?.type).toBe("confirm");
    expect(model.session!.steps).toHaveLength(0);
    model.confirm();
    expect(model.session!.steps).toHaveLength(1);
    expect(model.item!.mods).toHaveLength(5);
  });

  it("undoes and resets to exactly the earlier item", () => {
    const model = modelOf(gloves);
    const copied = lines(model);
    model.choose("Orb of Annulment");
    model.toggleMark(model.marking!.options.find((o) => !o.blocked)!.index);
    model.confirm();
    const afterOne = lines(model);
    model.toggleMark(model.marking!.options.find((o) => !o.blocked)!.index);
    model.confirm();
    expect(model.session!.steps).toHaveLength(2);
    expect(model.materialsUsed).toEqual([{ name: "Orb of Annulment", count: 2 }]);
    model.undo();
    expect(lines(model)).toEqual(afterOne);
    model.reset();
    expect(lines(model)).toEqual(copied);
    expect(model.session!.steps).toHaveLength(0);
    expect(model.materialsUsed).toEqual([]);
  });

  it("keeps an item's steps and its prepared step when the same text is copied again", () => {
    const text = `${gloves.trimEnd()}\n--------\nNote: kept\n`;
    const model = new CraftingModel();
    model.setItem(text);
    model.choose("Orb of Annulment");
    model.toggleMark(model.marking!.options.find((o) => !o.blocked)!.index);
    model.confirm();
    model.choose("Chaos Orb");
    const mark = model.marking!.options.find((o) => !o.blocked)!.index;
    model.toggleMark(mark);
    model.setItem(sword);
    expect(model.session!.steps).toHaveLength(0);
    expect(model.chosen).toBeNull();
    model.setItem(text);
    expect(model.session!.steps).toHaveLength(1);
    expect(model.chosen).toBe("Chaos Orb");
    expect(model.marks).toEqual([mark]);
    expect(model.stage?.type).toBe("family");
  });

  it("enters a quality only within the stage's bounds", () => {
    const model = modelOf(sword);
    model.choose("Blacksmith's Whetstone");
    const stage = model.stage;
    if (stage?.type !== "number") throw new Error(`number expected, got ${stage?.type}`);
    expect(model.numberValid(stage.max + 1)).toBe(false);
    expect(model.numberValid(stage.min + 0.5)).toBe(false);
    model.enterNumber(stage.max + 1, false);
    expect(model.session!.steps).toHaveLength(0);
    model.enterNumber(stage.max, false);
    expect(model.session!.steps).toHaveLength(1);
    expect(model.item!.quality).toBe(stage.max);
  });

  it("instils a passive skill on an amulet", () => {
    const model = modelOf(amulet);
    model.choose("Instilling");
    expect(model.stage?.type).toBe("instil");
    const passive = INSTIL_PASSIVES[0];
    model.pickPassive(passive);
    const stage = model.stage as { type: string };
    // One instilled passive already: the engine replaces it, or asks which one.
    if (stage.type === "text") model.pickText(0);
    expect(model.session!.steps).toHaveLength(1);
    expect(model.item!.enchants.join("\n")).toContain(passive.name);
    expect(model.extras.some((x) => x.change === "Added")).toBe(true);
  });
});

describe("omens", () => {
  it("switches an omen off once a step consumed it, and never has two that exclude each other", () => {
    const model = modelOf(gloves);
    model.choose("Chaos Orb");
    const names = model.availableOmens.map((o) => o.name);
    expect(names).toContain("Omen of Sinistral Erasure");
    expect(names).toContain("Omen of Dextral Erasure");
    model.toggleOmen("Omen of Sinistral Erasure");
    model.toggleOmen("Omen of Dextral Erasure");
    expect(model.omens).toEqual(["Omen of Dextral Erasure"]);
    // Only suffixes can be marked now.
    const open = model.marking!.options.filter((o) => !o.blocked).map((o) => model.item!.mods[o.index].kind);
    expect(new Set(open)).toEqual(new Set(["suffix"]));
    model.toggleMark(model.marking!.options.find((o) => !o.blocked)!.index);
    const { family } = model.familyLists[0].rows[0];
    model.pickTier(family, family.tiers[0]);
    const step = model.session!.steps[0];
    expect(step.omens).toEqual(["Omen of Dextral Erasure"]);
    expect(step.materials).toEqual([{ name: "Chaos Orb", count: 1 }, { name: "Omen of Dextral Erasure", count: 1 }]);
    expect(model.omens).toEqual([]);
  });

  it("opens a method an omen changes with the omen on", () => {
    const model = modelOf(gloves);
    model.choose("Omen of Whittling");
    expect(model.stage).toBeNull();
    const targets = model.targetsOfOmen;
    expect(targets.length).toBeGreaterThan(0);
    const chaos = targets.find((t) => t.method.name === "Chaos Orb")!;
    model.useOmen(chaos.method);
    expect(model.chosen).toBe("Chaos Orb");
    expect(model.omenOn("Omen of Whittling")).toBe(true);
  });
});

describe("assumptions and edge cases", () => {
  it("asks for the socket assumptions of the Artificer's Orb and keeps them with the session", () => {
    const model = modelOf(gloves);
    model.choose("Artificer's Orb");
    expect(model.assumed).toEqual(["socketLimit", "emptySockets"]);
    model.assume({ socketLimit: 1 });
    expect(model.state!.assumptions.socketLimit).toBe(1);
    // A limit entered too low refuses the orb: the fields stay, so that it can be changed.
    expect(model.status?.state).toBe("no");
    expect(model.assumed).toEqual(["socketLimit", "emptySockets"]);
  });

  it("lets a material be browsed but not simulated", () => {
    const model = modelOf(divine);
    expect(model.ctx?.blocked).toMatch(/material/);
    expect(model.families.length).toBeGreaterThan(10);
    model.choose("Chaos Orb");
    expect(model.status?.state).toBe("no");
    expect(model.stage).toBeNull();
  });

  it("says what a not usable method lacks, and offers nothing to answer", () => {
    const model = modelOf(gloves);
    model.choose("Orb of Transmutation");
    expect(model.status?.state).toBe("no");
    expect(model.status?.reason).toBeTruthy();
    expect(model.stage).toBeNull();
    expect(model.availableOmens.length).toBeGreaterThanOrEqual(0);
  });

  it("lists the verified recipes of Runeforging", () => {
    const model = modelOf(gloves);
    model.choose("Verisium Runeforging");
    expect(model.recipes.length).toBeGreaterThan(100);
  });
});

describe("texts", () => {
  it("fills placeholders and leaves unknown ones as written", () => {
    expect(fill("Modifier {n} of 4: which one was added?", { n: 2 })).toBe("Modifier 2 of 4: which one was added?");
    expect(fill("{a} and {b}", { a: "x" })).toBe("x and {b}");
    expect(logText({ text: "Removed: {mod}", mod: "+5 to Life" })).toBe("Removed: +5 to Life");
    expect(logText({ text: "Quality: {from}% → {to}%", vars: { from: 0, to: 20 } })).toBe("Quality: 0% → 20%");
    expect(materialText({ name: "Chaos Orb", count: 3 })).toBe("3 × Chaos Orb");
  });

  it("never leaves a placeholder in a step's log", () => {
    const model = modelOf(gloves);
    model.choose("Chaos Orb");
    model.toggleMark(model.marking!.options.find((o) => !o.blocked)!.index);
    const { family } = model.familyLists[0].rows[0];
    model.pickTier(family, family.tiers[0]);
    for (const l of model.session!.steps[0].log) expect(logText(l)).not.toMatch(/\{\w+\}/);
  });
});
