// Runs inside Tauri (window.__TAURI__) or standalone in a browser for UI work (mock mode).
const tauri = window.__TAURI__;
const WAITING_MESSAGE = "Waiting for Path of Exile 2";
const STATES = ["neutral", "green", "yellow", "red"];

function xpPercent(m) {
  let p = Math.round(m * 100);
  if (m < 1 && p >= 100) p = 99; // never claim 100 % when penalised
  if (p < 1) p = 1; // never show 0 %
  return p;
}

// Builds the badge content into `el` from a view model. Data goes in via textContent only.
function renderInto(el, vm) {
  vm = vm || {};
  const state = vm.message ? "neutral" : STATES.includes(vm.state) ? vm.state : "neutral";
  el.className = "badge state-" + state;
  el.replaceChildren();

  const add = (cls, text, parent = el) => {
    const s = document.createElement("span");
    s.setAttribute("data-tauri-drag-region", "");
    if (cls) s.className = cls;
    s.textContent = text;
    parent.appendChild(s);
    return s;
  };
  add("dot", "");

  if (vm.message) {
    add("area", vm.message);
    return;
  }

  const segs = []; // [class, text]
  if (vm.areaName) segs.push(["area", vm.areaName]);
  if (!vm.isTown) {
    if (vm.areaLevel != null) {
      segs.push(["num", "Area " + vm.areaLevel]);
      segs.push(["num", vm.characterLevel != null ? "Lvl " + vm.characterLevel : "Lvl ?"]);
    }
    if (vm.safeZone) segs.push(["num muted", "Safe " + vm.safeZone.min + "\u2013" + vm.safeZone.max]);
    if (vm.recommendedLevel != null) {
      segs.push(["num muted" + (vm.belowRecommended ? " rec-low" : ""), "Rec " + vm.recommendedLevel]);
    }
    if (vm.xpMultiplier != null) segs.push(["num xp", "XP " + xpPercent(vm.xpMultiplier) + " %"]);
  }
  segs.forEach(([cls, text], i) => {
    if (i > 0) add("sep", "\u00b7");
    add(cls, text);
  });
}

const MESSAGE_WAITING = {
  areaName: null, areaLevel: null, characterLevel: null, safeZone: null, xpMultiplier: null,
  recommendedLevel: null, belowRecommended: false, isTown: false, state: "neutral", message: WAITING_MESSAGE,
};

function render(vm) {
  renderInto(document.getElementById("badge"), vm);
}

if (tauri) {
  render(MESSAGE_WAITING);
  tauri.event.listen("overlay-visible", (e) => {
    document.body.classList.toggle("hidden", !e.payload);
  });
  tauri.event.listen("edit-mode", (e) => {
    document.body.classList.toggle("edit", e.payload);
  });
  tauri.event.listen("view-model", (e) => render(e.payload));
  try {
    Promise.resolve(tauri.core.invoke("get_view_model"))
      .then((vm) => { if (vm) render(vm); })
      .catch(() => {}); // command may not exist yet
  } catch (_) {}
} else {
  // Mock mode (dev only, never inside Tauri).
  const name = new URLSearchParams(location.search).get("mock");
  if (name) {
    const vm = MOCKS[name] || MESSAGE_WAITING;
    document.body.classList.toggle("edit", !!vm._edit);
    render(vm);
  } else {
    document.body.classList.add("gallery");
    document.getElementById("badge").remove();
    const wrap = document.createElement("div");
    wrap.className = "gallery-list";
    for (const [key, vm] of Object.entries(MOCKS)) {
      const row = document.createElement("div");
      row.className = "gallery-row";
      const label = document.createElement("div");
      label.className = "gallery-label";
      label.textContent = key;
      const frame = document.createElement("div"); // simulates the 560 px Tauri window
      frame.className = "gallery-frame" + (vm._edit ? " edit" : "");
      const badge = document.createElement("div");
      renderInto(badge, vm);
      frame.appendChild(badge);
      row.append(label, frame);
      wrap.appendChild(row);
    }
    document.body.appendChild(wrap);
  }
}
