// Settings window (spec 0002, "Settings window"). Runs inside Tauri
// (window.__TAURI__) or standalone in a browser with mocked data:
// settings.html?mock=<name> (see settings-mocks.js). All changes apply
// immediately. Data goes into the page via textContent only.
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

$("xp-enabled").addEventListener("change", async (e) => {
  const on = e.target.checked;
  try {
    showError("xp-enabled-error", "");
    await api.setModule("xpPenalty", on);
    if (!tauri) { model.xpPenalty.enabled = on; render(); }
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
    if (!tauri) { model.actTimer.enabled = on; render(); }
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
