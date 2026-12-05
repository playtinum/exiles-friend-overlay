// Overlay: one window per enabled Module (XP Penalty, Act Timer); each window
// shows only its own Module's badge. Runs inside Tauri (window.__TAURI__) or
// standalone in a browser for UI work (mock mode: index.html = gallery of all
// states, index.html?mock=<name> = one state with both Module windows).
//
// Contract with the Rust side (see overlay.rs): after registering its event
// listeners the page calls `get_overlay_window` once and gets
// { module, row, visible, edit, hold }; events that arrive later win:
// `view-model` (this Module's row), `overlay-visible`, `edit-mode`,
// `hotkey-hold` (Act Timer only).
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
  const live = createLiveBadge(container);
  const seen = { row: false, visible: false, edit: false, hold: false };
  // Listen only to events sent to this window: a plain `event.listen` also
  // hears what the Rust side sends to the other Module's window.
  const current = tauri.webviewWindow.getCurrentWebviewWindow();
  const listen = (name, handler) => current.listen(name, handler);
  Promise.all([
    listen("overlay-visible", (e) => {
      seen.visible = true;
      setVisible(e.payload);
      live.visibilityChanged();
    }),
    listen("edit-mode", (e) => {
      seen.edit = true;
      setEdit(e.payload);
    }),
    listen("hotkey-hold", (e) => {
      seen.hold = true;
      live.setHold(e.payload);
    }),
    listen("view-model", (e) => {
      seen.row = true;
      live.setRow(e.payload);
    }),
  ])
    .then(() => tauri.core.invoke("get_overlay_window"))
    .then((w) => {
      // Events that already arrived are newer than this answer.
      if (!seen.row) live.setRow(w.row);
      live.setModule(w.module);
      if (!seen.visible) setVisible(w.visible);
      if (!seen.edit) setEdit(w.edit);
      if (!seen.hold) live.setHold(w.hold);
      live.visibilityChanged();
    })
    .catch((e) => console.error("Exiles Friend Overlay:", e));
} else {
  // Mock mode (dev only, never inside Tauri). A mock holds the rows of both
  // Modules (null = off), `_hold` simulates hotkey-hold, `_edit` the move
  // hotkey.
  const name = new URLSearchParams(location.search).get("mock");
  if (name) {
    // Both Module windows at their default places, one badge each.
    const vm = MOCKS[name] || { xpPenalty: XP_WAITING, actTimer: null };
    setEdit(vm._edit);
    container.remove();
    for (const module of MODULES) {
      const win = document.createElement("div");
      win.className = "rows mock-window";
      document.body.appendChild(win);
      const live = createLiveBadge(win);
      live.setRow(vm[module]);
      live.setModule(module);
      if (module === "actTimer" && vm._hold) live.setHold(vm._hold);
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
      // Each Module window as its own 560 × 42 frame, stacked at their
      // default distance (one row pitch, overlapping in the margins).
      const stack = document.createElement("div");
      stack.className = "gallery-stack";
      for (const module of MODULES) {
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
