// Turns a recognition result (after the user's review) into planner state.
// Pure. A reviewed stack is { unitId, count, row, col }.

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
    if (index >= 0) slots[index] = { id: stack.unitId, count: stack.count };
  }
  return slots;
}

/**
 * Merges reviewed stacks into the troop list: one entry per unit, counts of
 * the same unit added up.
 * @param roster current list of { id, count }
 * @param {boolean} replace true: the screenshot shows everything you own
 */
export function toRoster(stacks, roster, replace) {
  const totals = new Map();
  for (const stack of stacks) totals.set(stack.unitId, (totals.get(stack.unitId) ?? 0) + stack.count);
  const kept = replace ? [] : roster.filter((entry) => !totals.has(entry.id));
  return [...kept, ...[...totals].map(([id, count]) => ({ id, count }))];
}
