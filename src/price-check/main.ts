// The Price Check window (spec 0004): shows the Item of the last hotkey
// press with its Search Rows and the cheapest Listings. Runs inside Tauri
// (window `price-check`) or standalone in a browser with mocks:
// price-check.html = gallery of every state, price-check.html?mock=<name> = one.
//
// Contract with the Rust side (price_check.rs): the event `price-check://item`
// starts a check ({ itemText, league, listings }); `get_price_check` returns
// the last one for a page that loaded late; `price-check://closed` says the
// window was hidden. The page reports its height, asks for the keyboard when
// a number field is clicked, and asks to be closed.
import { tauri, tauriApi, type Api, type CheckPayload } from "./api";
import { MOCKS, mockApi } from "./mocks";
import {
  ITEM_STATES,
  ageLabel,
  applyPreset,
  bounds,
  groupsOf,
  newCheck,
  priceLabel,
  queryOf,
  refusal,
  rowLabel,
  setBound,
  siteQueryOf,
  step,
  tickAll,
  tickedCount,
  tiersOf,
  toggle,
  usefulItemLevel,
  type Check,
  type Preset,
  type SearchRarity,
  type StateChoice,
  type TradeRow,
} from "./model";
import { PriceSearch, type Listing } from "./search";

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

const RARITY_CLASS: Record<string, string> = { Normal: "normal", Magic: "magic", Rare: "rare", Unique: "unique" };
const NOTICES = {
  unsupported: "Price Check does not support this kind of item yet.",
  "unknown-base": "This item's base type is unknown, so no search was sent.",
  "no-league": "No league chosen: pick one in Settings.",
};

function mount(root: HTMLElement, api: Api): void {
  let check: Check | null = null;
  let payload: CheckPayload | null = null;
  const expanded = new Set<string>();
  const panel = el("div", "panel");
  const head = el("header", "head");
  const body = el("div", "body");
  const rowsBox = el("div", "rows-box");
  const filtersBox = el("div", "filters");
  const actionsBox = el("div", "actions");
  const resultsBox = el("div", "results");
  body.append(rowsBox, filtersBox, actionsBox, resultsBox);
  panel.append(head, body);
  root.append(panel);

  const search = new PriceSearch(api, () => renderResults());
  let countdown: number | undefined;

  const canSearch = () => !!check && !refusal(check) && !!payload?.league.trim();
  const runSearch = () => {
    if (check && payload && !refusal(check)) void search.run(payload.league, queryOf(check), payload.listings);
  };

  function start(p: CheckPayload): void {
    const next = newCheck(p.itemText, { rare: p.firstTicks ?? "keyStats", magic: p.firstTicksMagic ?? "base" });
    if (!next) return;
    payload = p;
    check = next;
    expanded.clear();
    panel.className = `panel rarity-${RARITY_CLASS[next.item.rarity] ?? "normal"}`;
    // In the Panel Slot the window is as tall as the game and the panel fills it.
    document.documentElement.classList.toggle("docked", p.position === "panel");
    renderHead();
    renderRows();
    renderFilters();
    renderActions();
    if (refusal(next)) search.clear();
    else runSearch();
    body.scrollTop = 0;
  }

  function renderHead(): void {
    const item = check!.item;
    const title = el("div", "title");
    if (item.name) title.append(el("div", "name", item.name));
    title.append(el("div", item.name ? "base" : "name", item.baseType));
    const meta = [item.itemLevel ? `Item level ${item.itemLevel}` : "", item.corrupted ? "Corrupted" : "", payload?.league ?? ""].filter(Boolean).join(" · ");
    if (meta) title.append(el("div", "meta", meta));
    const close = el("button", "close", "×", { type: "button", title: "Close (Esc)", "aria-label": "Close" });
    close.addEventListener("click", () => api.close());
    if (payload?.crafting) {
      const craft = el("button", "craft", "Craft", { type: "button", title: "Open this item in the Crafting window" });
      craft.addEventListener("click", () => {
        api.log("price check: craft button clicked");
        api.openCrafting().catch((e) => api.log(`price check: craft button failed: ${e}`));
      });
      head.replaceChildren(title, craft, close);
    } else head.replaceChildren(title, close);
  }

  /** The preset buttons and every Search Row. Rebuilt when ticks change as a whole. */
  function renderRows(): void {
    const c = check!;
    rowsBox.replaceChildren();
    const why = refusal(c);
    if (why) {
      rowsBox.append(el("div", "notice", NOTICES[why]));
      return;
    }
    const presets = el("div", "presets");
    const preset = (id: Preset, label: string) => {
      const b = el("button", c.preset === id ? "chip on" : "chip", label, { type: "button", "aria-pressed": c.preset === id ? "true" : "false" });
      b.addEventListener("click", () => {
        applyPreset(c, id);
        api.log(`price check: preset ${id}, ${tickedCount(c)} rows ticked`);
        renderRows();
        renderFilters();
        renderResults();
      });
      return b;
    };
    const all = (on: boolean, label: string) => {
      const b = el("button", "chip plain", label, { type: "button", title: on ? "Tick all" : "Untick all" });
      b.addEventListener("click", () => {
        tickAll(c, on);
        renderRows();
        renderResults();
      });
      return b;
    };
    presets.append(preset("keyStats", "Key stats"), preset("similar", "Similar"), preset("exact", "Exact"), preset("base", "Base item"), el("span", "spacer"), all(true, "All"), all(false, "None"));
    rowsBox.append(presets);
    for (const group of groupsOf(c)) {
      rowsBox.append(el("h3", undefined, group.title));
      for (const r of group.rows) rowsBox.append(renderRow(c, r));
    }
    if (c.found.unknown.length) {
      rowsBox.append(el("h3", undefined, "Unknown modifiers"));
      for (const line of c.found.unknown) rowsBox.append(el("div", "row unknown", line, { title: "The trade site does not know this modifier, so it is not searched." }));
    }
  }

  function renderRow(c: Check, r: TradeRow): HTMLElement {
    const pick = c.picks[r.key] ?? { checked: false };
    const row = el("div", pick.checked ? "row on" : "row");
    const id = `row-${r.key}`;
    const box = el("input", undefined, undefined, { type: "checkbox", id, checked: pick.checked });
    box.addEventListener("change", () => {
      toggle(c, r);
      row.replaceWith(renderRow(c, r));
      renderResults();
    });
    const label = el("label", "label", rowLabel(r), { for: id, title: r.label });
    const tiers = el("span", "tiers");
    for (const t of tiersOf(c, r)) tiers.append(el("span", `tier t${Math.min(t, 6)}`, `T${t}`));
    row.append(box, label, tiers);
    if (r.flag) return row;

    const field = (bound: "min" | "max") => {
      const value = pick[bound];
      const input = el("input", "num", undefined, { type: "text", inputmode: "decimal", placeholder: bound, "aria-label": `${bound} of ${rowLabel(r)}`, value: value ?? "" });
      // The window never takes the game's keyboard by itself: ask for it here.
      input.addEventListener("pointerdown", () => api.focus());
      input.addEventListener("input", () => {
        setBound(c, r, bound, input.value);
        box.checked = true;
        row.classList.add("on");
        if (bound === "min") syncSlider();
        renderResults();
      });
      return input;
    };
    const min = field("min");
    const max = field("max");
    row.append(min, max);

    const range = bounds(c, r);
    let slider: HTMLInputElement | undefined;
    const syncSlider = () => {
      if (!slider || !range) return;
      const v = c.picks[r.key]?.min ?? r.value;
      slider.value = String(v);
      const share = range[1] === range[0] ? 100 : ((Math.min(range[1], Math.max(range[0], v)) - range[0]) / (range[1] - range[0])) * 100;
      slider.style.setProperty("--fill", `${share}%`);
    };
    if (range && pick.checked) {
      slider = el("input", "slider", undefined, { type: "range", min: range[0], max: range[1], step: step(r), "aria-label": `Minimum of ${rowLabel(r)}` });
      slider.addEventListener("input", () => {
        setBound(c, r, "min", slider!.value);
        min.value = slider!.value;
        syncSlider();
        renderResults();
      });
      syncSlider();
      row.append(slider);
    }
    return row;
  }

  /** A chip that steps through its choices on each click (no drop-down: the
   *  window does not take the focus, and a drop-down would need it). */
  function cycle<T extends string>(name: string, choices: [T, string][], current: () => T, set: (value: T) => void): HTMLElement {
    const b = el("button", "chip", undefined, { type: "button" });
    const show = () => {
      const [value, text] = choices.find(([v]) => v === current()) ?? choices[0];
      b.textContent = text;
      b.classList.toggle("on", value !== choices[0][0]);
      b.title = `${name}: click to change`;
    };
    b.addEventListener("click", () => {
      const i = choices.findIndex(([v]) => v === current());
      set(choices[(i + 1) % choices.length][0]);
      show();
      renderResults();
    });
    show();
    return b;
  }

  function renderFilters(): void {
    const c = check!;
    filtersBox.replaceChildren();
    if (refusal(c)) return;
    if (!c.found.unique) {
      const same = el("label", "check");
      const box = el("input", undefined, undefined, { type: "checkbox", checked: c.sameBase });
      box.addEventListener("change", () => {
        c.sameBase = box.checked;
        renderResults();
      });
      same.append(box, el("span", undefined, "Same base type"));
      const rarities: [SearchRarity, string][] = [["any", "Any rarity"], ["normal", "Normal only"], ["magic", "Magic only"], ["rare", "Rare only"]];
      filtersBox.append(same, cycle("Rarity", rarities, () => c.rarity, (v) => (c.rarity = v)));
      const level = usefulItemLevel(c.item);
      if (level !== undefined) {
        const levels: ["any" | "min", string][] = [["any", "Item level: any"], ["min", `Item level ≥ ${level}`]];
        filtersBox.append(cycle("Item level", levels, () => (c.minItemLevel === undefined ? "any" : "min"), (v) => (c.minItemLevel = v === "min" ? level : undefined)));
      }
    }
    for (const state of ITEM_STATES) {
      const choices: [StateChoice, string][] = [["any", `${state.label}: any`], ["true", `${state.label}: yes`], ["false", `${state.label}: no`]];
      filtersBox.append(cycle(state.label, choices, () => c.states[state.id], (v) => (c.states[state.id] = v)));
    }
  }

  function renderActions(): void {
    actionsBox.replaceChildren();
    if (!check || refusal(check)) return;
    const go = el("button", "primary", "Search", { type: "button", id: "search" });
    go.addEventListener("click", runSearch);
    const site = el("button", undefined, "Trade site ↗", { type: "button", id: "site", title: "Open this search on pathofexile.com" });
    site.addEventListener("click", () => {
      if (check && payload) void api.openTradeSite(payload.league, siteQueryOf(check)).catch((e) => showError(String(e)));
    });
    actionsBox.append(go, site, el("span", "ticked", ""));
  }

  let lastError = "";
  function showError(message: string): void {
    lastError = message;
    renderResults();
  }

  /** The Listings and the notices in their place; also keeps the buttons in step. */
  function renderResults(): void {
    window.clearTimeout(countdown);
    resultsBox.replaceChildren();
    if (!check) return;
    const go = actionsBox.querySelector<HTMLButtonElement>("#search");
    const site = actionsBox.querySelector<HTMLButtonElement>("#site");
    const ticked = actionsBox.querySelector<HTMLElement>(".ticked");
    const wait = search.waitSeconds();
    if (go) go.disabled = !canSearch() || search.loading || wait > 0;
    if (site) site.disabled = !canSearch();
    if (ticked) ticked.textContent = `${tickedCount(check)} ticked`;
    if (refusal(check)) return;

    if (!payload?.league.trim()) resultsBox.append(el("div", "notice", NOTICES["no-league"]));
    else if (wait > 0) {
      resultsBox.append(el("div", "notice warn", `Trade site limit reached: wait ${wait} s.`, { role: "status" }));
      countdown = window.setTimeout(renderResults, 1000);
    } else if (search.notice.kind === "error") resultsBox.append(el("div", "notice error", search.notice.message, { role: "alert" }));
    if (lastError) {
      resultsBox.append(el("div", "notice error", lastError, { role: "alert" }));
      lastError = "";
    }

    if (check.preset === "keyStats" && tickedCount(check) === 0) resultsBox.append(el("div", "notice", "Nothing ticked: tick what matters on this item."));

    const r = search.results;
    const stale = search.stale(queryOf(check));
    if (search.loading && !r) resultsBox.append(el("div", "notice", "Searching…", { role: "status" }));
    if (!r) return;
    if (stale) resultsBox.append(el("div", "notice warn", "The ticks changed: press Search."));
    if (!r.listings.length && !search.loading) {
      // After an error nothing is known about the Listings: the error says it all.
      if (search.notice.kind !== "error") resultsBox.append(el("div", "notice", r.total ? "No priced listings among the first results." : "No listings found."));
      return;
    }
    const list = el("div", stale ? "listings stale" : "listings");
    const now = Date.now();
    for (const l of r.listings) list.append(renderListing(l, now));
    resultsBox.append(list);
    const foot = el("div", "foot");
    foot.append(el("span", "muted", `Showing ${r.listings.length} of ${r.total}`));
    if (search.loading) foot.append(el("span", "muted", "Loading…"));
    else if (search.hasMore()) {
      const more = el("button", undefined, "Load 10 more", { type: "button", disabled: wait > 0 });
      more.addEventListener("click", () => void search.more());
      foot.append(more);
    }
    resultsBox.append(foot);
  }

  function renderListing(l: Listing, now: number): HTMLElement {
    const open = expanded.has(l.id);
    const wrap = el("div", open ? "listing open" : "listing");
    const line = el("button", "line", undefined, { type: "button", "aria-expanded": open ? "true" : "false", title: "Show this listing's modifiers" });
    line.append(
      el("span", `price cur-${l.currency}`, priceLabel(l.amount, l.currency)),
      el("span", "ilvl", l.ilvl ? `ilvl ${l.ilvl}` : ""),
      el("span", "seller", l.seller + (l.corrupted ? " · corrupted" : "")),
      el("span", "age", ageLabel(l.indexed, now)),
    );
    line.addEventListener("click", () => {
      if (!expanded.delete(l.id)) expanded.add(l.id);
      wrap.replaceWith(renderListing(l, now));
    });
    wrap.append(line);
    if (open && l.item) {
      const detail = el("div", "detail");
      const name = [l.item.name, l.item.base].filter(Boolean).join(", ");
      if (name) detail.append(el("div", "detail-name", name));
      if (l.item.properties.length) detail.append(el("div", "muted", l.item.properties.join(" · ")));
      for (const section of l.item.sections) {
        for (const mod of section.lines) {
          const m = el("div", `mod ${section.kind}`);
          if (mod.tier) m.append(el("span", "tier", mod.tier));
          m.append(el("span", undefined, mod.text));
          detail.append(m);
        }
      }
      wrap.append(detail);
    }
    return wrap;
  }

  window.addEventListener("keydown", (e) => {
    if (e.key === "Escape") api.close();
  });
  // The panel is capped at the window's height, so report what the content
  // needs, not what it got: the Rust side fits the window to it.
  const sizes = new ResizeObserver(() => api.reportSize(Math.ceil(head.offsetHeight + body.scrollHeight + 2)));
  for (const part of [head, rowsBox, filtersBox, actionsBox, resultsBox]) sizes.observe(part);
  // Script errors go to the app's log file, where they can be traced.
  window.addEventListener("error", (e) => api.log(`script error: ${e.message} (${e.filename}:${e.lineno})`));
  window.addEventListener("unhandledrejection", (e) => api.log(`unhandled rejection: ${String(e.reason)}`));
  api.onItem(start);
  api.onClosed(() => search.clear());
  void api.initial().then((p) => {
    if (p && !check) start(p);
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
    mount(root, mockApi(mock, (text) => console.info(`[mock] ${text}`)));
    if (mock.thenUntick) {
      setTimeout(() => root.querySelector<HTMLInputElement>(".row.on input[type=checkbox]")?.click(), 600);
    }
  } else {
    document.documentElement.classList.add("gallery");
    for (const key of Object.keys(MOCKS)) {
      const frame = el("figure", "frame");
      frame.append(el("figcaption", undefined, key), el("iframe", undefined, undefined, { src: `price-check.html?mock=${key}`, title: key, loading: "lazy" }));
      root.append(frame);
    }
  }
}
