// The Crafting window (spec 0005): the Item of the last hotkey press, the
// Craft Methods that work on it, and a simulation of Craft Steps on a copy.
// Nothing here acts in the game, and the page makes no network request.
// Runs inside Tauri (window `crafting`) or standalone in a browser with
// mocks: crafting.html = gallery of every state, crafting.html?mock=<name> = one.
//
// Contract with the Rust side (crafting.rs): the event `crafting://item`
// brings an Item ({ itemText, showChances, wide }); `get_crafting` returns the
// last one for a page that loaded late. The page reports its height, asks to
// be dragged, asks for the keyboard when a field is clicked and gives it back
// on `Esc`, stores the narrow / wide choice, and asks to be closed.
//
// The view follows LazyPoe2's `AdvancedCrafting.vue` (GPL-3.0, ADR 0005) in
// what it shows and in which order; every status, reason, question and log
// line is the vendored engine's text, shown as it is.
import { CATALOGUE } from "../../vendor/lazypoe2/src/item/craft-catalogue";
import { INSTIL_REPLACES } from "../../vendor/lazypoe2/src/item/craft-simulation";
import { INSTIL_PASSIVES, instilledLimit, instilledOn, searchPassives } from "../../vendor/lazypoe2/src/item/instilling";
import { tauri, tauriApi, type Api, type ItemPayload } from "./api";
import { iconOf, methodIcon } from "./icons";
import { MOCKS, mockApi, payloadOf, type Mock } from "./mocks";
import { CraftingModel, INSTILLING, MARKS, stateText, type CraftMethod, type CraftStage, type FamilyGroup, type InstilPassive, type MethodState, type ModSide } from "./model";
import { fill, logText, materialText } from "./text";

type Attrs = Record<string, string | number | boolean | undefined>;

/** Creates an element; text goes in via textContent only. */
function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string, attrs?: Attrs): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  for (const [k, v] of Object.entries(attrs ?? {})) {
    if (v === false || v === undefined) continue;
    e.setAttribute(k, v === true ? "" : String(v));
  }
  return e;
}

function button(cls: string, text: string, onClick: () => void, attrs?: Attrs): HTMLButtonElement {
  const b = el("button", cls, text, { type: "button", ...attrs });
  b.addEventListener("click", onClick);
  return b;
}

/** A bundled icon, if the name has one; decoration only (the name stays written out). */
function icon(src: string | undefined, size = 20): HTMLImageElement | null {
  if (!src) return null;
  return el("img", "icon", undefined, { src, alt: "", width: size, height: size, draggable: "false" });
}

const RARITY_CLASS: Record<string, string> = { Normal: "normal", Magic: "magic", Rare: "rare", Unique: "unique", Gem: "gem", Currency: "currency" };
const INTRO = "A simulation on a copy of the item: nothing is done in the game. You choose the result of each step.";
const PASSIVES_PAGE = 30;
const tierClass = (tier: number) => `tier t${Math.min(tier, 4)}`;

function mount(root: HTMLElement, api: Api, mock?: Mock): void {
  const model = new CraftingModel();
  let wide = false;

  // What only the view knows about the stage being answered.
  let stageSeen: CraftStage | null = null;
  let amount = "";
  let nowCorrupted = false;
  let passiveQuery = "";
  let passivesShown = PASSIVES_PAGE;
  let passivePicked: number | null = null;

  const panel = el("div", "panel");
  const head = el("div", "head");
  const body = el("div", "body");
  const top = el("div", "top");
  const columns = el("div", "columns");
  const side = el("section", "side");
  const main = el("section", "main");
  columns.append(side, main);
  body.append(top, columns);
  panel.append(head, body);
  root.replaceChildren(panel);

  function show(payload: ItemPayload): void {
    model.showChances = payload.showChances;
    wide = payload.wide;
    if (!model.setItem(payload.itemText)) return api.log("crafting: the text received is not an item's");
    render();
    body.scrollTop = 0;
    side.scrollTop = 0;
    main.scrollTop = 0;
  }

  /** Runs a choice, then shows what it left. */
  const act = (change: () => void, then?: () => void) => () => {
    change();
    render();
    then?.();
  };

  /** After a method was opened: the Item if a Modifier is to be marked first, else the method. */
  function reveal(): void {
    (model.marking && !model.marks.length ? side : main).scrollIntoView?.({ block: "nearest" });
  }

  function render(): void {
    const item = model.item;
    panel.className = `panel rarity-${RARITY_CLASS[item?.rarity ?? ""] ?? "normal"}${wide ? " wide" : ""}`;
    renderHead();
    renderTop();
    renderSide();
    renderMain();
  }

  // --- Header -----------------------------------------------------------------------------------

  function renderHead(): void {
    const item = model.item;
    const title = el("div", "title");
    title.append(el("div", "kicker", "Crafting"));
    if (item) {
      if (item.name) title.append(el("div", "name", item.name));
      title.append(el("div", item.name ? "base" : "name", item.baseType));
      if (item.itemLevel) title.append(el("div", "meta", `Item level ${item.itemLevel}`));
    } else title.append(el("div", "meta", "No item yet: hover an item in the game and press the Crafting hotkey."));
    const switcher = button("tool", "⇔", () => {
      wide = !wide;
      api.setWide(wide);
      render();
    }, { title: wide ? "One column" : "Two columns", "aria-label": wide ? "One column" : "Two columns", "aria-pressed": wide });
    const close = button("tool close", "×", () => api.close(), { title: "Close", "aria-label": "Close" });
    head.replaceChildren(title, switcher, close);
  }

  function renderTop(): void {
    top.replaceChildren(el("p", "intro", INTRO));
    const ctx = model.ctx;
    if (ctx?.blocked) top.append(el("p", "notice warn", `${ctx.blocked} You can still browse every method below.`));
    else if (ctx?.unsure) top.append(el("p", "notice warn", ctx.unsure));
  }

  // --- The Item, its steps and materials --------------------------------------------------------

  function renderSide(): void {
    side.replaceChildren();
    const item = model.item;
    const session = model.session;
    const state = model.state;
    if (!item || !session || !state) return;
    side.append(el("h3", undefined, session.steps.length ? "Simulated item" : "Item copied"));

    const props = el("p", "props");
    const prop = (text: string, cls?: string) => props.append(el("span", cls, text));
    if (item.quality) prop(`Quality: ${item.quality}%`);
    for (const [label, value] of model.values) prop(`${label} ${value}`);
    if (item.augmentSockets !== undefined) prop(`Augment Sockets: ${item.augmentSockets}`);
    if (item.gem?.level) prop(`Gem level: ${item.gem.level}`);
    if (item.gem?.supportSockets) prop(`Support Gem Sockets: ${item.gem.supportSockets}`);
    if (item.corrupted) prop("Corrupted", "bad");
    if (item.sanctified) prop("Sanctified", "bad");
    if (item.mirrored) prop("Mirrored", "bad");
    if (props.childElementCount) side.append(props);

    const extras = model.extras;
    if (extras.length) {
      const list = el("ul", "mods extras");
      for (const x of extras) {
        const li = el("li", `mod${x.change ? " lit" : ""}`);
        const lines = el("span", "lines");
        for (const line of x.line.split("\n")) lines.append(el("span", "line", line));
        if (x.change) lines.append(el("span", "change", x.change));
        li.append(lines);
        list.append(li);
      }
      side.append(list);
    }

    const marking = model.marking;
    if (marking) {
      const ask = el("div", "ask", undefined, { role: "status" });
      const question = el("p");
      question.append(el("strong", undefined, marking.title));
      if (model.markChance) question.append(el("span", "hint", ` ${model.markChance} each`));
      ask.append(question, el("p", "hint", "The outlined modifiers can be marked. Click again to unmark."));
      if (marking.random) ask.append(el("p", "hint", "The game picks it at random: you choose which outcome to simulate, not what the game will do."));
      side.append(ask);
    }

    for (const group of model.modGroups) {
      if (group.title) side.append(el("h4", "label", `${group.title}${group.slot ? ` ${group.mods.length}/${group.slot.max}` : ""}`));
      const list = el("ul", `mods ${group.title ? group.title.toLowerCase() : "others"}`);
      for (const { mod, index } of group.mods) {
        const option = model.markOption(index);
        const markable = model.markable(index);
        const marked = model.marks.includes(index);
        const row = el(markable ? "button" : "div", "mod", undefined, markable ? { type: "button", "aria-pressed": marked } : undefined);
        row.classList.toggle("pick", markable);
        row.classList.toggle("marked", marked);
        row.classList.toggle("locked", !!option?.blocked);
        row.classList.toggle("lit", !!mod.change && !marked);
        if (markable) {
          row.append(el("span", "box", marked ? "✕" : "", { "aria-hidden": true }));
          row.addEventListener("click", act(() => model.toggleMark(index), () => {
            // Narrow, the results are under the Item: brought up when out of sight.
            if (model.marks.length) main.querySelector(".stage")?.scrollIntoView?.({ block: "nearest" });
          }));
        }
        if (mod.tier) row.append(el("span", tierClass(mod.tier), `T${mod.tier}`));
        const lines = el("span", "lines");
        for (const line of mod.lines) lines.append(el("span", "line", line));
        if (mod.change) lines.append(el("span", "change", mod.change));
        if (mod.qualifier) lines.append(el("span", "qualifier", mod.qualifier));
        if (marking && marked) lines.append(el("span", "to-go", marking.mark + (marking.multiple ? ` (${model.marks.indexOf(index) + 1})` : "")));
        else if (option?.blocked) lines.append(el("span", "hint", option.blocked));
        row.append(lines);
        const li = el("li");
        li.append(row);
        list.append(li);
      }
      side.append(list);
    }

    for (const note of state.notes) side.append(el("p", "hint", note));
    if (state.stopped) side.append(el("p", "notice warn", state.stopped));

    side.append(el("h3", undefined, "Steps"));
    if (!session.steps.length) {
      side.append(el("p", "hint", "None yet: pick a method, then the result you got or want."));
      return;
    }
    const steps = el("ol", "steps");
    for (const s of session.steps) {
      const li = el("li");
      const name = el("strong", "step-name");
      const first = icon(methodIcon(s.method));
      if (first) name.append(first);
      name.append([s.method.name, ...s.omens].join(" + "));
      li.append(name);
      for (const l of s.log) li.append(el("span", "log", logText(l)));
      steps.append(li);
    }
    side.append(steps);

    side.append(el("h4", "label", "Materials used"));
    const materials = el("p", "materials");
    for (const m of model.materialsUsed) {
      const chip = el("span", "material");
      const image = icon(iconOf(m.name));
      if (image) chip.append(image);
      chip.append(materialText(m));
      materials.append(chip);
    }
    side.append(materials);

    const buttons = el("p", "buttons");
    buttons.append(button("undo", "Undo last step", act(() => model.undo())), button("reset", "Reset to the copied item", act(() => model.reset())));
    side.append(buttons);
  }

  // --- The methods ------------------------------------------------------------------------------

  function renderMain(): void {
    main.replaceChildren();
    if (!model.item) return;
    const method = model.method;
    const status = model.status;
    if (method && status) renderMethod(method);
    else renderList();
  }

  const mark = (state: MethodState) => el("span", `mark ${state}`, MARKS[state], { title: stateText(state) });

  function renderList(): void {
    const search = el("div", "search");
    const field = el("input", "field", undefined, {
      type: "search",
      placeholder: "Search a method, an effect or a modifier…",
      "aria-label": "Search a method, an effect or a modifier…",
      spellcheck: "false",
    });
    field.value = model.query;
    const only = button(`chip${model.onlyUsable ? " on" : ""}`, "Only what works on this item", act(() => void (model.onlyUsable = !model.onlyUsable)), { "aria-pressed": model.onlyUsable });
    search.append(field, only);
    const results = el("div", "results");
    // Typing re-draws the results only, so the field keeps the keyboard.
    field.addEventListener("input", () => {
      model.query = field.value;
      renderResults(results);
    });
    main.append(search, results);
    renderResults(results);
  }

  function renderResults(results: HTMLElement): void {
    results.replaceChildren();
    const found = model.found;
    results.append(el("p", "hint", `${found.length} methods and materials. ✓ works on the item as it is now, ? depends on something the copy doesn't say, ✗ doesn't work, i for information.`));
    if (!found.length) results.append(el("p", "notice warn", "Nothing matches this search."));
    const hidden = model.hidden;
    if (hidden) results.append(button("link", `${hidden} more that don't work on this item: show all`, act(() => void (model.onlyUsable = false))));
    renderFamilies(results, model.families, !!model.query.trim());
    results.append(el("p", "hint", `Names from the public economy lists of ${CATALOGUE.snapshot} and the game data ${CATALOGUE.version}.`));
  }

  /** Method Families as folding headings with their methods; a click on one opens it. */
  function renderFamilies(results: HTMLElement, families: FamilyGroup[], searching: boolean): void {
    for (const family of families) {
      const open = model.isOpen(family.id);
      const heading = button("family", "", act(() => model.toggleFamily(family.id)), { "aria-expanded": open, disabled: searching });
      heading.append(el("span", "chevron", open ? "▾" : "▸", { "aria-hidden": true }), el("span", "family-name", family.name));
      const count = el("span", "count");
      if (family.usable) count.append(el("span", "yes", `${family.usable} usable`));
      count.append(el("span", undefined, String(family.methods.length)));
      heading.append(count);
      results.append(heading);
      if (!open) continue;
      const list = el("ul", "methods");
      for (const m of family.methods) {
        const status = model.statusOf(m);
        const row = button(`method${model.usable(m) ? "" : " off"}`, "", act(() => model.choose(m.name), reveal));
        row.append(mark(status.state));
        const image = icon(methodIcon(m));
        if (image) row.append(image);
        const text = el("span", "text", m.name);
        if (status.state === "no" && status.reason) text.append(el("span", "hint", status.reason));
        row.append(text);
        const li = el("li");
        li.append(row);
        list.append(li);
      }
      results.append(list);
    }
  }

  function sideChip(side: ModSide, mine: boolean): HTMLElement {
    const { text, vars } = model.sideText(side, mine);
    return el("span", "kind", fill(text, vars));
  }

  function renderMethod(method: CraftMethod): void {
    const status = model.status!;
    const state = model.state!;
    const ctx = model.ctx!;
    const usable = model.usable(method);

    main.append(button("all", "‹ All methods", act(() => model.choose(null))));
    const name = el("h3", "method-name");
    const image = icon(methodIcon(method), 32);
    if (image) name.append(image);
    name.append(method.name);
    main.append(name);
    if (method.effect) main.append(el("p", "pre", method.effect));
    if (method.directions) main.append(el("p", "hint pre", method.directions));
    const words = method.name === INSTILLING && status.state === "maybe" ? "Not established for this item" : stateText(status.state);
    main.append(el("p", `state ${status.state}`, `${MARKS[status.state]} ${words}`));
    if (status.reason) main.append(el("p", undefined, status.reason));
    if (model.instils) main.append(button("choice", "Instilling", act(() => model.choose(INSTILLING), reveal)));

    if (usable) {
      const removal = model.removal;
      if (removal) main.append(el("p", "bad", fill(removal.text, removal.vars)));
      if (status.outcome?.info) main.append(el("p", undefined, status.outcome.info));
      if (status.outcome?.note) main.append(el("p", undefined, status.outcome.note));
      if (status.preview?.effect) main.append(el("p", "pre", status.preview.effect));
      if (status.preview?.limit) main.append(el("p", "hint", status.preview.limit));
      if (status.preview?.materials) main.append(el("p", undefined, `Recipe: ${status.preview.materials.map((m) => `${m.count} ${m.name}`).join(" + ")}`));
    }

    const assumed = model.assumed;
    if (assumed.length) {
      const box = el("div", "assumptions");
      box.append(el("h4", undefined, "Your assumptions: the copied item doesn't say this"));
      const numberField = (label: string, value: number | undefined, set: (value: number | undefined) => void) => {
        const row = el("label", "assume");
        const input = el("input", "num", undefined, { type: "number", min: 0, step: 1, inputmode: "numeric" });
        input.value = value === undefined ? "" : String(value);
        input.addEventListener("change", act(() => set(input.value === "" ? undefined : Number(input.value))));
        row.append(label + " ", input);
        box.append(row);
      };
      const tick = (label: string, value: boolean | undefined, set: (value: boolean) => void) => {
        const row = el("label", "assume");
        const input = el("input", undefined, undefined, { type: "checkbox" });
        input.checked = !!value;
        input.addEventListener("change", act(() => set(input.checked)));
        row.append(input, " " + label);
        box.append(row);
      };
      if (assumed.includes("socketLimit")) {
        numberField("Most sockets this item can have", ctx.assumptions.socketLimit, (socketLimit) => model.assume({ socketLimit }));
        if (ctx.assumptions.usualLimit || ctx.assumptions.socketLimit === undefined)
          box.append(el("p", "hint", ctx.assumptions.usualLimit
            ? "Filled in with the usual limit for this type of item, from player guides. An Exceptional item may have one more: change it if yours does."
            : "No limit is established for this item, so nothing is filled in: enter it if you know it."));
      }
      if (assumed.includes("emptySockets")) numberField("Empty sockets now", state.assumptions.emptySockets, (emptySockets) => model.assume({ emptySockets }));
      if (assumed.includes("replaceAugment")) tick("Replace a socketed augment: you say which one goes", state.assumptions.replaceAugment, (replaceAugment) => model.assume({ replaceAugment }));
      if (assumed.includes("augmentRestrictionsChecked"))
        tick("The item and my character can still use this augment", state.assumptions.augmentRestrictionsChecked, (augmentRestrictionsChecked) => model.assume({ augmentRestrictionsChecked }));
      if (assumed.includes("benchUnlocked")) tick("I have unlocked this recipe at the Anvil", state.assumptions.benchUnlocked, (benchUnlocked) => model.assume({ benchUnlocked }));
      main.append(box);
    }

    const omens = model.availableOmens;
    if (omens.length) {
      main.append(el("h4", undefined, "Omens that change it"));
      for (const o of omens) {
        const on = model.omenOn(o.name) && !o.idle;
        const chip = button(`omen${on ? " on" : ""}`, "", act(() => model.toggleOmen(o.name)), { disabled: !!o.idle, "aria-pressed": on });
        const pic = icon(iconOf(o.name));
        if (pic) chip.append(pic);
        const text = el("span", "text");
        text.append(el("strong", undefined, o.name), el("span", "effect", o.effect));
        if (o.idle) text.append(el("span", "warn-text", o.idle));
        chip.append(text);
        main.append(chip);
      }
    }

    const targetsOfOmen = model.targetsOfOmen;
    if (targetsOfOmen.length) {
      main.append(el("h4", undefined, "Use it with"));
      const list = el("div", "choices");
      for (const x of targetsOfOmen) {
        const choice = button("choice", "", act(() => model.useOmen(x.method), reveal));
        choice.append(mark(x.state), " " + x.method.name);
        list.append(choice);
      }
      main.append(list);
    }

    renderStage();

    // A step was just added: what works on the item now, one click away.
    const next = model.next;
    if (next.length) {
      const box = el("div", "next");
      box.append(el("h4", undefined, "Next step: what works on the item now"));
      renderFamilies(box, next, false);
      main.append(box);
    }

    const targets = model.targets;
    if (targets.length) {
      main.append(el("h4", undefined, "What it gives, by item type"));
      const list = el("ul", "mods targets");
      for (const x of targets) {
        const li = el("li", `mod${x.mine ? " mine" : ""}`);
        const lines = el("span", "lines");
        for (const line of x.lines) lines.append(el("span", "line", line));
        if (x.side) lines.append(sideChip(x.side, x.mine));
        if (x.where) lines.append(el("span", "hint", x.where));
        li.append(lines);
        list.append(li);
      }
      main.append(list);
    }

    const recipes = model.recipes;
    if (recipes.length) {
      const fold = button("family", "", act(() => void (model.showRecipes = !model.showRecipes)), { "aria-expanded": model.showRecipes });
      fold.append(el("span", "chevron", model.showRecipes ? "▾" : "▸", { "aria-hidden": true }), el("span", "family-name", `Verified recipes (${recipes.length})`));
      main.append(fold);
      if (model.showRecipes) {
        const list = el("ul", "mods recipes");
        for (const r of recipes) {
          const li = el("li", "mod");
          const lines = el("span", "lines");
          lines.append(
            el("span", "line", `${[r.inputUnique, r.input].filter(Boolean).join(" ")} → ${r.outputUnique || r.output}`),
            el("span", "hint", r.materials.map((m) => `${m.count} ${m.name}`).join(" + ")),
          );
          li.append(lines);
          list.append(li);
        }
        main.append(list);
      }
    }
  }

  // --- The stage: what the user says next -------------------------------------------------------

  function renderStage(): void {
    const stage = model.stage;
    if (stage !== stageSeen) {
      // Another question: its fields start empty.
      stageSeen = stage;
      amount = stage?.type === "number" ? String(stage.min) : "";
      nowCorrupted = false;
      passiveQuery = "";
      passivesShown = PASSIVES_PAGE;
      passivePicked = null;
    }
    if (!stage || stage.type === "done") return;
    const box = el("div", "stage");
    const apply = (onClick: () => void, disabled = false) => button("primary apply", "Add this step", onClick, { disabled });

    if (stage.type === "blocked") box.append(el("p", "notice warn", stage.reason));
    else if (stage.type === "confirm") {
      for (const l of stage.log ?? []) {
        const line = el("p", undefined, logText(l));
        if (l.side) line.append(" ", sideChip(l.side, false));
        box.append(line);
      }
      box.append(apply(act(() => model.confirm())));
    } else if (stage.type === "number") {
      box.append(el("h4", undefined, stage.title));
      const row = el("p", "buttons");
      const input = el("input", "num", undefined, { type: "number", min: stage.min, max: stage.max, step: 1, inputmode: "numeric", "aria-label": stage.title });
      input.value = amount;
      const add = apply(act(() => model.enterNumber(Number(amount), nowCorrupted)), !model.numberValid(Number(amount)) || amount === "");
      input.addEventListener("input", () => {
        amount = input.value;
        add.disabled = amount === "" || !model.numberValid(Number(amount));
      });
      row.append(input, el("span", "hint", `from ${stage.min} to ${stage.max}`));
      if (stage.mayCorrupt) {
        const label = el("label", "assume");
        const tick = el("input", undefined, undefined, { type: "checkbox" });
        tick.checked = nowCorrupted;
        tick.addEventListener("change", () => void (nowCorrupted = tick.checked));
        label.append(tick, " The item became Corrupted");
        row.append(label);
      }
      row.append(add);
      box.append(row);
    } else if (stage.type === "text") {
      box.append(el("h4", undefined, stage.title));
      const list = el("div", "choices column");
      stage.options.forEach((o, i) => {
        const choice = button(`choice${o.mod ? " mod-text" : ""}`, "", act(() => model.pickText(i)), { disabled: !!o.blocked });
        choice.append(el("span", "pre", o.text));
        if (o.side) choice.append(" ", sideChip(o.side, true));
        if (o.blocked) choice.append(el("span", "hint", o.blocked));
        list.append(choice);
      });
      box.append(list);
    } else if (stage.type === "instil") renderInstil(box);
    else if (stage.type === "mods") {
      box.append(el("h4", undefined, stage.title), el("p", "warn-text", "Mark it on the item itself: the result comes next."));
    } else {
      box.append(el("h4", undefined, fill(stage.title, stage.vars)), el("p", "hint", "Click the tier obtained. T1 is the best."));
      for (const group of model.familyLists) {
        box.append(el("h5", "label", `${group.title} (${group.rows.length})`));
        const list = el("ul", `families ${group.title.toLowerCase()}`);
        for (const { family, chance } of group.rows) {
          const li = el("li", "family-row");
          const lines = el("span", "lines");
          family.tiers[0].text.split("\n").forEach((line, i) => lines.append(el("span", "line", (family.abyssal && !i ? "◆ " : "") + line)));
          if (chance) lines.append(el("span", "hint chance", chance, { title: "Chance when one modifier is added (experimental, from poe2db's weights)." }));
          const tiers = el("span", "tiers");
          for (const tier of family.tiers)
            tiers.append(button(tierClass(tier.tier), `T${tier.tier}`, act(() => model.pickTier(family, tier)), { title: `${tier.text}\nModifier level ${tier.level}` }));
          li.append(lines, tiers);
          list.append(li);
        }
        box.append(list);
      }
    }
    if (model.begun || model.marks.length) box.append(button("again", "Start this step again", act(() => model.restart(), reveal)));
    main.append(box);
  }

  /** The `instil` stage: a search over the passive skills; a hit shows its three Liquid Emotions in order. */
  function renderInstil(box: HTMLElement): void {
    const item = model.item!;
    const on = instilledOn(item);
    if (on.length >= instilledLimit(item) && on.length && !model.state!.notes.includes(INSTIL_REPLACES)) box.append(el("p", "warn-text", INSTIL_REPLACES));
    box.append(el("h4", undefined, "Which passive skill is instilled?"));
    const field = el("input", "field", undefined, {
      type: "search",
      placeholder: "Search a passive skill, by name or effect…",
      "aria-label": "Search a passive skill, by name or effect…",
      spellcheck: "false",
    });
    field.value = passiveQuery;
    const results = el("div", "passives");
    field.addEventListener("input", () => {
      passiveQuery = field.value;
      passivesShown = PASSIVES_PAGE;
      draw();
    });
    box.append(field, results);

    const already = (p: InstilPassive) => on.some((x) => x.passives.length === 1 && x.passives[0]!.skill === p.skill);
    function draw(): void {
      results.replaceChildren();
      const found = searchPassives(INSTIL_PASSIVES, passiveQuery);
      results.append(el("p", "hint", `${found.length} passive skills of ${INSTIL_PASSIVES.length}`, { role: "status" }));
      const list = el("ul", "passive-list");
      for (const p of found.slice(0, passivesShown)) {
        const picked = passivePicked === p.skill;
        const li = el("li", picked ? "picked" : undefined);
        const row = button("passive", "", () => {
          passivePicked = picked ? null : p.skill;
          draw();
        }, { "aria-expanded": picked });
        const headLine = el("span", "passive-head");
        headLine.append(el("strong", undefined, p.name));
        if (p.only) headLine.append(el("span", "badge", "Not on the passive tree"));
        if (already(p)) headLine.append(el("span", "badge", "Already on the item"));
        row.append(headLine);
        for (const line of p.effect.split("\n")) row.append(el("span", "effect", line));
        const recipe = el("span", "recipe");
        p.emotions.forEach((name, i) => {
          const part = el("span", "emotion");
          if (i) part.append("→ ");
          const pic = icon(iconOf(name), 16);
          if (pic) part.append(pic);
          part.append(name);
          recipe.append(part);
        });
        row.append(recipe);
        li.append(row);
        if (picked && !already(p)) li.append(button("primary apply", "Add this step", act(() => model.pickPassive(p))));
        list.append(li);
      }
      results.append(list);
      if (found.length > passivesShown)
        results.append(button("more", `Show ${Math.min(PASSIVES_PAGE, found.length - passivesShown)} more`, () => {
          passivesShown += PASSIVES_PAGE;
          draw();
        }));
    }
    draw();
  }

  // --- The window -------------------------------------------------------------------------------

  // The header is the drag handle; its buttons are not.
  head.addEventListener("pointerdown", (e) => {
    if (e.button === 0 && !(e.target as HTMLElement).closest("button")) api.drag();
  });
  // A click into a text or number field: the window needs the keyboard.
  panel.addEventListener("pointerdown", (e) => {
    const target = e.target as HTMLElement;
    if (target instanceof HTMLInputElement && ["search", "number", "text"].includes(target.type)) api.focus();
  });
  // `Esc` gives the keyboard back to the game; the window stays open.
  window.addEventListener("keydown", (e) => {
    if (e.key !== "Escape") return;
    (document.activeElement as HTMLElement | null)?.blur?.();
    api.releaseFocus();
  });
  // The panel is capped at the window's height, so report what the content
  // needs, not what it got: the Rust side fits the window to it.
  const report = () => {
    const content = wide ? top.offsetHeight + Math.max(side.scrollHeight, main.scrollHeight) + 26 : body.scrollHeight;
    api.reportSize(Math.ceil(head.offsetHeight + content + 2));
  };
  const sizes = new ResizeObserver(report);
  for (const part of [head, top, side, main]) sizes.observe(part);
  new MutationObserver(report).observe(columns, { childList: true, subtree: true });
  // Script errors go to the app's log file, where they can be traced.
  window.addEventListener("error", (e) => api.log(`script error: ${e.message} (${e.filename}:${e.lineno})`));
  window.addEventListener("unhandledrejection", (e) => api.log(`unhandled rejection: ${String(e.reason)}`));
  // So is anything the page's content security policy refused (spec 0005, "Network").
  document.addEventListener("securitypolicyviolation", (e) => api.log(`crafting: the page's policy refused ${e.violatedDirective} for ${e.blockedURI}`));
  api.log("crafting: page ready");

  api.onItem(show);
  render();
  void api.initial().then((payload) => {
    if (!payload || model.item) return;
    show(payload);
    if (mock?.script) {
      mock.script(model);
      render();
    }
  });
}

const root = document.getElementById("root")!;
if (tauri) {
  document.documentElement.classList.add("in-app");
  mount(root, tauriApi(tauri));
} else {
  // Mock mode (dev only, never inside Tauri).
  const name = new URLSearchParams(location.search).get("mock");
  if (name) {
    const mock = MOCKS[name] ?? MOCKS.rare;
    document.documentElement.classList.add("mock");
    mount(root, mockApi(mock, (text) => console.log(`[mock] ${text}`)), mock);
  } else {
    document.documentElement.classList.add("gallery");
    for (const key of Object.keys(MOCKS)) {
      const card = el("figure", "card");
      card.append(el("figcaption", undefined, key), el("iframe", undefined, undefined, { src: `?mock=${key}`, title: key, loading: "lazy", width: payloadOf(MOCKS[key]).wide ? 800 : 440, height: 640 }));
      root.append(card);
    }
  }
}
