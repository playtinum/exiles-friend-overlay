// Set level window. Runs inside Tauri (window.__TAURI__) or standalone in a
// browser with mocked data: set-level.html, or set-level.html?mock=none.
const tauri = window.__TAURI__;

const MOCK_INFO = { name: "Testchar", class: "Sorceress", level: 12 };

const api = tauri
  ? {
      info: () => tauri.core.invoke("get_set_level_info"),
      save: (level) => tauri.core.invoke("save_level", { level }),
      close: () => tauri.core.invoke("close_set_level"),
    }
  : {
      info: async () => (new URLSearchParams(location.search).get("mock") === "none" ? null : MOCK_INFO),
      save: async (level) => console.log("mock save_level", level),
      close: async () => console.log("mock close_set_level"),
    };

const form = document.getElementById("form");
const input = document.getElementById("level");
const error = document.getElementById("error");

function showError(text) {
  error.textContent = text;
  input.classList.toggle("invalid", !!text);
}

function parseLevel() {
  const text = input.value.trim();
  if (!/^\d+$/.test(text)) return null;
  const level = Number(text);
  return level >= 1 && level <= 100 ? level : null;
}

function close() {
  api.close().catch(() => {});
}

async function init() {
  let info = null;
  try {
    info = await api.info();
  } catch (_) {}
  if (!info) {
    form.hidden = true;
    document.getElementById("none").hidden = false;
    document.getElementById("close").focus();
    return;
  }
  document.getElementById("name").textContent = info.name;
  document.getElementById("class").textContent = info.class;
  input.value = String(info.level);
  input.focus();
  input.select();
}

form.addEventListener("submit", async (e) => {
  e.preventDefault();
  const level = parseLevel();
  if (level == null) {
    showError("Enter a level from 1 to 100.");
    input.focus();
    return;
  }
  showError("");
  try {
    await api.save(level);
  } catch (err) {
    showError(String(err));
  }
});
input.addEventListener("input", () => showError(""));
document.getElementById("cancel").addEventListener("click", close);
document.getElementById("close").addEventListener("click", close);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") close();
});

init();
