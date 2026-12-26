// Overlay: one window per enabled Module (XP Penalty, Act Timer), each showing
// only its own Module's badge, or, with grouping on (spec 0003), one Group
// window showing every enabled Module's badge. Runs inside Tauri
// (window.__TAURI__) or standalone in a browser for UI work (mock mode:
// index.html = gallery of all states, index.html?mock=<name> = one state).
//
// Contract with the Rust side (see overlay.rs): after registering its event
// listeners the page calls `get_overlay_window` once and gets
// { module, row, visible, edit, hold } (a Module window) or
// { group: { direction, align, rows: [{ module, row }] }, visible, edit, hold }
// (the Group window); events that arrive later win: `view-model` (the row, or
// the group), `overlay-visible`, `edit-mode`, `hotkey-hold` (Act Timer and
// Group window). The Group window reports its box's size with
// `report_group_size` whenever it changes; the window is fitted to it.
import { MOCKS } from "./mocks.js";
import { timerRowParts } from "./timer-format.js";

const tauri = window.__TAURI__;
const WAITING_MESSAGE = "Waiting for Path of Exile 2";
const STATES = ["neutral", "green", "yellow", "red"];
// Hold feedback appears 150 ms into a 1000 ms hold; the bar fills the rest.
const HOLD_SHOWN_AT_MS = 150;
const HOLD_FIRES_AT_MS = 1000;
// The Module windows in their default top-to-bottom order.
const MODULES = ["xpPenalty", "actTimer"];

function xpPercent(m) {
  let p = Math.round(m * 100);
  if (m < 1 && p >= 100) p = 99; // never claim 100 % when penalised
  if (p < 1) p = 1; // never show 0 %
  return p;
}

function span(parent, cls, text) {
  const s = document.createElement("span");
  s.setAttribute("data-tauri-drag-region", "");
  if (cls) s.className = cls;
  s.textContent = text;
  parent.appendChild(s);
  return s;
}

function addSegments(el, segs) {
  segs.forEach(([cls, text], i) => {
    if (i > 0) span(el, "sep", "·");
    span(el, cls, text);
  });
}

// The XP Penalty badge (spec 0001's badge). Data goes in via textContent only.
function renderXp(el, vm) {
  vm = vm || {};
  const state = vm.message ? "neutral" : STATES.includes(vm.state) ? vm.state : "neutral";
  el.className = "badge xp-row state-" + state;
  el.replaceChildren();
  span(el, "dot", "");
  if (vm.message) {
    span(el, "area", vm.message);
    return;
  }
  const segs = []; // [class, text]
  if (vm.areaName) segs.push(["area", vm.areaName]);
  if (!vm.isTown) {
    if (vm.areaLevel != null) {
      segs.push(["num", "Area " + vm.areaLevel]);
      segs.push(["num", vm.characterLevel != null ? "Lvl " + vm.characterLevel : "Lvl ?"]);
    }
    if (vm.safeZone) segs.push(["num muted", "Safe " + vm.safeZone.min + "–" + vm.safeZone.max]);
    if (vm.recommendedLevel != null) {
      segs.push(["num muted" + (vm.belowRecommended ? " rec-low" : ""), "Rec " + vm.recommendedLevel]);
    }
    if (vm.xpMultiplier != null) segs.push(["num xp", "XP " + xpPercent(vm.xpMultiplier) + " %"]);
  }
  addSegments(el, segs);
}

// The Act Timer badge. `hold` = { kind: "reset" | "finish", since: ms } or null.
function renderTimer(el, row, hold, sinceMs) {
  const r = timerRowParts(row, hold && hold.kind, sinceMs);
  el.className = "badge timer-row state-" + r.state + (r.hold ? " holding" : "");
  el.replaceChildren();
  span(el, "dot", "");
  addSegments(el, r.parts);
  if (r.hold) {
    const bar = span(el, "hold-bar", "");
    // Continue the fill where it is, even when the badge is re-rendered.
    const elapsed = hold.since == null ? 0 : Math.max(0, performance.now() - hold.since);
    bar.style.animationDelay = -Math.min(elapsed, HOLD_FIRES_AT_MS - HOLD_SHOWN_AT_MS) + "ms";
  }
}

// Renders one Module's badge into `container` (its window's content); a
// Module that is off (row null) shows nothing. Returns the badge or null.
function renderModule(container, module, row, hold, sinceMs) {
  container.replaceChildren();
  if (!row) return null;
  const el = document.createElement("div");
  el.setAttribute("data-tauri-drag-region", "");
  if (module === "actTimer") renderTimer(el, row, hold, sinceMs);
  else renderXp(el, row);
  container.appendChild(el);
  return el;
}

// The XP Penalty badge before the Rust side has answered.
const XP_WAITING = {
  areaName: null, areaLevel: null, characterLevel: null, safeZone: null, xpMultiplier: null,
  recommendedLevel: null, belowRecommended: false, isTown: false, state: "neutral", message: WAITING_MESSAGE,
};

// One live Module window (Tauri, or one window of a mock): its Module, row,
// when the row arrived, the hold feedback, and the once-per-second tick.
function createLiveBadge(container) {
  let module = null; // unknown until the Rust side says
  let row = null;
  let receivedAt = performance.now();
  let hold = null;
  let badge = null;
  let tick = null;

  function hidden() {
    return document.body.classList.contains("hidden");
  }

  function render() {
    badge = module ? renderModule(container, module, row, hold, performance.now() - receivedAt) : null;
    schedule();
  }

  function renderTimerOnly() {
    if (module === "actTimer" && badge && row) renderTimer(badge, row, hold, performance.now() - receivedAt);
  }

  // Re-render the timer once per second while running and visible, aligned
  // to the Act Time's next whole second.
  function schedule() {
    clearTimeout(tick);
    tick = null;
    if (module !== "actTimer" || !row || row.status !== "running" || hold || hidden()) return;
    const since = performance.now() - receivedAt;
    const delay = 1000 - ((row.actMs + since) % 1000) + 5;
    tick = setTimeout(() => {
      renderTimerOnly();
      schedule();
    }, delay);
  }

  return {
    setModule(next) {
      module = next;
      render();
    },
    setRow(next) {
      row = next || null;
      receivedAt = performance.now();
      render();
    },
    setHold(kind) {
      hold = kind ? { kind, since: performance.now() } : null;
      renderTimerOnly();
      schedule();
    },
    visibilityChanged() {
      renderTimerOnly();
      schedule();
    },
    dispose() {
      clearTimeout(tick);
      tick = null;
    },
  };
}

// The Group window's content (spec 0003): every enabled Module's badge in
// one box, in order, stacked or side by side, 6 px apart. Each Module keeps
// its live badge (ticking, hold feedback) across updates. `onSize(w, h)`
// hears the box's size in CSS pixels whenever it changes (the Rust side
// fits the window to it).
function createGroup(container, onSize) {
  const box = document.createElement("div");
  box.className = "group dir-vertical align-left";
  box.setAttribute("data-tauri-drag-region", "");
  container.appendChild(box);
  const slots = new Map(); // module -> { slot, live }
  let hold = null;
  let reported = null;

  function report() {
    if (!onSize) return;
    const r = box.getBoundingClientRect();
    const size = [Math.ceil(r.width), Math.ceil(r.height)];
    if (reported && reported[0] === size[0] && reported[1] === size[1]) return;
    reported = size;
    onSize(size[0], size[1]);
  }
  if (onSize && window.ResizeObserver) new ResizeObserver(report).observe(box);

  return {
    // `group` = { direction, align, rows: [{ module, row }] }.
    setContent(group) {
      group = group || { rows: [] };
      box.className = "group dir-" + (group.direction === "horizontal" ? "horizontal" : "vertical") +
        " align-" + (group.align === "right" ? "right" : "left");
      const present = new Set();
      for (const { module, row } of group.rows || []) {
        if (!MODULES.includes(module) || present.has(module)) continue;
        present.add(module);
        let s = slots.get(module);
        if (!s) {
          const slot = document.createElement("div");
          slot.className = "slot";
          const live = createLiveBadge(slot);
          live.setModule(module);
          if (module === "actTimer" && hold) live.setHold(hold);
          s = { slot, live };
          slots.set(module, s);
        }
        s.live.setRow(row);
        box.appendChild(s.slot); // (re)appending puts the slots in order
      }
      for (const [module, s] of slots) {
        if (present.has(module)) continue;
        s.live.dispose();
        s.slot.remove();
        slots.delete(module);
      }
      report();
    },
    setHold(kind) {
      hold = kind || null;
      const s = slots.get("actTimer");
      if (s) s.live.setHold(hold);
    },
    visibilityChanged() {
      for (const s of slots.values()) s.live.visibilityChanged();
    },
  };
}

// A mock's group content, as the Rust side would send it: the rows of the
// Modules that are on, in the mock's order.
function mockGroup(vm) {
  const g = vm._group || {};
  const given = g.order || [];
  const order = given.concat(MODULES.filter((m) => !given.includes(m)));
  return {
    direction: g.direction || "vertical",
    align: g.align || "left",
    rows: order.filter((m) => vm[m]).map((module) => ({ module, row: vm[module] })),
  };
}

function setVisible(visible) {
  document.body.classList.toggle("hidden", !visible);
}

function setEdit(edit) {
  document.body.classList.toggle("edit", !!edit);
}

const container = document.getElementById("rows");


if (tauri) {
  // Hidden until the Rust side says otherwise: never show while the game is
  // not in front.
  setVisible(false);
  // What this window shows is known once `get_overlay_window` answered: one
  // Module's badge, or the Group (spec 0003). Events that arrive before
  // that are kept and win over the answer.
  let view = null;
  const latest = {};
  const seen = { row: false, visible: false, edit: false, hold: false };
  // Listen only to events sent to this window: a plain `event.listen` also
  // hears what the Rust side sends to the other Overlay windows.
  const current = tauri.webviewWindow.getCurrentWebviewWindow();
  const listen = (name, handler) => current.listen(name, handler);
  Promise.all([
    listen("overlay-visible", (e) => {
      seen.visible = true;
      setVisible(e.payload);
      if (view) view.visibilityChanged();
    }),
    listen("edit-mode", (e) => {
      seen.edit = true;
      setEdit(e.payload);
    }),
    listen("hotkey-hold", (e) => {
      seen.hold = true;
      latest.hold = e.payload;
      if (view) view.setHold(e.payload);
    }),
    listen("view-model", (e) => {
      seen.row = true;
      latest.payload = e.payload;
      if (view) view.setPayload(e.payload);
    }),
  ])
    .then(() => tauri.core.invoke("get_overlay_window"))
    .then((w) => {
      const grouped = w.group !== undefined;
      if (grouped) {
        // The Group window: the Rust side fits the window to the box.
        container.className = "group-host";
        const report = (width, height) =>
          tauri.core.invoke("report_group_size", { width, height }).catch((e) => console.error("Exiles Friend Overlay:", e));
        const group = createGroup(container, report);
        view = { setPayload: group.setContent, setHold: group.setHold, visibilityChanged: group.visibilityChanged };
      } else {
        const live = createLiveBadge(container);
        live.setModule(w.module);
        view = { setPayload: live.setRow, setHold: live.setHold, visibilityChanged: live.visibilityChanged };
      }
      // Events that already arrived are newer than this answer.
      view.setPayload(seen.row ? latest.payload : grouped ? w.group : w.row);
      if (!seen.visible) setVisible(w.visible);
      if (!seen.edit) setEdit(w.edit);
      view.setHold(seen.hold ? latest.hold : w.hold);
      view.visibilityChanged();
    })
    .catch((e) => console.error("Exiles Friend Overlay:", e));
} else {
  // Mock mode (dev only, never inside Tauri). A mock holds the rows of both
  // Modules (null = off), `_hold` simulates hotkey-hold, `_edit` the move
  // hotkey, `_group` = { direction, align, order } shows the Group window.
  const name = new URLSearchParams(location.search).get("mock");
  if (name) {
    const vm = MOCKS[name] || { xpPenalty: XP_WAITING, actTimer: null };
    setEdit(vm._edit);
    container.remove();
    if (vm._group) {
      // The Group window, sized like the real one: the box plus its margin.
      const win = document.createElement("div");
      win.className = "group-host mock-window";
      document.body.appendChild(win);
      const group = createGroup(win, null);
      if (vm._hold) group.setHold(vm._hold);
      group.setContent(mockGroup(vm));
    } else {
      // Both Module windows at their default places, one badge each.
      for (const module of MODULES) {
        const win = document.createElement("div");
        win.className = "rows mock-window";
        document.body.appendChild(win);
        const live = createLiveBadge(win);
        live.setRow(vm[module]);
        live.setModule(module);
        if (module === "actTimer" && vm._hold) live.setHold(vm._hold);
      }
    }
  } else {
    document.body.classList.add("gallery");
    container.remove();
    const wrap = document.createElement("div");
    wrap.className = "gallery-list";
    const live = [];
    const started = performance.now();
    for (const [key, vm] of Object.entries(MOCKS)) {
      const entry = document.createElement("div");
      entry.className = "gallery-row";
      const label = document.createElement("div");
      label.className = "gallery-label";
      label.textContent = key;
      const stack = document.createElement("div");
      stack.className = "gallery-stack";
      if (vm._group && MODULES.some((m) => vm[m])) {
        // The Group window as one frame, exactly as large as the window
        // would be fitted (box + 6 px margin).
        const frame = document.createElement("div");
        frame.className = "gallery-frame group-frame" + (vm._edit ? " edit" : "");
        frame.title = "group";
        stack.appendChild(frame);
        const group = createGroup(frame, null);
        if (vm._hold) group.setHold(vm._hold);
        group.setContent(mockGroup(vm));
      } else {
        // Each Module window as its own 560 × 42 frame, stacked at their
        // default distance (one row pitch, overlapping in the margins).
        for (const module of vm._group ? [] : MODULES) {
          if (!vm[module]) continue;
          const frame = document.createElement("div");
          frame.className = "gallery-frame" + (vm._edit ? " edit" : "");
          frame.title = module;
          const rowsEl = document.createElement("div");
          rowsEl.className = "rows";
          frame.appendChild(rowsEl);
          const hold = module === "actTimer" && vm._hold ? { kind: vm._hold, since: null } : null;
          const badge = renderModule(rowsEl, module, vm[module], hold, 0);
          if (module === "actTimer" && vm.actTimer.status === "running" && !hold) live.push([badge, vm.actTimer]);
          stack.appendChild(frame);
        }
      }
      if (!stack.children.length) {
        const none = document.createElement("div");
        none.className = "gallery-none";
        none.textContent = "no Overlay windows";
        stack.appendChild(none);
      }
      entry.append(label, stack);
      wrap.appendChild(entry);
    }
    document.body.appendChild(wrap);
    setInterval(() => {
      const since = performance.now() - started;
      for (const [el, timerRow] of live) renderTimer(el, timerRow, null, since);
    }, 1000);
  }
}