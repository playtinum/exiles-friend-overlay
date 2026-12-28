// The Crafting window's state (spec 0005): the Item, its Craft Session, the
// chosen Craft Method, its Omens, the stage being answered and the marks, over
// the engine vendored from LazyPoe2. No DOM and no Tauri calls.
//
// Every rule, status, reason, question and log line is the engine's; this
// file only keeps what the user chose and asks the engine what follows. It
// follows LazyPoe2's own view (`AdvancedCrafting.vue`, GPL-3.0, ADR 0005)
// step by step, so that the same clicks give the same Simulated Item.
import { modData, readItem, type ModData, type ParsedItem } from "../item/item-data";
import { affixSlots } from "../../vendor/lazypoe2/src/item/parser";
import { familyChances, familyKey, formatChance } from "../../vendor/lazypoe2/src/item/chances";
import { omenIdle, toggledOmens, withOmen } from "../../vendor/lazypoe2/src/item/currency";
import {
  anvilRecipes,
  CRAFT_FAMILIES,
  craftContext,
  craftMethods,
  freeSlots,
  INSTILLING,
  methodOmens,
  methodStatus,
  methodTargets,
  omenTargets,
  searchMethods,
  type CraftContext,
  type CraftFamilyId,
  type CraftMethod,
  type MethodStatus,
  type ModSide,
  type SimulatedMod,
} from "../../vendor/lazypoe2/src/item/craft-catalogue";
import {
  activeOmens,
  craftDrafts,
  craftSessions,
  currentState,
  newSession,
  startCraft,
  type CraftSession,
  type CraftStage,
  type CraftState,
} from "../../vendor/lazypoe2/src/item/craft-simulation";
import { INSTILLING_EMOTIONS, type InstilPassive } from "../../vendor/lazypoe2/src/item/instilling";
import { rememberItem, workOf } from "../../vendor/lazypoe2/src/item/item-work";
import type { ModFamily, ModTier } from "../../vendor/lazypoe2/src/item/possible-mods";
import type { UtilityAssumptions } from "../../vendor/lazypoe2/src/item/utility-crafting";

export type { CraftFamilyId, CraftMethod, CraftStage, CraftState, InstilPassive, MethodStatus, ModFamily, ModSide, ModTier, ParsedItem, SimulatedMod };
export { INSTILLING };

export type MethodState = MethodStatus["state"];
export type ModsStage = Extract<CraftStage, { type: "mods" }>;
export type Assumption = "socketLimit" | "emptySockets" | "replaceAugment" | "augmentRestrictionsChecked" | "benchUnlocked";

/** The four marks of the method list. */
export const MARKS: Record<MethodState, string> = { yes: "✓", maybe: "?", no: "✗", info: "i" };
const ORDER: Record<MethodState, number> = { yes: 0, maybe: 1, no: 2, info: 3 };

/** A status in words: the mark alone isn't enough. */
export const stateText = (state: MethodState): string =>
  state === "yes"
    ? "Works on this item"
    : state === "maybe"
      ? "May work: depends on something the copy doesn't say"
      : state === "no"
        ? "Doesn't work on this item"
        : "Shown for information";

export interface FamilyGroup {
  id: CraftFamilyId;
  name: string;
  usable: number;
  methods: CraftMethod[];
}

export interface FamilyList {
  title: "Prefixes" | "Suffixes";
  rows: { family: ModFamily; chance: string }[];
}

export interface ModGroup {
  title: "" | "Prefixes" | "Suffixes";
  slot?: { used: number; max: number };
  mods: { mod: SimulatedMod; index: number }[];
}

export class CraftingModel {
  /** The Item as it was copied (its first copy: the same text again is the same Item). */
  source: ParsedItem | null = null;
  session: CraftSession | null = null;
  omens: string[] = [];
  query = "";
  /** The list leaves out what doesn't work on the Item; on at first. */
  onlyUsable = true;
  opened: CraftFamilyId[] = [];
  chosen: string | null = null;
  showRecipes = false;
  /** What the user has to say next about the step being prepared. */
  stage: CraftStage | null = null;
  /** The user answered at least once: `Start this step again` is offered. */
  begun = false;
  /** A Craft Step was just added from the method on screen: what works next is offered under it. */
  finished = false;
  /** The Modifiers to mark on the Item, kept while their result is chosen. */
  marking: ModsStage | null = null;
  /** The marks, as indexes into the Simulated Item's Modifiers. */
  marks: number[] = [];
  showChances = true;

  private context: { state: CraftState; omens: string[]; ctx: CraftContext; statuses: Map<string, MethodStatus> } | null = null;

  constructor(private readonly data: ModData = modData) {}

  // --- The Item and its session -----------------------------------------------------------------

  /**
   * Shows the Item of an Item Text; `false` (and nothing changes) if the text
   * is not an Item's. The same text again shows its session as it was left.
   */
  setItem(text: string): boolean {
    const item = readItem(text);
    if (!item) return false;
    this.leave();
    rememberItem(item, text);
    this.source = workOf(item);
    this.session = craftSessions.get(this.source) ?? newSession(this.source);
    this.omens = [];
    this.chosen = null;
    this.showRecipes = false;
    this.finished = false;
    this.context = null;
    this.restart();
    this.resume();
    return true;
  }

  /** Keeps the step being prepared with the Item that is about to be replaced. */
  private leave(): void {
    if (this.source) craftDrafts.set(this.source, { method: this.chosen, omens: [...this.omens], marks: [...this.marks] });
  }

  /** The step being prepared on this Item, as it was left. */
  private resume(): void {
    const left = this.source && craftDrafts.get(this.source);
    if (!left?.method) return;
    this.omens = [...left.omens];
    this.chosen = left.method;
    this.restart();
    for (const index of left.marks) if (!this.marks.includes(index)) this.toggleMark(index);
  }

  private setSession(next: CraftSession): void {
    this.session = next;
    if (this.source) craftSessions.set(this.source, next);
  }

  get state(): CraftState | null {
    return this.session && currentState(this.session);
  }

  /** The Simulated Item (the copied one while there is no Craft Step). */
  get item(): ParsedItem | null {
    return this.state?.item ?? null;
  }

  /** The engine's context and every method's status: computed once per Simulated Item and Omen set. */
  private get current(): NonNullable<CraftingModel["context"]> | null {
    const state = this.state;
    if (!state) return null;
    if (this.context?.state !== state || this.context.omens !== this.omens) {
      const ctx = craftContext(state.item, this.data, this.omens, state.assumptions);
      this.context = { state, omens: this.omens, ctx, statuses: new Map(this.methods.map((m) => [m.name, methodStatus(m, ctx)])) };
    }
    return this.context;
  }

  get ctx(): CraftContext | null {
    return this.current?.ctx ?? null;
  }

  // --- The methods ------------------------------------------------------------------------------

  get methods(): CraftMethod[] {
    return craftMethods(this.data);
  }

  statusOf(method: CraftMethod): MethodStatus {
    return this.current?.statuses.get(method.name) ?? { state: "info" };
  }

  usable(method: CraftMethod): boolean {
    const { state } = this.statusOf(method);
    return state === "yes" || state === "maybe";
  }

  /** The methods the search and the `Only what works` chip leave. */
  get found(): CraftMethod[] {
    // On an Item nothing works on (a relic, a material) the list can still be browsed.
    const only = this.onlyUsable && this.anyUsable;
    return searchMethods(this.methods, this.query).filter((m) => !only || this.usable(m));
  }

  /** Whether any method works on the Simulated Item as it is. */
  get anyUsable(): boolean {
    return this.methods.some((m) => this.usable(m));
  }

  /** How many methods the `Only what works` chip hides from the search as it is. */
  get hidden(): number {
    return searchMethods(this.methods, this.query).length - this.found.length;
  }

  /** The Method Families that have a method left, usable methods first. */
  get families(): FamilyGroup[] {
    return this.grouped(this.found);
  }

  /**
   * After a Craft Step, while the next one is not begun: the methods that
   * work on the Simulated Item now, by family, so that the next step is one
   * click away. Empty at any other time.
   */
  get next(): FamilyGroup[] {
    if (!this.finished || this.begun || this.marks.length) return [];
    return this.grouped(this.methods.filter((m) => this.usable(m)));
  }

  private grouped(found: CraftMethod[]): FamilyGroup[] {
    return CRAFT_FAMILIES.map((f) => {
      const list = found.filter((m) => m.family === f.id);
      return {
        id: f.id,
        name: f.name,
        usable: list.filter((m) => this.usable(m)).length,
        methods: [...list].sort((a, b) => ORDER[this.statusOf(a).state] - ORDER[this.statusOf(b).state]),
      };
    }).filter((f) => f.methods.length);
  }

  /** With a search text every family is unfolded. */
  isOpen(id: CraftFamilyId): boolean {
    return !!this.query.trim() || this.opened.includes(id);
  }

  toggleFamily(id: CraftFamilyId): void {
    this.opened = this.opened.includes(id) ? this.opened.filter((x) => x !== id) : [...this.opened, id];
  }

  get method(): CraftMethod | undefined {
    return this.methods.find((m) => m.name === this.chosen);
  }

  get status(): MethodStatus | undefined {
    const m = this.method;
    return m && this.statusOf(m);
  }

  /** Opens a method, or the list (`null`). */
  choose(name: string | null): void {
    this.chosen = name;
    this.showRecipes = false;
    this.finished = false;
    this.restart();
  }

  // --- Omens ------------------------------------------------------------------------------------

  /** The Omens of the chosen method, and why one would do nothing on the Item as it is. */
  get availableOmens(): { name: string; effect: string; idle?: string }[] {
    const method = this.method;
    const ctx = this.ctx;
    const item = this.item;
    if (!method || !ctx || !item) return [];
    const { engine } = method;
    if (engine.by !== "currency" && engine.by !== "guaranteed") return [];
    return methodOmens(method, ctx.itemClass).map((o) => ({ name: o.name, effect: o.effect, idle: omenIdle(engine.currency, o.name, item) }));
  }

  omenOn(name: string): boolean {
    return this.omens.includes(name);
  }

  /** Switches an Omen on or off; Omens that exclude each other switch each other off. */
  toggleOmen(name: string): void {
    this.omens = toggledOmens(this.omens, name);
    this.restart();
  }

  /** For an Omen: the methods it changes, with the Omen on, usable ones first. */
  get targetsOfOmen(): { method: CraftMethod; state: MethodState }[] {
    const method = this.method;
    const state = this.state;
    if (!method || !state || method.engine.by !== "omen") return [];
    const active = craftContext(state.item, this.data, withOmen(this.omens, method.name), state.assumptions);
    return omenTargets(method, this.data)
      .map((m) => ({ method: m, state: methodStatus(m, active).state }))
      .sort((a, b) => ORDER[a.state] - ORDER[b.state]);
  }

  /** From an Omen: opens a method it changes, with the Omen on. */
  useOmen(target: CraftMethod): void {
    const omen = this.method;
    if (!omen) return;
    this.omens = withOmen(this.omens, omen.name);
    this.choose(target.name);
  }

  /** A Liquid Emotion, on an Item three of them can instil: the view offers `Instilling`. */
  get instils(): boolean {
    const method = this.method;
    const instilling = this.methods.find((m) => m.name === INSTILLING);
    return !!method && !!instilling && INSTILLING_EMOTIONS.includes(method.name) && this.usable(instilling);
  }

  // --- The step being prepared ------------------------------------------------------------------

  private show(next: CraftStage | null): void {
    if (next?.type === "mods") this.marking = next;
    this.stage = next;
  }

  /** Starts the chosen method's step again on the Simulated Item as it is. */
  restart(): void {
    this.begun = false;
    this.marking = null;
    this.marks = [];
    const method = this.method;
    const status = this.status;
    const ctx = this.ctx;
    const state = this.state;
    this.show(method && status && ctx && state && this.usable(method) && method.engine.by !== "omen" ? startCraft(method, status, ctx, state) : null);
  }

  /** What the engine says after an answer: the next question, or the finished Craft Step. */
  private answer(next: CraftStage): void {
    if (next.type !== "done") {
      this.begun = true;
      return this.show(next);
    }
    const method = this.method;
    const ctx = this.ctx;
    if (!method || !ctx || !this.session) return;
    const spent = activeOmens(method, ctx);
    this.setSession({ ...this.session, steps: [...this.session.steps, { method, omens: spent, materials: next.materials, log: next.log, state: next.state }] });
    // An Omen changes one use only.
    this.omens = this.omens.filter((o) => !spent.includes(o));
    this.restart();
    // What works next is offered under the step, the method's own family unfolded.
    this.finished = true;
    if (!this.opened.includes(method.family)) this.opened = [...this.opened, method.family];
  }

  /** Why a Modifier can't be marked, if the stage names it at all. */
  markOption(index: number): { index: number; blocked?: string } | undefined {
    return this.marking?.options.find((o) => o.index === index);
  }

  markable(index: number): boolean {
    const option = this.markOption(index);
    return !!option && !option.blocked;
  }

  /** Marks a Modifier of the Item, or unmarks it: the results follow the marks, from the first one. */
  toggleMark(index: number): void {
    const step = this.marking;
    if (!step || !this.markable(index)) return;
    const on = this.marks.includes(index);
    this.marks = on ? this.marks.filter((i) => i !== index) : step.multiple ? [...this.marks, index].sort((a, b) => a - b) : [index];
    if (!this.marks.length) return this.show(step);
    const next = step.next(this.marks);
    // Nothing else to choose: the step still waits for its button.
    this.show(next.type === "done" ? { type: "confirm", log: next.log, next: () => next } : next);
  }

  pickTier(family: ModFamily, tier: ModTier): void {
    if (this.stage?.type === "family") this.answer(this.stage.next(family, tier));
  }

  pickText(index: number): void {
    const stage = this.stage;
    if (stage?.type === "text" && stage.options[index] && !stage.options[index].blocked) this.answer(stage.next(index));
  }

  pickPassive(passive: InstilPassive): void {
    if (this.stage?.type === "instil") this.answer(this.stage.next(passive));
  }

  confirm(): void {
    if (this.stage?.type === "confirm") this.answer(this.stage.next());
  }

  /** Whether a value can be entered in the `number` stage: a whole number within its bounds. */
  numberValid(value: number): boolean {
    const stage = this.stage;
    return stage?.type === "number" && Number.isInteger(value) && value >= stage.min && value <= stage.max;
  }

  enterNumber(value: number, corrupted: boolean): void {
    const stage = this.stage;
    if (stage?.type === "number" && this.numberValid(value)) this.answer(stage.next(value, corrupted));
  }

  /** Drops the last Craft Step. */
  undo(): void {
    if (!this.session?.steps.length) return;
    this.setSession({ ...this.session, steps: this.session.steps.slice(0, -1) });
    this.finished = false;
    this.restart();
  }

  /** Drops every Craft Step: back to the copied Item. */
  reset(): void {
    if (!this.source) return;
    this.setSession(newSession(this.source));
    this.finished = false;
    this.restart();
  }

  // --- Assumptions: what the copy doesn't say ---------------------------------------------------

  /** Which Assumptions the chosen method asks for (LazyPoe2's view). */
  get assumed(): Assumption[] {
    const m = this.method;
    const state = this.state;
    if (!m || !state) return [];
    // A limit entered too low refuses the orb: it can still be changed.
    if (m.name === "Artificer's Orb" && (this.usable(m) || state.assumptions.socketLimit !== undefined)) return ["socketLimit", "emptySockets"];
    if (!this.usable(m)) return [];
    if (m.engine.by === "runeforging") return ["benchUnlocked"];
    if (m.engine.by === "utility" && ["runes", "soulcores", "idols", "augments"].includes(m.family)) return ["emptySockets", "replaceAugment", "augmentRestrictionsChecked"];
    return [];
  }

  /** Assumptions belong to the session's current state, as upstream. */
  assume(changes: UtilityAssumptions): void {
    const state = this.state;
    if (!state || !this.session) return;
    const next = { ...state, assumptions: { ...state.assumptions, ...changes } };
    const { steps } = this.session;
    this.setSession(steps.length ? { ...this.session, steps: [...steps.slice(0, -1), { ...steps[steps.length - 1], state: next }] } : { ...this.session, start: next });
    this.restart();
  }

  // --- What the view shows ----------------------------------------------------------------------

  /** The `family` stage's two lists, with each family's chance where chances are on and the stage is weighted. */
  get familyLists(): FamilyList[] {
    const s = this.stage;
    if (s?.type !== "family") return [];
    const chances = this.showChances && s.weighted ? familyChances([...s.prefixes, ...s.suffixes]) : null;
    const chance = (f: ModFamily) => {
      const c = chances?.families.get(familyKey(f));
      return !chances ? "" : c?.chance === undefined ? "?" : `${c.partial ? "≥ " : ""}${formatChance(c.chance)}`;
    };
    const lists: FamilyList[] = [
      { title: "Prefixes", rows: s.prefixes.map((family) => ({ family, chance: chance(family) })) },
      { title: "Suffixes", rows: s.suffixes.map((family) => ({ family, chance: chance(family) })) },
    ];
    return lists.filter((g) => g.rows.length);
  }

  /** The chance of each markable Modifier, where the engine gives one for a random pick. */
  get markChance(): string {
    const m = this.marking;
    return m && m.random && m.chance !== undefined && this.showChances ? formatChance(m.chance) : "";
  }

  /** What the method removes; when only some Modifiers leave a valid result, the engine's count doesn't hold. */
  get removal(): { text: string; vars?: Record<string, number> } | null {
    const outcome = this.status?.outcome;
    if (!outcome?.removal || (this.stage?.type === "blocked" && (outcome.removeChance !== undefined || !!outcome.unfit))) return null;
    return this.marking?.removal ?? { text: outcome.removal };
  }

  /** Enchantments, granted skills and socketed effects, with what the steps did to them. */
  get extras(): { line: string; change: "" | "Added" | "Upgraded" }[] {
    const item = this.item;
    const copied = this.session?.start.item;
    if (!item || !copied) return [];
    const list = (now: string[], before: string[]) => {
      const left = [...before];
      return now.map((line) => {
        const at = left.indexOf(line);
        if (at >= 0) left.splice(at, 1);
        return { line, change: at >= 0 ? ("" as const) : ("Added" as const) };
      });
    };
    const skills = item.grantedSkills ?? [];
    return [
      ...list(item.enchants, copied.enchants),
      ...skills.map((line) => ({ line, change: (copied.grantedSkills ?? []).includes(line) ? ("" as const) : ("Upgraded" as const) })),
      ...list(item.runes, copied.runes),
    ];
  }

  /** Defences and physical damage, while the engine still has them. */
  get values(): [string, string | number][] {
    const item = this.item;
    if (!item) return [];
    const rows: [string, string | number | undefined][] = [
      ["Armour", item.defences?.armour],
      ["Evasion Rating", item.defences?.evasion],
      ["Energy Shield", item.defences?.energyShield],
      ["Physical Damage", item.weapon?.physical?.join("-")],
    ];
    return rows.filter((row): row is [string, string | number] => row[1] !== undefined);
  }

  /** The Simulated Item's Modifiers: others, prefixes, suffixes, with their slots. */
  get modGroups(): ModGroup[] {
    const item = this.item;
    if (!item) return [];
    const slots = affixSlots(item);
    const mods = (item.mods as SimulatedMod[]).map((mod, index) => ({ mod, index }));
    const groups: ModGroup[] = [
      { title: "", mods: mods.filter(({ mod }) => mod.kind !== "prefix" && mod.kind !== "suffix") },
      { title: "Prefixes", slot: slots.prefixes, mods: mods.filter(({ mod }) => mod.kind === "prefix") },
      { title: "Suffixes", slot: slots.suffixes, mods: mods.filter(({ mod }) => mod.kind === "suffix") },
    ];
    return groups.filter((g) => g.mods.length || g.slot?.max);
  }

  /** `Prefix`, and its free slots when the Modifier is for this Item as it is at this step. */
  sideText(side: ModSide, mine: boolean): { text: string; vars?: Record<string, number> } {
    if (side === "unknown") return { text: "Prefix or suffix: not known" };
    const ctx = this.ctx;
    const free = mine && ctx && !this.state?.stopped ? freeSlots(ctx, side) : undefined;
    if (free === undefined) return { text: side === "prefix" ? "Prefix" : "Suffix" };
    if (!free) return { text: side === "prefix" ? "Prefix, full" : "Suffix, full" };
    if (this.item?.rarity === "Magic") return { text: side === "prefix" ? "Prefix, {n} free once Rare" : "Suffix, {n} free once Rare", vars: { n: free } };
    return { text: side === "prefix" ? "Prefix, {n} free" : "Suffix, {n} free", vars: { n: free } };
  }

  /** What the chosen method gives, by item type: the lines for this Item first. */
  get targets(): { lines: string[]; mine: boolean; side?: ModSide; where: string }[] {
    const method = this.method;
    const ctx = this.ctx;
    if (!method || !ctx) return [];
    const { itemClass, baseName } = ctx;
    return methodTargets(method)
      .map((x) => ({
        lines: x.text.split("\n"),
        mine: !!itemClass && x.classes.includes(itemClass) && (!x.bases || x.bases.includes(baseName ?? "")),
        side: x.side,
        where: x.bases?.join(", ") ?? x.classes.join(", "),
      }))
      .sort((a, b) => Number(b.mine) - Number(a.mine));
  }

  /** The verified Anvil recipes of a Runeforging method. */
  get recipes(): ReturnType<typeof anvilRecipes> {
    const method = this.method;
    return method?.engine.by === "runeforging" ? anvilRecipes(method.engine.material) : [];
  }

  /** The Materials of all steps, added up by name, in the order they first appear. */
  get materialsUsed(): { name: string; count: number }[] {
    const total = new Map<string, number>();
    for (const { name, count } of this.session?.steps.flatMap((s) => s.materials) ?? []) total.set(name, (total.get(name) ?? 0) + count);
    return [...total].map(([name, count]) => ({ name, count }));
  }
}
