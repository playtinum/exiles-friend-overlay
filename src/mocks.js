// Dev-only mock view models for running the Overlay standalone in a browser.
// Never used inside Tauri. Each mock holds the row of every Module (the
// `view-model` payload its window would get), null when the Module is off
// (no window). `_hold` simulates the hotkey-hold event, `_edit` the move hotkey,
// `_group` = { direction, align, order } shows the Group window (spec 0003).
const XP = {
  green: { areaName: "Cemetery of the Eternals", areaLevel: 7, characterLevel: 6, safeZone: { min: 4, max: 10 }, xpMultiplier: 1, recommendedLevel: 5, belowRecommended: false, isTown: false, state: "green", message: null },
  yellow: { areaName: "The Grelwood", areaLevel: 12, characterLevel: 5, safeZone: { min: 9, max: 15 }, xpMultiplier: 0.72, recommendedLevel: 10, belowRecommended: true, isTown: false, state: "yellow", message: null },
  red: { areaName: "Mausoleum of the Praetor", areaLevel: 20, characterLevel: 6, safeZone: { min: 17, max: 23 }, xpMultiplier: 0.18, recommendedLevel: null, belowRecommended: false, isTown: false, state: "red", message: null },
  "red-rec": { areaName: "Cemetery of the Eternals", areaLevel: 15, characterLevel: 6, safeZone: { min: 12, max: 18 }, xpMultiplier: 0.31, recommendedLevel: 12, belowRecommended: true, isTown: false, state: "red", message: null },
  "yellow-rec-fraction": { areaName: "The Grelwood", areaLevel: 13, characterLevel: 10, safeZone: { min: 10, max: 16 }, xpMultiplier: 0.88, recommendedLevel: 15.5, belowRecommended: true, isTown: false, state: "yellow", message: null },
  town: { areaName: "Clearfell Encampment", areaLevel: null, characterLevel: 8, safeZone: null, xpMultiplier: null, recommendedLevel: null, belowRecommended: false, isTown: true, state: "neutral", message: null },
  hideout: { areaName: "Scoured Hideout", areaLevel: null, characterLevel: 40, safeZone: null, xpMultiplier: null, recommendedLevel: null, belowRecommended: false, isTown: true, state: "neutral", message: null },
  "level-unknown": { areaName: "Cemetery of the Eternals", areaLevel: 7, characterLevel: null, safeZone: null, xpMultiplier: null, recommendedLevel: 5, belowRecommended: false, isTown: false, state: "neutral", message: null },
  "log-not-found": { areaName: null, areaLevel: null, characterLevel: null, safeZone: null, xpMultiplier: null, recommendedLevel: null, belowRecommended: false, isTown: false, state: "neutral", message: "Client Log not found" },
  waiting: { areaName: null, areaLevel: null, characterLevel: null, safeZone: null, xpMultiplier: null, recommendedLevel: null, belowRecommended: false, isTown: false, state: "neutral", message: "Waiting for Path of Exile 2" },
  "long-name": { areaName: "The Ancient Catacombs Beneath the Forgotten Cemetery of the Eternal Exiles", areaLevel: 7, characterLevel: 6, safeZone: { min: 4, max: 10 }, xpMultiplier: 0.88, recommendedLevel: 15.5, belowRecommended: true, isTown: false, state: "yellow", message: null },
};

const H = 3600000, M = 60000, S = 1000;
const TIMER = {
  "no-run": { status: "noRun", pauseReason: null, act: null, actMs: 0, runMs: 0 },
  ready: { status: "ready", pauseReason: null, act: null, actMs: 0, runMs: 0 },
  running: { status: "running", pauseReason: null, act: 2, actMs: 47 * M + 12 * S, runMs: 2 * H + 5 * M + 40 * S },
  "running-10h": { status: "running", pauseReason: null, act: 4, actMs: 12 * H + 3 * M + 44 * S, runMs: 31 * H + 15 * M + 2 * S },
  "running-100h": { status: "running", pauseReason: null, act: 6, actMs: 123 * H, runMs: 412 * H + 59 * M + 59 * S },
  "paused-manual": { status: "paused", pauseReason: "manual", act: 2, actMs: 47 * M + 12 * S, runMs: 2 * H + 5 * M + 40 * S },
  "paused-not-in-game": { status: "paused", pauseReason: "notInGame", act: 2, actMs: 47 * M + 12 * S, runMs: 2 * H + 5 * M + 40 * S },
  "paused-game-closed": { status: "paused", pauseReason: "gameClosed", act: 2, actMs: 47 * M + 12 * S, runMs: 2 * H + 5 * M + 40 * S },
  finished: { status: "finished", pauseReason: null, act: 4, actMs: H + 2 * M + 33 * S, runMs: 7 * H + 12 * M + 5 * S },
};

export const MOCKS = {
  // Act Timer states (with the XP Penalty row above).
  "timer-no-run": { xpPenalty: XP.green, actTimer: TIMER["no-run"] },
  "timer-ready": { xpPenalty: XP.green, actTimer: TIMER.ready },
  "timer-running": { xpPenalty: XP.green, actTimer: TIMER.running },
  "timer-running-10h": { xpPenalty: XP.green, actTimer: TIMER["running-10h"] },
  "timer-running-100h": { xpPenalty: XP.green, actTimer: TIMER["running-100h"] },
  "timer-paused-manual": { xpPenalty: XP.green, actTimer: TIMER["paused-manual"] },
  "timer-paused-not-in-game": { xpPenalty: XP.green, actTimer: TIMER["paused-not-in-game"] },
  "timer-paused-game-closed": { xpPenalty: XP.green, actTimer: TIMER["paused-game-closed"] },
  "timer-finished": { xpPenalty: XP.hideout, actTimer: TIMER.finished },
  "hold-reset": { xpPenalty: XP.green, actTimer: TIMER.running, _hold: "reset" },
  "hold-finish": { xpPenalty: XP.green, actTimer: TIMER.running, _hold: "finish" },
  // Module switches.
  "act-timer-off": { xpPenalty: XP.green, actTimer: null },
  "xp-penalty-off": { xpPenalty: null, actTimer: TIMER.running },
  "both-off": { xpPenalty: null, actTimer: null },
  "both-long-name": { xpPenalty: XP["long-name"], actTimer: TIMER["running-10h"] },
  // XP Penalty states of spec 0001 (with a running timer below).
  green: { xpPenalty: XP.green, actTimer: TIMER.running },
  yellow: { xpPenalty: XP.yellow, actTimer: TIMER.running },
  red: { xpPenalty: XP.red, actTimer: TIMER.running },
  "red-rec": { xpPenalty: XP["red-rec"], actTimer: TIMER.running },
  "yellow-rec-fraction": { xpPenalty: XP["yellow-rec-fraction"], actTimer: TIMER.running },
  town: { xpPenalty: XP.town, actTimer: TIMER.running },
  hideout: { xpPenalty: XP.hideout, actTimer: TIMER.running },
  "level-unknown": { xpPenalty: XP["level-unknown"], actTimer: TIMER.running },
  "log-not-found": { xpPenalty: XP["log-not-found"], actTimer: TIMER["no-run"] },
  waiting: { xpPenalty: XP.waiting, actTimer: TIMER["no-run"] },
  "long-name": { xpPenalty: XP["long-name"], actTimer: null },
  "edit-mode": { xpPenalty: XP.green, actTimer: TIMER.running, _edit: true },
  // Grouped Modules (spec 0003): one Group window, `_group` = its layout.
  "group-stacked-left": { xpPenalty: XP.green, actTimer: TIMER.running, _group: { direction: "vertical", align: "left" } },
  "group-stacked-right": { xpPenalty: XP.green, actTimer: TIMER.running, _group: { direction: "vertical", align: "right" } },
  "group-timer-first": { xpPenalty: XP.yellow, actTimer: TIMER["paused-manual"], _group: { direction: "vertical", align: "left", order: ["actTimer", "xpPenalty"] } },
  "group-side-by-side": { xpPenalty: XP.green, actTimer: TIMER.running, _group: { direction: "horizontal", align: "left" } },
  "group-side-by-side-right": { xpPenalty: XP.town, actTimer: TIMER.finished, _group: { direction: "horizontal", align: "right", order: ["actTimer", "xpPenalty"] } },
  "group-timer-off": { xpPenalty: XP.green, actTimer: null, _group: { direction: "vertical", align: "left" } },
  "group-xp-off": { xpPenalty: null, actTimer: TIMER.running, _group: { direction: "horizontal", align: "left" } },
  "group-both-off": { xpPenalty: null, actTimer: null, _group: { direction: "vertical", align: "left" } },
  "group-edit": { xpPenalty: XP.green, actTimer: TIMER.running, _edit: true, _group: { direction: "vertical", align: "left" } },
  "group-edit-side-by-side": { xpPenalty: XP.red, actTimer: TIMER.running, _edit: true, _group: { direction: "horizontal", align: "left" } },
  "group-hold-reset": { xpPenalty: XP.green, actTimer: TIMER.running, _hold: "reset", _group: { direction: "vertical", align: "right" } },
  "group-long-name": { xpPenalty: XP["long-name"], actTimer: TIMER["running-10h"], _group: { direction: "vertical", align: "right" } },
};
