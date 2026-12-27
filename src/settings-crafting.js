// The Crafting section of the Settings window (spec 0005, "Settings").
// Its own small model, as the Price Check section has:
// `get_crafting_settings` reads it, `set_crafting({ patch })` changes it
// and answers the new one.
// In a browser: settings.html?mock=crafting-off | crafting-on |
// crafting-consent | crafting-hotkey-taken.

const tauri = window.__TAURI__;
const $ = (id) => document.getElementById(id);
const mockName = new URLSearchParams(location.search).get("mock") || "";

const mockModel = {
  enabled: mockName === "crafting-on" || mockName === "crafting-hotkey-taken",
  hotkey: "Alt+V",
  hotkeyError: mockName === "crafting-hotkey-taken" ? "This hotkey is in use by another program." : null,
  showChances: true,
  configError: null,
};

const log = (message) => {
  if (tauri) tauri.core.invoke("log_message", { message }).catch(() => {});
  else console.log(message);
};

const api = tauri
  ? {
      get: () => tauri.core.invoke("get_crafting_settings"),
      set: (patch) => tauri.core.invoke("set_crafting", { patch }),
    }
  : {
      get: async () => ({ ...mockModel }),
      set: async (patch) => {
        console.log("mock set_crafting", patch);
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
  const consent = !$("cr-consent").hidden;
  $("cr-enabled").checked = m.enabled || consent;
  $("cr-enabled").disabled = locked;
  $("crafting-section").classList.toggle("off", !m.enabled);
  const hotkey = $("cr-hotkey");
  if (document.activeElement !== hotkey && !hotkey.classList.contains("invalid")) hotkey.value = m.hotkey;
  if (!hotkey.classList.contains("invalid")) showError("cr-hotkey-error", m.hotkeyError);
  hotkey.disabled = locked;
  $("cr-chances").checked = m.showChances;
  $("cr-chances").disabled = locked;
}

async function save(patch, errorId) {
  showError(errorId, "");
  try {
    model = await api.set(patch);
    render();
    return true;
  } catch (err) {
    log(`settings: crafting change refused: ${err}`);
    showError(errorId, err);
    render();
    return false;
  }
}

// The switch: turning it on asks first, turning it off is immediate.
$("cr-enabled").addEventListener("change", (e) => {
  if (e.target.checked) {
    $("cr-consent").hidden = false;
    $("cr-consent-yes").focus();
  } else {
    $("cr-consent").hidden = true;
    if (model && model.enabled) save({ enabled: false }, "cr-enabled-error");
  }
});
$("cr-consent-yes").addEventListener("click", async () => {
  $("cr-consent").hidden = true;
  await save({ enabled: true }, "cr-enabled-error");
});
$("cr-consent-no").addEventListener("click", () => {
  $("cr-consent").hidden = true;
  render();
});

const hotkey = $("cr-hotkey");
const commitHotkey = async () => {
  if (!model || (hotkey.value.trim() === model.hotkey && !hotkey.classList.contains("invalid"))) return;
  try {
    const next = await api.set({ hotkey: hotkey.value });
    hotkey.classList.remove("invalid");
    model = next;
    hotkey.value = next.hotkey;
    render();
  } catch (err) {
    log(`settings: crafting hotkey refused: ${err}`);
    hotkey.classList.add("invalid");
    showError("cr-hotkey-error", err);
  }
};
hotkey.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    commitHotkey();
  }
});
hotkey.addEventListener("blur", commitHotkey);

$("cr-chances").addEventListener("change", (e) => {
  if (model && e.target.checked !== model.showChances) save({ showChances: e.target.checked }, "cr-enabled-error");
});

// The data in use: set by the build from the bundled mod data.
const data = __CRAFTING_DATA__;
$("cr-data").textContent = data.version ? `Game data ${data.version} (${data.date}), from LazyPoe2.` : "Game data from LazyPoe2.";

async function load() {
  try {
    model = await api.get();
    render();
  } catch (err) {
    log(`settings: crafting settings not read: ${err}`);
    showError("cr-enabled-error", err);
  }
}

if (!tauri && mockName === "crafting-consent") $("cr-consent").hidden = false;
load();
// "In use by another program" is only known once the game was in front: look again now and then.
if (tauri) {
  setInterval(() => {
    if (!document.hidden && $("cr-consent").hidden) load();
  }, 3000);
}
