// Settings window (spec 0002, "Settings window"; Layout section: spec 0003). Runs inside Tauri
// (window.__TAURI__) or standalone in a browser with mocked data:
// settings.html?mock=<name> (see settings-mocks.js). All changes apply
// immediately. Data goes into the page via textContent only.
import { SETTINGS_MOCKS } from "./settings-mocks.js";
import { formatHms, timerRowParts } from "./timer-format.js";

const tauri = window.__TAURI__;
const $ = (id) => document.getElementById(id);
const CONFIRM_MS = 4000;

const mockName = new URLSearchParams(location.search).get("mock") || "default";
const invoke = (cmd, args) => tauri.core.invoke(cmd, args);
const api = tauri
  ? {
      get: () => invoke("get_settings"),
      setModule: (module, enabled) => invoke("set_module_enabled", { module, enabled }),
      setHotkey: (action, value) => invoke("set_hotkey", { action, value }),
      setLayout: (patch) => invoke("set_layout", { patch }),
      select: (name) => invoke("select_character", { name }),
      saveLevel: (level) => invoke("save_level", { level }),
      timer: (action, runId) => invoke("timer_action", { action, runId: runId == null ? null : runId }),
      assign: (runId, name) => invoke("assign_run", { runId, name }),
      deleteRun: (runId) => invoke("delete_run", { runId }),
      deleteUnfinished: () => invoke("delete_unfinished_runs"),
      close: () => invoke("close_settings"),
    }
  : {
      // Mock mode (dev only): log the call and succeed.
      get: async () => JSON.parse(JSON.stringify(SETTINGS_MOCKS[mockName] || SETTINGS_MOCKS.default)),
      setModule: async (...a) => console.log("mock set_module_enabled", ...a),
      setHotkey: async (action, value) => {
        console.log("mock set_hotkey", action, value);
        if (value.trim() && !/^((ctrl|shift|alt)\s*\+\s*)+([a-z0-9]|f\d{1,2})$/i.test(value.trim())) {
          throw "Use Ctrl, Shift or Alt plus one key, e.g. Ctrl+Shift+P.";
        }
        return value.trim().replace(/\s+/g, "").replace(/\b\w/g, (c) => c.toUpperCase());
      },
      setLayout: async (patch) => console.log("mock set_layout", patch),
      select: async (...a) => console.log("mock select_character", ...a),
      saveLevel: async (...a) => console.log("mock save_level", ...a),
      timer: async (...a) => console.log("mock timer_action", ...a),
      assign: async (...a) => console.log("mock assign_run", ...a),
      deleteRun: async (...a) => console.log("mock delete_run", ...a),
      deleteUnfinished: async () => console.log("mock delete_unfinished_runs"),
      close: async () => console.log("mock close_settings"),
    };

let model = null;
let receivedAt = performance.now();
let tick = null;
// Inline confirmations: key -> revert timer.
const armed = new Map();

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function showError(id, err) {
  const e = $(id);
  if (e) e.textContent = err ? String(err) : "";
}

function since() {
  return performance.now() - receivedAt;
}

function characterLabel(name, cls) {
  return name ? name + (cls ? " (" + cls + ")" : "") : "New Character";
}

// "2026-12-03T10:00:30" -> "2026-12-03 10:00"
function formatStart(iso) {
  return iso ? iso.slice(0, 10) + " " + iso.slice(11, 16) : "";
}

// Act Times with the running Act ticking (when `live`).
function liveActs(acts, row, live) {
  const add = live && row && row.status === "running" ? since() : 0;
  return acts.map((a) => ({ act: a.act, ms: a.ms + (a.act === row.act ? add : 0) }));
}

function total(acts) {
  return acts.reduce((t, a) => t + a.ms, 0);
}

// --- Inline confirmation (Reset, Delete) ------------------------------------

function isArmed(key) {
  return armed.has(key);
}

function disarm(key) {
  clearTimeout(armed.get(key));
  armed.delete(key);
}

// First click arms (the button shows `armedLabel`), a second click within
// 4 seconds runs `action`; otherwise it reverts.
function confirmClick(key, action) {
  if (isArmed(key)) {
    disarm(key);
    render();
    action();
    return;
  }
  armed.set(key, setTimeout(() => { armed.delete(key); render(); }, CONFIRM_MS));
  render();
}

function setButton(btn, label, enabled, armedLabel, key) {
  const on = key && isArmed(key);
  btn.textContent = on ? armedLabel : label;
  btn.classList.toggle("armed", !!on);
  btn.disabled = !enabled;
}

// --- Layout (spec 0003) -------------------------------------------------------

// Nominal widths (logical px) of the real badges, for the miniature: the
// XP Penalty badge is usually the wider one. Unknown Modules get a middle
// width, so the preview works for Modules added later.
const BADGE_WIDTHS = { xpPenalty: 380, actTimer: 250 };
const MINI_HEIGHT = 22;
const MINI_GAP = 4;
// While a miniature badge is dragged: { module, order (enabled, live) }.
let drag = null;

function setSegmented(group, value, disabled) {
  for (const b of group.querySelectorAll("button")) {
    b.setAttribute("aria-checked", String(b.dataset.value === value));
    b.disabled = disabled;
  }
}

// The enabled Modules in group order (what the group shows).
function enabledOrder(layout) {
  return layout.modules.filter((x) => x.enabled).map((x) => x.module);
}

// The full order with the enabled Modules rearranged as `enabled`; switched
// off Modules keep their places.
function fullOrder(layout, enabled) {
  const queue = enabled.slice();
  return layout.modules.map((x) => (x.enabled ? queue.shift() : x.module));
}

function renderLayout(m, locked) {
  const layout = m.layout;
  const grouped = layout.grouped;
  const section = $("layout-section");
  section.classList.toggle("grouped", grouped);
  const sw = $("group-enabled");
  sw.checked = grouped;
  sw.disabled = locked;
  $("layout-apart").hidden = grouped;
  $("layout-grouped").hidden = !grouped;
  if (!grouped) return;
  setSegmented($("direction"), layout.direction, locked);
  setSegmented($("align"), layout.align, locked);
  $("align").title = layout.direction === "horizontal"
    ? "Which edge of the group stays in place when a badge gets wider"
    : "Align the badges on this edge; it stays in place when a badge gets wider";
  renderPreview(layout, locked);
  const off = layout.modules.filter((x) => !x.enabled).map((x) => x.name);
  const canReorder = !locked && layout.modules.length - off.length > 1;
  const hint = [];
  if (off.length && off.length < layout.modules.length) hint.push(off.join(" and ") + (off.length > 1 ? " are" : " is") + " off and left out.");
  if (canReorder) hint.push("Drag a badge or use the arrows to change the order.");
  $("layout-hint").textContent = hint.join(" ");
  $("layout-hint").hidden = !hint.length;
}

function renderPreview(layout, locked) {
  const preview = $("layout-preview");
  const vertical = layout.direction !== "horizontal";
  preview.className = "preview align-" + layout.align + (locked ? " locked" : "");
  preview.replaceChildren();
  const order = drag ? drag.order : enabledOrder(layout);
  if (!order.length) {
    preview.appendChild(el("span", "preview-empty", "No Module is on, so the group has no window."));
    return;
  }
  const names = Object.fromEntries(layout.modules.map((x) => [x.module, x.name]));
  const widths = order.map((mod) => BADGE_WIDTHS[mod] || 300);
  // Scale the badge widths so the miniature fits the preview.
  const avail = Math.max(120, (preview.clientWidth || 444) - 24);
  const scale = vertical
    ? Math.min(0.5, avail / Math.max(...widths))
    : Math.min(0.5, (avail - MINI_GAP * (order.length - 1)) / widths.reduce((a, b) => a + b, 0));
  const box = el("div", "mini-group dir-" + (vertical ? "vertical" : "horizontal") + " align-" + layout.align);
  order.forEach((mod, i) => {
    const mini = el("div", "mini" + (drag && drag.module === mod ? " dragging" : ""));
    mini.dataset.module = mod;
    mini.setAttribute("role", "listitem");
    mini.style.width = Math.max(96, Math.round(widths[i] * scale)) + "px";
    mini.style.height = MINI_HEIGHT + "px";
    mini.append(el("span", "dot"), el("span", "name", names[mod] || mod));
    const moves = el("span", "moves");
    const earlier = el("button", null, vertical ? "↑" : "←");
    const later = el("button", null, vertical ? "↓" : "→");
    earlier.type = later.type = "button";
    earlier.setAttribute("aria-label", "Move " + (names[mod] || mod) + (vertical ? " up" : " left"));
    later.setAttribute("aria-label", "Move " + (names[mod] || mod) + (vertical ? " down" : " right"));
    earlier.disabled = locked || i === 0;
    later.disabled = locked || i === order.length - 1;
    earlier.addEventListener("click", () => moveModule(mod, -1));
    later.addEventListener("click", () => moveModule(mod, +1));
    moves.append(earlier, later);
    mini.appendChild(moves);
    box.appendChild(mini);
  });
  preview.appendChild(box);
}

// Saves a layout change. The model is updated right away, so the preview
// and the switch do not jump back until the Rust side confirms.
async function saveLayout(patch) {
  const before = JSON.parse(JSON.stringify(model.layout));
  if (patch.grouped != null) model.layout.grouped = patch.grouped;
  if (patch.direction) model.layout.direction = patch.direction;
  if (patch.align) model.layout.align = patch.align;
  if (patch.order) {
    const byId = Object.fromEntries(model.layout.modules.map((x) => [x.module, x]));
    model.layout.modules = patch.order.map((id) => byId[id]);
  }
  render();
  try {
    showError("layout-error", "");
    await api.setLayout(patch);
  } catch (err) {
    model.layout = before;
    render();
    showError("layout-error", err);
  }
}

// Mock mode: a Module switch also changes the Layout section's copy.
function setLayoutEnabled(mod, on) {
  const entry = model.layout.modules.find((x) => x.module === mod);
  if (entry) entry.enabled = on;
}

function moveModule(mod, step) {
  const order = enabledOrder(model.layout);
  const i = order.indexOf(mod);
  const j = i + step;
  if (i < 0 || j < 0 || j >= order.length) return;
  [order[i], order[j]] = [order[j], order[i]];
  saveLayout({ order: fullOrder(model.layout, order) }).then(() => {
    // Keep the keyboard focus on the moved badge's button.
    const mini = document.querySelector('.mini[data-module="' + mod + '"]');
    const buttons = mini ? mini.querySelectorAll(".moves button") : [];
    const target = buttons[step < 0 ? 0 : 1];
    if (target && !target.disabled) target.focus();
    else if (buttons.length) [...buttons].find((b) => !b.disabled)?.focus();
  });
}

// Dragging a miniature badge: it takes the place the pointer is over, live;
// releasing saves the new order.
function previewPointerDown(e) {
  if (e.button !== 0 || !model || model.configError || e.target.closest("button")) return;
  const mini = e.target.closest(".mini");
  if (!mini) return;
  e.preventDefault();
  drag = { module: mini.dataset.module, order: enabledOrder(model.layout), start: enabledOrder(model.layout) };
  $("layout-preview").setPointerCapture(e.pointerId);
  renderPreview(model.layout, false);
}

function previewPointerMove(e) {
  if (!drag) return;
  const vertical = model.layout.direction !== "horizontal";
  const pos = vertical ? e.clientY : e.clientX;
  const others = [...document.querySelectorAll(".mini")].filter((n) => n.dataset.module !== drag.module);
  let index = 0;
  for (const n of others) {
    const r = n.getBoundingClientRect();
    if (pos > (vertical ? r.top + r.height / 2 : r.left + r.width / 2)) index++;
  }
  const next = others.map((n) => n.dataset.module);
  next.splice(index, 0, drag.module);
  if (next.join() !== drag.order.join()) {
    drag.order = next;
    renderPreview(model.layout, false);
  }
}

function previewPointerUp() {
  if (!drag) return;
  const { order, start } = drag;
  drag = null;
  if (order.join() !== start.join()) saveLayout({ order: fullOrder(model.layout, order) });
  else renderPreview(model.layout, !!model.configError);
}

// --- Rendering ----------------------------------------------------------------

function fillCharacterSelect(select, characters, selected, placeholder) {
  if (document.activeElement === select) return;
  select.replaceChildren();
  if (selected == null && placeholder) {
    const o = el("option", null, placeholder);
    o.value = "";
    o.disabled = true;
    o.selected = true;
    select.appendChild(o);
  }
  for (const c of characters) {
    const o = el("option", null, c.name + " (" + c.class + ", level " + c.level + ")");
    o.value = c.name;
    o.selected = c.name === selected;
    select.appendChild(o);
  }
}

function renderRowText(target, row) {
  const r = timerRowParts(row, null, since());
  target.className = "row-text state-" + r.state;
  target.replaceChildren(el("span", "dot"));
  r.parts.forEach(([cls, text], i) => {
    if (i > 0) target.appendChild(el("span", "sep", "·"));
    target.appendChild(el("span", cls, text));
  });
}

function renderCurrentActs(target, currentRun, row) {
  target.replaceChildren();
  if (!currentRun) return;
  const acts = liveActs(currentRun.acts, row, true);
  for (const a of acts) {
    const line = el("div", "act-line" + (a.act === row.act ? " is-current" : ""));
    line.append(el("span", null, "Act " + a.act), el("span", "num", formatHms(a.ms)));
    target.appendChild(line);
  }
  const sum = el("div", "act-line total");
  sum.append(el("span", null, "Run"), el("span", "num", formatHms(total(acts))));
  target.appendChild(sum);
}

function historyTimes(entry, row) {
  const live = entry.status === "current";
  const acts = live ? liveActs(entry.acts, row, true) : entry.acts;
  const runMs = live ? total(acts) : entry.runMs;
  return { acts, runMs };
}

function renderHistoryTimes(target, entry, row) {
  const { acts, runMs } = historyTimes(entry, row);
  target.replaceChildren();
  for (const a of acts) {
    const s = el("span", "chip-time");
    s.append(el("span", "muted", "Act " + a.act + " "), el("span", "num", formatHms(a.ms)));
    target.appendChild(s);
  }
  const r = el("span", "chip-time is-run");
  r.append(el("span", "muted", "Run "), el("span", "num", formatHms(runMs)));
  target.appendChild(r);
}

function renderHistory(m) {
  const list = $("history");
  const scroll = list.scrollTop;
  list.replaceChildren();
  const history = m.actTimer.history || [];
  if (!history.length) {
    list.appendChild(el("p", "muted small empty", "No Runs yet."));
  }
  for (const h of history) {
    const item = el("div", "run status-" + h.status);
    const head = el("div", "run-head");
    head.append(
      el("span", "who", characterLabel(h.character, h.class)),
      el("span", "status", h.status),
      el("span", "muted small start", formatStart(h.startedAt)),
    );
    item.appendChild(head);
    const times = el("div", "run-times");
    if (h.status === "current") times.dataset.current = "1";
    renderHistoryTimes(times, h, m.actTimer.row);
    item.appendChild(times);
    if (h.status !== "current") {
      const buttons = el("div", "run-buttons");
      if (h.status === "unfinished") {
        const fin = el("button", "small-btn", "Finish");
        fin.type = "button";
        fin.addEventListener("click", () => run("history-error", () => api.timer("finish", h.runId)));
        buttons.appendChild(fin);
      }
      const del = el("button", "small-btn danger");
      del.type = "button";
      const key = "delete:" + h.runId;
      setButton(del, "Delete", true, "Really delete? Click again", key);
      del.addEventListener("click", () => confirmClick(key, () => run("history-error", () => api.deleteRun(h.runId))));
      buttons.appendChild(del);
      item.appendChild(buttons);
    }
    list.appendChild(item);
  }
  list.scrollTop = scroll;
}

function render() {
  const m = model;
  if (!m) return;
  const t = m.actTimer;
  const locked = !!m.configError;

  $("log-hint").hidden = m.clientLogFound;
  $("config-error").hidden = !m.configError;
  $("config-error").textContent = m.configError || "";

  renderLayout(m, locked);

  // XP Penalty
  const xpSwitch = $("xp-enabled");
  xpSwitch.checked = m.xpPenalty.enabled;
  xpSwitch.disabled = locked;
  $("xp-section").classList.toggle("off", !m.xpPenalty.enabled);
  const select = $("active-character");
  const noChars = !m.characters.length;
  $("no-characters").hidden = !noChars;
  select.hidden = noChars;
  fillCharacterSelect(select, m.characters, m.activeCharacter, "Select a Character");
  const active = m.characters.find((c) => c.name === m.activeCharacter);
  const level = $("level");
  if (document.activeElement !== level) level.value = active ? String(active.level) : "";
  level.disabled = !active;
  $("level-set").disabled = !active;

  // Act Timer
  const timerSwitch = $("timer-enabled");
  timerSwitch.checked = t.enabled;
  timerSwitch.disabled = locked;
  $("timer-section").classList.toggle("off", !t.enabled);
  const cr = t.currentRun;
  $("current-character").textContent = cr ? characterLabel(cr.character, cr.class) : "";
  renderRowText($("current-row"), t.row);
  renderCurrentActs($("current-acts"), cr, t.row);
  $("belongs-field").hidden = !cr;
  if (cr) fillCharacterSelect($("belongs-to"), m.characters, cr.character, "New Character");

  const a = t.actions;
  const pause = $("btn-pause");
  if (a.resume) setButton(pause, "Resume", true);
  else setButton(pause, "Pause", a.pause);
  const activeHasRun = t.history.some((h) => h.character && h.character === m.activeCharacter);
  const reset = $("btn-reset");
  if (activeHasRun || !m.activeCharacter) {
    setButton(reset, "Reset Run", a.reset, "Really reset? Click again", "reset");
    reset.classList.add("danger");
  } else {
    setButton(reset, "Start Run", a.startRun);
    reset.classList.remove("danger");
  }
  const finish = $("btn-finish");
  if (t.row.status === "finished") setButton(finish, "Undo Finish", a.undoFinish);
  else setButton(finish, "Finish Run", a.finish);

  for (const input of document.querySelectorAll("input.hotkey")) {
    input.disabled = locked;
    if (document.activeElement !== input && !input.classList.contains("invalid")) {
      input.value = t.hotkeys[input.dataset.action] || "";
    }
  }

  const unfinished = t.history.some((h) => h.status === "unfinished");
  setButton($("btn-delete-unfinished"), "Delete unfinished Runs", unfinished, "Really delete all? Click again", "delete-unfinished");
  renderHistory(m);
  schedule();
}

// The running parts tick once per second.
function renderLive() {
  const m = model;
  if (!m) return;
  const t = m.actTimer;
  renderRowText($("current-row"), t.row);
  renderCurrentActs($("current-acts"), t.currentRun, t.row);
  const cur = document.querySelector('.run-times[data-current="1"]');
  const entry = t.history.find((h) => h.status === "current");
  if (cur && entry) renderHistoryTimes(cur, entry, t.row);
}

function schedule() {
  clearTimeout(tick);
  tick = null;
  const row = model && model.actTimer.row;
  if (!row || row.status !== "running") return;
  const delay = 1000 - ((row.actMs + since()) % 1000) + 5;
  tick = setTimeout(() => { renderLive(); schedule(); }, delay);
}

function setModel(m) {
  model = m;
  receivedAt = performance.now();
  render();
}

// Runs a command; shows its error next to the control (`errorId`).
async function run(errorId, fn) {
  showError(errorId, "");
  try {
    return await fn();
  } catch (err) {
    showError(errorId, err);
    return undefined;
  }
}

// --- Events -------------------------------------------------------------------

$("group-enabled").addEventListener("change", (e) => saveLayout({ grouped: e.target.checked }));
for (const [id, key] of [["direction", "direction"], ["align", "align"]]) {
  $(id).addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (!b || b.disabled || !model || model.layout[key] === b.dataset.value) return;
    saveLayout({ [key]: b.dataset.value });
  });
}
$("layout-preview").addEventListener("pointerdown", previewPointerDown);
$("layout-preview").addEventListener("pointermove", previewPointerMove);
$("layout-preview").addEventListener("pointerup", previewPointerUp);
$("layout-preview").addEventListener("pointercancel", previewPointerUp);
window.addEventListener("resize", () => model && model.layout.grouped && renderPreview(model.layout, !!model.configError));

$("xp-enabled").addEventListener("change", async (e) => {
  const on = e.target.checked;
  try {
    showError("xp-enabled-error", "");
    await api.setModule("xpPenalty", on);
    if (!tauri) { model.xpPenalty.enabled = on; setLayoutEnabled("xpPenalty", on); render(); }
  } catch (err) {
    e.target.checked = !on;
    showError("xp-enabled-error", err);
  }
});

$("timer-enabled").addEventListener("change", async (e) => {
  const on = e.target.checked;
  try {
    showError("timer-enabled-error", "");
    await api.setModule("actTimer", on);
    if (!tauri) { model.actTimer.enabled = on; setLayoutEnabled("actTimer", on); render(); }
  } catch (err) {
    e.target.checked = !on;
    showError("timer-enabled-error", err);
  }
});

$("active-character").addEventListener("change", (e) => {
  const name = e.target.value;
  e.target.blur();
  run("level-error", () => api.select(name));
});

$("belongs-to").addEventListener("change", (e) => {
  const name = e.target.value;
  const cr = model && model.actTimer.currentRun;
  e.target.blur();
  if (cr && name) run("timer-error", () => api.assign(cr.runId, name));
});

function parseLevel(text) {
  text = text.trim();
  if (!/^\d+$/.test(text)) return null;
  const n = Number(text);
  return n >= 1 && n <= 100 ? n : null;
}

async function saveLevel() {
  const input = $("level");
  const level = parseLevel(input.value);
  if (level == null) {
    input.classList.add("invalid");
    showError("level-error", "Enter a level from 1 to 100.");
    return;
  }
  input.classList.remove("invalid");
  const ok = await run("level-error", async () => { await api.saveLevel(level); return true; });
  if (ok) input.blur();
}

$("level-set").addEventListener("click", saveLevel);
$("level").addEventListener("keydown", (e) => {
  if (e.key === "Enter") saveLevel();
});
$("level").addEventListener("input", () => {
  $("level").classList.remove("invalid");
  showError("level-error", "");
});

$("btn-pause").addEventListener("click", () => {
  const resume = model && model.actTimer.actions.resume;
  run("timer-error", () => api.timer(resume ? "resume" : "pause"));
});
$("btn-reset").addEventListener("click", () => {
  if ($("btn-reset").textContent === "Start Run") {
    run("timer-error", () => api.timer("startRun"));
    return;
  }
  confirmClick("reset", () => run("timer-error", () => api.timer("reset")));
});
$("btn-finish").addEventListener("click", () => {
  const undo = model && model.actTimer.row.status === "finished";
  run("timer-error", () => api.timer(undo ? "undoFinish" : "finish"));
});
$("btn-delete-unfinished").addEventListener("click", () => {
  confirmClick("delete-unfinished", () => run("history-error", () => api.deleteUnfinished()));
});

// Hotkey fields: Enter or leaving the field validates and saves.
for (const input of document.querySelectorAll("input.hotkey")) {
  const action = input.dataset.action;
  const errorId = "hk-" + action + "-error";
  const commit = async () => {
    const current = model ? model.actTimer.hotkeys[action] || "" : "";
    if (input.value.trim() === current && !input.classList.contains("invalid")) return;
    try {
      const stored = await api.setHotkey(action, input.value);
      input.classList.remove("invalid");
      showError(errorId, "");
      input.value = stored;
      if (!tauri && model) { model.actTimer.hotkeys[action] = stored; }
    } catch (err) {
      input.classList.add("invalid");
      showError(errorId, err);
    }
  };
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      commit();
    }
  });
  input.addEventListener("blur", commit);
  input.addEventListener("input", () => showError(errorId, ""));
}

document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") api.close().catch(() => {});
});

// --- Start --------------------------------------------------------------------

if (tauri) {
  tauri.event.listen("settings-model", (e) => setModel(e.payload));
}
api.get().then(setModel).catch((err) => showError("config-error", err));
