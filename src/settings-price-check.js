// The Price Check section of the Settings window (spec 0004, "Settings").
// It keeps its own small model, apart from the Settings model:
// `get_price_check_settings` reads it, `set_price_check({ patch })` changes
// it and answers the new one, `trade_leagues` loads the League list.
// In a browser: settings.html?mock=price-check-off | price-check-on |
// price-check-consent | price-check-hotkey-taken.

const tauri = window.__TAURI__;
const $ = (id) => document.getElementById(id);
const mockName = new URLSearchParams(location.search).get("mock") || "";

const MOCK_LEAGUES = [
  { id: "Standard", text: "Standard" },
  { id: "Hardcore", text: "Hardcore" },
  { id: "Fate of the Vaal", text: "Fate of the Vaal" },
  { id: "HC Fate of the Vaal", text: "HC Fate of the Vaal" },
];
const mockModel = {
  enabled: mockName === "price-check-on" || mockName === "price-check-hotkey-taken",
  hotkey: "Alt+F",
  hotkeyError: mockName === "price-check-hotkey-taken" ? "This hotkey is in use by another program." : null,
  league: mockName.startsWith("price-check-") && mockName !== "price-check-off" && mockName !== "price-check-consent" ? "Fate of the Vaal" : "",
  listings: 10,
  position: "panel",
  firstTicks: "keyStats",
  firstTicksMagic: "base",
  currencyPrices: false,
  configError: null,
};

const api = tauri
  ? {
      get: () => tauri.core.invoke("get_price_check_settings"),
      set: (patch) => tauri.core.invoke("set_price_check", { patch }),
      leagues: () => tauri.core.invoke("trade_leagues"),
    }
  : {
      get: async () => ({ ...mockModel }),
      set: async (patch) => {
        console.log("mock set_price_check", patch);
        if (patch.hotkey !== undefined && patch.hotkey.trim() && !/^((ctrl|shift|alt)\s*\+\s*)+([a-z0-9]|f\d{1,2})$/i.test(patch.hotkey.trim())) {
          throw "Add at least one modifier: Ctrl, Shift or Alt.";
        }
        Object.assign(mockModel, patch, patch.hotkey !== undefined ? { hotkeyError: null } : {});
        return { ...mockModel };
      },
      leagues: async () => {
        if (mockName === "price-check-off") throw "Trade site requests are not set up in this build.";
        return MOCK_LEAGUES;
      },
    };

// The either-or settings: the group's element id and the model's key.
const CHOICES = [
  ["pc-position", "position"],
  ["pc-first", "firstTicks"],
  ["pc-first-magic", "firstTicksMagic"],
];

let model = null;

function showError(id, err) {
  $(id).textContent = err ? String(err) : "";
}

function render() {
  const m = model;
  if (!m) return;
  const locked = !!m.configError;
  const consent = !$("pc-consent").hidden;
  $("pc-enabled").checked = m.enabled || consent;
  $("pc-enabled").disabled = locked;
  $("price-check-section").classList.toggle("off", !m.enabled);
  const league = $("pc-league");
  if (document.activeElement !== league) league.value = m.league;
  const hotkey = $("pc-hotkey");
  if (document.activeElement !== hotkey && !hotkey.classList.contains("invalid")) hotkey.value = m.hotkey;
  if (!hotkey.classList.contains("invalid")) showError("pc-hotkey-error", m.hotkeyError);
  for (const control of [league, hotkey, $("pc-leagues-refresh")]) control.disabled = locked;
  for (const b of $("pc-listings").querySelectorAll("button")) {
    b.setAttribute("aria-checked", String(Number(b.dataset.value) === m.listings));
    b.disabled = locked;
  }
  $("pc-currency").checked = m.currencyPrices;
  $("pc-currency").disabled = locked;
  for (const [id, key] of CHOICES) {
    for (const b of $(id).querySelectorAll("button")) {
      b.setAttribute("aria-checked", String(b.dataset.value === m[key]));
      b.disabled = locked;
    }
  }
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

// The switch: turning it on asks first (ADR 0004), turning it off is immediate.
$("pc-enabled").addEventListener("change", (e) => {
  if (e.target.checked) {
    $("pc-consent").hidden = false;
    $("pc-consent-yes").focus();
  } else {
    $("pc-consent").hidden = true;
    if (model && model.enabled) save({ enabled: false }, "pc-enabled-error");
  }
});
$("pc-consent-yes").addEventListener("click", async () => {
  $("pc-consent").hidden = true;
  await save({ enabled: true }, "pc-enabled-error");
});
$("pc-consent-no").addEventListener("click", () => {
  $("pc-consent").hidden = true;
  render();
});

// The second price source (spec 0007, part 3; ADR 0008): off until switched on here.
$("pc-currency").addEventListener("change", (e) => save({ currencyPrices: e.target.checked }, "pc-currency-error"));

// League: typed by hand or picked from the list the Trade Site names.
const commitLeague = () => {
  const value = $("pc-league").value.trim();
  if (model && value !== model.league) save({ league: value }, "pc-league-error");
};
$("pc-league").addEventListener("change", commitLeague);
$("pc-league").addEventListener("blur", commitLeague);
$("pc-league").addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    e.target.blur();
  }
});
$("pc-leagues-refresh").addEventListener("click", async (e) => {
  const button = e.target;
  button.disabled = true;
  showError("pc-league-error", "");
  try {
    const leagues = await api.leagues();
    const list = $("pc-leagues");
    list.replaceChildren();
    for (const l of leagues) {
      const o = document.createElement("option");
      o.value = l.id;
      if (l.text && l.text !== l.id) o.label = l.text;
      list.append(o);
    }
    $("pc-league-hint").textContent = leagues.length ? `${leagues.length} leagues loaded: pick one from the list.` : "The trade site named no leagues.";
  } catch (err) {
    const text = String(err);
    showError("pc-league-error", /^wait:\d+$/.test(text) ? `Trade site limit reached: wait ${text.slice(5)} s.` : text);
  }
  button.disabled = !!(model && model.configError);
});

const hotkey = $("pc-hotkey");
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
    showError("pc-hotkey-error", err);
  }
};
hotkey.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    commitHotkey();
  }
});
hotkey.addEventListener("blur", commitHotkey);

$("pc-listings").addEventListener("click", (e) => {
  const b = e.target.closest("button");
  if (b && model && Number(b.dataset.value) !== model.listings) save({ listings: Number(b.dataset.value) }, "pc-enabled-error");
});

for (const [id, key] of CHOICES) {
  $(id).addEventListener("click", (e) => {
    const b = e.target.closest("button");
    if (b && model && b.dataset.value !== model[key]) save({ [key]: b.dataset.value }, "pc-enabled-error");
  });
}

async function load() {
  try {
    model = await api.get();
    render();
  } catch (err) {
    showError("pc-enabled-error", err);
  }
}

if (!tauri && mockName === "price-check-consent") $("pc-consent").hidden = false;
load();
// "In use by another program" is only known once the game was in front: look again now and then.
if (tauri) {
  setInterval(() => {
    if (!document.hidden && $("pc-consent").hidden) load();
  }, 3000);
}
