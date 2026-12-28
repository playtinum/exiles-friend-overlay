// The Siege Planner section of the Settings window (spec 0006, "Settings").
// It keeps its own small model, apart from the Settings model:
// `get_siege_planner_settings` reads it, `set_siege_planner({ patch })`
// changes it and answers the new one.
// In a browser: settings.html?mock=siege-planner-off | siege-planner-on |
// siege-planner-consent | siege-planner-hotkey-taken.

const tauri = window.__TAURI__;
const $ = (id) => document.getElementById(id);
const mockName = new URLSearchParams(location.search).get("mock") || "";

const mockModel = {
  enabled: mockName === "siege-planner-on" || mockName === "siege-planner-hotkey-taken",
  hotkey: "Alt+B",
  hotkeyError: mockName === "siege-planner-hotkey-taken" ? "This hotkey is in use by another program." : null,
  configError: null,
};

const api = tauri
  ? {
      get: () => tauri.core.invoke("get_siege_planner_settings"),
      set: (patch) => tauri.core.invoke("set_siege_planner", { patch }),
    }
  : {
      get: async () => ({ ...mockModel }),
      set: async (patch) => {
        console.log("mock set_siege_planner", patch);
        if (patch.hotkey !== undefined && patch.hotkey.trim() && !/^((ctrl|shift|alt)\s*\+\s*)+([a-z0-9]|f\d{1,2})$/i.test(patch.hotkey.trim())) {
          throw "Add at least one modifier: Ctrl, Shift or Alt.";
        }
        Object.assign(mockModel, patch, patch.hotkey !== undefined ? { hotkeyError: null } : {});
        return { ...mockModel };
      },
    };

let model = null;

function showError(id, err) {
  $(id).textContent = err ? String(err) : "";
}

function render() {
  const m = model;
  if (!m) return;
  const locked = !!m.configError;
  const consent = !$("sp-consent").hidden;
  $("sp-enabled").checked = m.enabled || consent;
  $("sp-enabled").disabled = locked;
  $("siege-planner-section").classList.toggle("off", !m.enabled);
  const hotkey = $("sp-hotkey");
  if (document.activeElement !== hotkey && !hotkey.classList.contains("invalid")) hotkey.value = m.hotkey;
  if (!hotkey.classList.contains("invalid")) showError("sp-hotkey-error", m.hotkeyError);
  hotkey.disabled = locked;
}

async function save(patch, errorId) {
  showError(errorId, "");
  try {
    model = await api.set(patch);
    render();
    return true;
  } catch (err) {
    showError(errorId, err);
    render();
    return false;
  }
}

// The switch: turning it on asks first (ADR 0007), turning it off is immediate.
$("sp-enabled").addEventListener("change", (e) => {
  if (e.target.checked) {
    $("sp-consent").hidden = false;
    $("sp-consent-yes").focus();
  } else {
    $("sp-consent").hidden = true;
    if (model && model.enabled) save({ enabled: false }, "sp-enabled-error");
  }
});
$("sp-consent-yes").addEventListener("click", async () => {
  $("sp-consent").hidden = true;
  await save({ enabled: true }, "sp-enabled-error");
});
$("sp-consent-no").addEventListener("click", () => {
  $("sp-consent").hidden = true;
  render();
});

const hotkey = $("sp-hotkey");
const commitHotkey = async () => {
  if (!model || (hotkey.value.trim() === model.hotkey && !hotkey.classList.contains("invalid"))) return;
  try {
    const next = await api.set({ hotkey: hotkey.value });
    hotkey.classList.remove("invalid");
    model = next;
    hotkey.value = next.hotkey;
    render();
  } catch (err) {
    hotkey.classList.add("invalid");
    showError("sp-hotkey-error", err);
  }
};
hotkey.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    commitHotkey();
  }
});
hotkey.addEventListener("blur", commitHotkey);

async function load() {
  try {
    model = await api.get();
    render();
  } catch (err) {
    showError("sp-enabled-error", err);
  }
}

if (!tauri && mockName === "siege-planner-consent") $("sp-consent").hidden = false;
load();
// "In use by another program" is only known once the game was in front: look again now and then.
if (tauri) {
  setInterval(() => {
    if (!document.hidden && $("sp-consent").hidden) load();
  }, 3000);
}
