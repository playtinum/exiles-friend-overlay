// Turns a recognition result (after the user's review) into planner state.
// Pure. A reviewed stack is { unitId, count, row, col, ranked? }; `ranked`
// marks a stack of a higher rank, which the game keeps apart from the base rank.

/** A planner entry: `ranked` is only present on stacks of a higher rank. */
const entry = (id, count, ranked) => (ranked ? { id, count, ranked: true } : { id, count });
const key = (id, ranked) => `${id}|${ranked ? 1 : 0}`;

const ROW_SIZE = 4;

/**
 * Places reviewed stacks into the eight enemy slots.
 * Slot order: indices 0-3 are row II, 4-7 are row I (as the enemy panel shows them).
 * @param {{rows:number, enemy:boolean}} block layout of the recognized grid
 * @param roleOf (unitId) => 'melee' | 'ranged'
 */
export function toEnemySlots(stacks, block, roleOf) {
  const slots = Array(ROW_SIZE * 2).fill(null);
  // Which screen row is row II? The enemy panel shows II on top, your own army I on top.
  // With a single row there is no telling, so go by what stands in it.
  let topIsBack = block.enemy;
  if (block.rows < 2) {
    const ranged = stacks.filter((s) => roleOf(s.unitId) === 'ranged').length;
    topIsBack = ranged * 2 > stacks.length;
  }
  for (const stack of stacks) {
    const back = stack.row === 0 ? topIsBack : !topIsBack;
    const start = back ? 0 : ROW_SIZE;
    let index = start + Math.min(stack.col, ROW_SIZE - 1);
    // Never overwrite: move to the next free slot of that row, then any free slot.
    const free = (i) => slots[i] === null;
    if (!free(index)) index = [0, 1, 2, 3].map((c) => start + c).find(free) ?? slots.findIndex((s) => s === null);
    if (index >= 0) slots[index] = entry(stack.unitId, stack.count, stack.ranked);
  }
  return slots;
}

/**
 * Merges reviewed stacks into the troop list: one entry per unit and rank,
 * counts of the same unit and rank added up. The two ranks of a unit stay
 * apart, as in the game, where they cannot be merged into one stack.
 * @param roster current list of { id, count, ranked? }
 * @param {boolean} replace true: the screenshot shows everything you own
 */
export function toRoster(stacks, roster, replace) {
  const totals = new Map();
  for (const stack of stacks) {
    const k = key(stack.unitId, stack.ranked);
    const total = totals.get(k) ?? { id: stack.unitId, ranked: !!stack.ranked, count: 0 };
    total.count += stack.count;
    totals.set(k, total);
  }
  const kept = replace ? [] : roster.filter((e) => !totals.has(key(e.id, e.ranked)));
  return [...kept, ...[...totals.values()].map((t) => entry(t.id, t.count, t.ranked))];
}
