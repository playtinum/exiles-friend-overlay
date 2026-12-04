// Dev-only mock view models for running the UI standalone in a browser.
// Never used inside Tauri. Shape matches the view-model contract from the Rust core.
const MOCKS = {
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
  "edit-mode": { areaName: "Cemetery of the Eternals", areaLevel: 7, characterLevel: 6, safeZone: { min: 4, max: 10 }, xpMultiplier: 1, recommendedLevel: 5, belowRecommended: false, isTown: false, state: "green", message: null, _edit: true },
};
