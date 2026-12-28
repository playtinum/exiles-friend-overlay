// The Siege Planner window (spec 0006). The page itself (recognition,
// scoring, the grids and dialogs) is the Siege Planner's, vendored unchanged
// under vendor/siege-planner; this file adds what the Overlay window needs:
// the title bar's close button, Esc, and the log file.
// Runs inside Tauri (window `siege-planner`) or in a plain browser
// (siege-planner.html), where pictures come in by paste, drop or file only.
import "../../vendor/siege-planner/ui/styles.css";
import "../siege-planner.css";
import "../../vendor/siege-planner/ui/app.js";

const tauri = window.__TAURI__;
const log = (message) => void tauri?.core.invoke("log_message", { message }).catch(() => {});
const close = () => void tauri?.core.invoke("close_siege_planner").catch(() => {});

document.documentElement.classList.toggle("in-app", !!tauri);
document.getElementById("titlebar-close").addEventListener("click", close);
// One click, one picture of the game window (ADR 0007): the same as the hotkey.
const capture = () => void tauri?.core.invoke("capture_siege_picture").catch((error) => log(`siege planner: picture button: ${error}`));
for (const id of ["titlebar-capture", "capture-now"]) document.getElementById(id).addEventListener("click", capture);
// Esc closes an open dialog first (the browser does that); otherwise the window.
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && !document.querySelector("dialog[open]")) close();
});
window.addEventListener("error", (event) => log(`siege planner page: ${event.message}`));
window.addEventListener("unhandledrejection", (event) => log(`siege planner page: ${event.reason}`));
