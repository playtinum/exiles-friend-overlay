// The Overlay's adapter for persistence and data files (spec 0006). Written
// here, not copied from the Siege Planner: its own adapter loads the data
// relative to its source folder, which a bundled page does not have.
//
// The data and portraits are static files of the app (src/public/siege-data).
// The page's state (the enemy, your troops, the siege weapon position) and
// the portrait templates learned from corrections are kept in the window's
// local storage, on this computer only.

const KEY = 'exiles-friend-siege-planner';

export function loadState() {
  try {
    return JSON.parse(localStorage.getItem(KEY)) ?? null;
  } catch {
    return null;
  }
}

export function saveState(state) {
  localStorage.setItem(KEY, JSON.stringify(state));
}

const dataUrl = (path) => new URL(`siege-data/${path}`, document.baseURI).href;

export async function loadData(name) {
  const res = await fetch(dataUrl(`${name}.json`));
  if (!res.ok) throw new Error(`Could not load ${name}.json (${res.status})`);
  return res.json();
}

export const portraitUrl = (unit, size) => dataUrl(`portraits/${size}/${unit.portrait}.webp`);

// Portrait templates learned from the user's corrections in the review dialog.
const LEARNED_KEY = `${KEY}-learned`;
const LEARNED_LIMIT = 60;

/** @returns {{ unitId: string, vector: number[] }[]} */
export function loadLearned() {
  try {
    return JSON.parse(localStorage.getItem(LEARNED_KEY)) ?? [];
  } catch {
    return [];
  }
}

export function saveLearned(list) {
  localStorage.setItem(LEARNED_KEY, JSON.stringify(list.slice(-LEARNED_LIMIT)));
}
