// Mocks for the Crafting page in a plain browser (spec 0005, "Browser
// mocks"). The engine is pure, so a mock is an Item Text plus scripted
// choices on the model; no engine output is faked.
import amulet from "../../vendor/lazypoe2/src/item/fixtures/distorted-amulet.txt?raw";
import divine from "../../vendor/lazypoe2/src/item/fixtures/currency-divine.txt?raw";
import sword from "../../vendor/lazypoe2/src/item/fixtures/magic-sword.txt?raw";
import flask from "../../vendor/lazypoe2/src/item/fixtures/normal-flask.txt?raw";
import gloves from "../../vendor/lazypoe2/src/item/fixtures/rare-gloves.txt?raw";
import belt from "../../vendor/lazypoe2/src/item/fixtures/unique-belt.txt?raw";
import type { Api, ItemPayload } from "./api";
import gem from "./fixtures/gem.txt?raw";
import simpleCopy from "./fixtures/simple-copy.txt?raw";
import unidentified from "./fixtures/unidentified.txt?raw";
import unknownBase from "./fixtures/unknown-base.txt?raw";
import type { CraftingModel } from "./model";

export interface Mock {
  text: string;
  wide?: boolean;
  showChances?: boolean;
  /** The choices made before the page is shown. */
  script?: (model: CraftingModel) => void;
}

/** Marks the first Modifier that can be marked. */
function markFirst(model: CraftingModel): void {
  const open = model.marking?.options.find((o) => !o.blocked);
  if (open) model.toggleMark(open.index);
}

/** Answers every question of the step being prepared with its first choice. */
export function finishStep(model: CraftingModel): void {
  const steps = model.session?.steps.length ?? 0;
  for (let i = 0; i < 20 && (model.session?.steps.length ?? 0) === steps; i++) {
    const stage = model.stage;
    if (!stage || stage.type === "blocked" || stage.type === "done" || stage.type === "instil") return;
    if (stage.type === "mods") {
      if (model.marks.length) return;
      markFirst(model);
    } else if (stage.type === "family") {
      const row = model.familyLists[0]?.rows[0];
      if (!row) return;
      model.pickTier(row.family, row.family.tiers[0]);
    } else if (stage.type === "text") {
      const at = stage.options.findIndex((o) => !o.blocked);
      if (at < 0) return;
      model.pickText(at);
    } else if (stage.type === "number") model.enterNumber(stage.max, false);
    else model.confirm();
  }
}

function step(model: CraftingModel, method: string): void {
  model.choose(method);
  finishStep(model);
}

/** A chain the engine cannot continue: the first usable method whose step ends with `stopped`. */
function stop(model: CraftingModel): void {
  for (const method of model.methods) {
    if (method.engine.by !== "guaranteed" && method.engine.by !== "runeforging") continue;
    if (!model.usable(method)) continue;
    if (method.engine.by === "runeforging") model.assume({ benchUnlocked: true });
    step(model, method.name);
    if (model.state?.stopped) return;
    model.reset();
  }
  model.choose(null);
}

export const MOCKS: Record<string, Mock> = {
  rare: { text: gloves },
  search: { text: gloves, script: (m) => void (m.query = "resistance") },
  "only-usable": {
    text: gloves,
    script: (m) => {
      m.onlyUsable = true;
      m.toggleFamily("orbs");
    },
  },
  method: { text: gloves, script: (m) => m.choose("Chaos Orb") },
  marked: {
    text: gloves,
    script: (m) => {
      m.choose("Chaos Orb");
      markFirst(m);
    },
  },
  "no-chances": {
    text: gloves,
    showChances: false,
    script: (m) => {
      m.choose("Chaos Orb");
      markFirst(m);
    },
  },
  omens: {
    text: gloves,
    script: (m) => {
      m.choose("Chaos Orb");
      m.toggleOmen("Omen of Whittling");
    },
  },
  omen: { text: gloves, script: (m) => m.choose("Omen of Whittling") },
  next: { text: gloves, script: (m) => step(m, "Chaos Orb") },
  all: { text: gloves, script: (m) => void (m.onlyUsable = false) },
  steps: {
    text: gloves,
    script: (m) => {
      step(m, "Orb of Annulment");
      step(m, "Chaos Orb");
      step(m, "Divine Orb");
      m.choose(null);
    },
  },
  stopped: { text: gloves, script: stop },
  "not-usable": { text: gloves, script: (m) => m.choose("Orb of Transmutation") },
  assumptions: { text: gloves, script: (m) => m.choose("Artificer's Orb") },
  number: { text: sword, script: (m) => m.choose("Blacksmith's Whetstone") },
  text: { text: gloves, script: (m) => m.choose("Vaal Orb") },
  instil: { text: amulet, script: (m) => m.choose("Instilling") },
  recipes: {
    text: gloves,
    script: (m) => {
      m.choose("Verisium Runeforging");
      m.showRecipes = true;
    },
  },
  magic: { text: sword },
  normal: { text: flask },
  unique: { text: belt },
  gem: { text: gem },
  unidentified: { text: unidentified },
  "simple-copy": { text: simpleCopy },
  material: { text: divine },
  "unknown-base": { text: unknownBase },
  wide: {
    text: gloves,
    wide: true,
    script: (m) => {
      m.choose("Chaos Orb");
      markFirst(m);
    },
  },
  tall: { text: gloves, script: (m) => m.families.forEach((f) => m.toggleFamily(f.id)) },
};

export const payloadOf = (mock: Mock): ItemPayload => ({ itemText: mock.text, showChances: mock.showChances ?? true, wide: mock.wide ?? false });

export function mockApi(mock: Mock, log: (text: string) => void = () => {}): Api {
  return {
    initial: async () => payloadOf(mock),
    onItem() {},
    reportSize() {},
    setWide: (wide) => log(`wide ${wide}`),
    drag: () => log("drag"),
    focus: () => log("focus"),
    releaseFocus: () => log("release focus"),
    close: () => log("close"),
    log: (message) => log(`log: ${message}`),
  };
}
