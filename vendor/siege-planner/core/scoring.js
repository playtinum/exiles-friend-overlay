// Recommendation logic (v1 heuristic). Pure: no DOM, no I/O.
// A "stack" is { unit, count } where unit comes from the catalog.

import { formatCount } from './units.js';

const MIN_FACTOR = 0.05; // keeps immunities from dividing by zero
const ROW_SIZE = 4;

/**
 * How much of the attacker's damage reaches the defender.
 * @returns {{ factor: number, parts: { cause: string, factor: number }[] }}
 */
export function matchup(attacker, defender, rules) {
  const parts = [];

  for (const bonus of attacker.bonusVsTag) {
    if (defender.tags.includes(bonus.tag)) parts.push({ cause: `bonus vs ${bonus.tag}`, factor: bonus.factor });
  }

  const element = rules.elements[attacker.damageType];
  const stance = defender.resistances[attacker.damageType];
  if (element && stance) parts.push({ cause: `${attacker.damageType} vs ${stance}`, factor: element[stance] });

  if (attacker.damageType === 'physical' && defender.lessPhysical !== 1)
    parts.push({ cause: 'physical damage reduced', factor: defender.lessPhysical });

  if (defender.immuneTo.includes(attacker.damageType))
    parts.push({ cause: `immune to ${attacker.damageType} damage`, factor: 0 });

  if (attacker.role === 'ranged' && defender.lessFromRanged !== 1)
    parts.push({ cause: 'ranged damage blocked', factor: defender.lessFromRanged });

  return { factor: parts.reduce((f, p) => f * p.factor, 1), parts };
}

/** Vampiric units get stronger for each other Vampiric stack in the same army. */
function vampiricFactor(unit, vampiricStacks) {
  return unit.vampiric ? 1 + unit.vampiric * Math.max(0, vampiricStacks - 1) : 1;
}

// Pieces of one split stack count once.
const countVampiric = (stacks) => new Set(stacks.filter((s) => s.unit.vampiric).map((s) => s.source ?? s)).size;

/**
 * Hands out the slots of row I among the melee stacks. Each slot goes to the
 * stack with the highest value per slot it would then hold, so a stack far
 * larger than the others is split over several slots instead of standing next
 * to stacks that are too small to hold their column.
 */
function splitFront(melee, value, slots) {
  const shares = new Map();
  for (let slot = 0; slot < slots; slot += 1) {
    let best = null;
    let bestQuotient = 0;
    for (const r of melee) {
      const held = shares.get(r) ?? 0;
      if (r.count < held + 1) continue;
      const quotient = value(r) / (held + 1);
      if (quotient > bestQuotient) [best, bestQuotient] = [r, quotient];
    }
    if (!best) break;
    shares.set(best, (shares.get(best) ?? 0) + 1);
  }
  const pieces = [];
  for (const [r, n] of shares) {
    if (n === 1) {
      pieces.push(r);
      continue;
    }
    for (let i = 0; i < n; i += 1) {
      const count = Math.floor(r.count / n) + (i < r.count % n ? 1 : 0);
      const share = count / r.count;
      pieces.push({ ...r, count, strength: r.strength * share, power: r.power * share, hold: r.hold * share, source: r, pieces: n });
    }
  }
  return pieces;
}

/** Collects "×2 damage to 109 Faridun Butcher" style reasons, one per cause. */
function collectReasons(own, enemies, rules) {
  const groups = new Map();
  const add = (direction, part, enemy) => {
    const key = `${direction}|${part.cause}|${part.factor}`;
    if (!groups.has(key)) groups.set(key, { direction, ...part, enemies: [] });
    groups.get(key).enemies.push(enemy);
  };
  for (const enemy of enemies) {
    for (const part of matchup(own, enemy.unit, rules).parts) add('deals', part, enemy);
    for (const part of matchup(enemy.unit, own, rules).parts) add('takes', part, enemy);
  }

  const reasons = [...groups.values()].map((g) => {
    const who = g.enemies.map((e) => `${formatCount(e.count)} ${e.unit.name}`).join(', ');
    const good = g.direction === 'deals' ? g.factor > 1 : g.factor < 1;
    const text =
      g.direction === 'deals'
        ? `Deals ×${g.factor} damage to ${who} (${g.cause})`
        : `Takes ×${g.factor} damage from ${who} (${g.cause})`;
    return { kind: good ? 'good' : 'bad', text };
  });
  return [...reasons.filter((r) => r.kind === 'good'), ...reasons.filter((r) => r.kind === 'bad')];
}

/**
 * Rates one of your stacks against the enemy army.
 *  - offence: average damage factor against the enemy, weighted by enemy Life pools
 *  - defence: average damage factor taken, weighted by enemy damage pools
 *  - counter: sqrt(offence / defence). 1 = even, above 1 = this unit counters the enemy
 *  - strength: count × sqrt(effective damage × effective Life), used to compare stacks
 */
function rate(stack, enemies, rules) {
  const { unit, count } = stack;
  let lifePool = 0;
  let damagePool = 0;
  let dealt = 0;
  let taken = 0;

  for (const enemy of enemies) {
    const life = enemy.count * enemy.unit.life * enemy.boost;
    const damage = enemy.count * enemy.unit.damage * enemy.unit.hits * enemy.boost;
    lifePool += life;
    damagePool += damage;
    dealt += life * matchup(unit, enemy.unit, rules).factor;
    taken += damage * matchup(enemy.unit, unit, rules).factor;
  }

  const offence = lifePool ? dealt / lifePool : 1;
  const defence = Math.max(damagePool ? taken / damagePool : 1, MIN_FACTOR);
  const perUnit = Math.sqrt((unit.damage * unit.hits * offence * unit.life) / defence);

  return {
    unit,
    count,
    offence,
    defence,
    counter: Math.sqrt(Math.max(offence, MIN_FACTOR) / defence),
    strength: count * perUnit,
    power: count * unit.power,
    // How much damage of this enemy the stack can absorb: what makes it hold a column.
    hold: (count * unit.life) / defence,
    ranked: !!stack.ranked,
    reasons: collectReasons(unit, enemies, rules),
    // How a higher rank changes Life and damage is not known: it is rated like the base rank.
    notes: stack.ranked ? [...unit.notes, { text: 'the higher rank (rated with the base rank\'s Life and damage)' }] : unit.notes,
  };
}

// A melee stack standing in row II counts for this little when the grid is
// picked. Seen by the player (battle 2026-12-28-b in data/battles.json): it
// stands behind the melee stacks of row I, cannot get through and does not
// fight, yet still loses units to ranged enemies. It is a reserve at best, so
// a ranged stack gets the slot unless it is far weaker. The size is a judgment.
const BACK_ROW_MELEE = 0.25;

/**
 * Picks the grid. Row I takes the four strongest melee stacks. Row II takes
 * the strongest of the rest, where a melee stack counts far less (BACK_ROW_MELEE):
 * the game lets melee stand there, but it does not fight from there. If row I has room left, the sturdiest remaining stacks fill it.
 *
 * Vampiric stacks boost each other, so the best pick depends on how many of
 * them end up in the grid: try every possible number, keep the best.
 */
function pickGrid(rated, backSlots, siegeSlot) {
  const usable = rated.filter((r) => r.count > 0);
  const isRanged = (r) => r.unit.role !== 'melee';

  const pick = (vampiricStacks) => {
    const value = (r) => r.strength * vampiricFactor(r.unit, vampiricStacks);
    const byValue = (a, b) => value(b) - value(a);
    const backValue = (r) => value(r) * (isRanged(r) ? 1 : BACK_ROW_MELEE);

    // Row I is chosen and split by holding power, not by overall strength: in
    // the recorded battles a column stood or fell with its front stack.
    const hold = (r) => r.hold * vampiricFactor(r.unit, vampiricStacks);
    const byHold = (a, b) => hold(b) - hold(a);
    const front = splitFront(usable.filter((r) => !isRanged(r)), hold, ROW_SIZE).sort(byHold);
    const used = new Set(front.map((r) => r.source ?? r));
    // No melee to fill row I: take enough of the rest for both rows and move
    // the sturdiest of them to the front.
    const gaps = ROW_SIZE - front.length;
    const chosen = usable
      .filter((r) => !used.has(r))
      .sort((a, b) => backValue(b) - backValue(a))
      .slice(0, backSlots + gaps);
    const movers = [...chosen].sort(byHold).slice(0, gaps);
    front.push(...movers);
    front.sort(byHold);
    // Columns: the most valuable stack of row II stands behind the front stack
    // that holds best, and so on down. The column of the siege weapon has no
    // stack of ours behind it, so it gets the front stack that holds least.
    if (siegeSlot !== null && front.length === ROW_SIZE) {
      const weakest = front.pop();
      front.splice(siegeSlot, 0, weakest);
    }
    return { front, back: chosen.filter((r) => !movers.includes(r)).sort((a, b) => backValue(b) - backValue(a)) };
  };

  let best = null;
  for (let assumed = 0; assumed <= ROW_SIZE + backSlots; assumed += 1) {
    const grid = pick(assumed);
    const all = [...grid.front, ...grid.back];
    const actual = countVampiric(all);
    const total =
      grid.front.reduce((sum, r) => sum + r.strength * vampiricFactor(r.unit, actual), 0) +
      grid.back.reduce((sum, r) => sum + r.strength * vampiricFactor(r.unit, actual) * (isRanged(r) ? 1 : BACK_ROW_MELEE), 0);
    if (!best || total > best.total) best = { ...grid, total, vampiricStacks: actual };
  }
  return best;
}

const permutations = (items) =>
  items.length <= 1 ? [items] : items.flatMap((x, i) => permutations([...items.slice(0, i), ...items.slice(i + 1)]).map((rest) => [x, ...rest]));

/**
 * Hands the picked stacks out to the four columns. The game rates a stack
 * against the enemy stacks of its own column (its arrows on the deployment
 * screen say so), so every stack is rated again against each column and the
 * placement with the highest total strength wins. Ties go to the placement
 * that puts the best stack of row II behind the front stack that holds best
 * and the front stack that holds least in the siege weapon's column.
 * Needs the enemy's columns; without them the grid stays as picked.
 * Rows come back with one entry per position: a stack, or null.
 */
function placeInColumns(grid, enemies, rules, siegeSlot) {
  const columns = Array.from({ length: ROW_SIZE }, (_, c) => enemies.filter((e) => e.column === c));
  if (columns.every((c) => c.length === 0)) return grid;
  const isRanged = (r) => r.unit.role !== 'melee';
  const boost = (r) => vampiricFactor(r.unit, grid.vampiricStacks);

  const inColumn = (r, c) => {
    if (columns[c].length === 0) return { ...r, arrows: 0 };
    const rated = rate(r, columns[c], rules);
    return {
      ...r,
      ...rated,
      strength: rated.strength * boost(r),
      hold: rated.hold * boost(r),
      army: { counter: r.counter },
      // The game's red arrows: enemy stacks of this column that hit this stack harder.
      arrows: columns[c].filter((e) => matchup(e.unit, r.unit, rules).factor > 1).length,
    };
  };
  const table = (stacks) => stacks.map((r) => Array.from({ length: ROW_SIZE }, (_, c) => inColumn(r, c)));
  const front = table(grid.front);
  const back = table(grid.back);
  const pad = (n) => Array.from({ length: ROW_SIZE }, (_, i) => (i < n ? i : null));
  const frontOrders = permutations(pad(front.length));
  // Row II: the siege weapon's position stays empty.
  const backOrders = permutations(pad(back.length)).filter((order) => siegeSlot === null || order[siegeSlot] === null);
  const scale = Math.max(...[...front, ...back].flat().map((r) => r.strength), 1);
  const holdScale = Math.max(...front.flat().map((r) => r.hold), 1);

  let best = null;
  for (const f of new Set(frontOrders.map((o) => o.join()))) {
    const fo = f.split(',').map((x) => (x === '' ? null : Number(x)));
    for (const b of new Set(backOrders.map((o) => o.join()))) {
      const bo = b.split(',').map((x) => (x === '' ? null : Number(x)));
      let total = 0;
      let tie = 0;
      for (let c = 0; c < ROW_SIZE; c += 1) {
        const fr = fo[c] === null ? null : front[fo[c]][c];
        const br = bo[c] === null ? null : back[bo[c]][c];
        if (fr) total += fr.strength;
        if (br) total += br.strength * (isRanged(br) ? 1 : BACK_ROW_MELEE);
        if (fr && br) tie += (fr.hold / holdScale) * (br.strength / scale);
        if (fr && c === siegeSlot) tie -= fr.hold / holdScale;
      }
      const score = total / scale + tie * 1e-6;
      if (!best || score > best.score + 1e-12) best = { score, fo, bo };
    }
  }
  return {
    ...grid,
    front: best.fo.map((i, c) => (i === null ? null : front[i][c])),
    back: best.bo.map((i, c) => (i === null ? null : back[i][c])),
    byColumn: true,
  };
}

/**
 * Enemy stacks may carry `column` (0-3), their position in the enemy panel:
 * column k of the enemy faces column k of your grid.
 * @param {{unit: object, count: number, column?: number}[]} enemyStacks
 * @param {{unit: object, count: number}[]} rosterStacks
 * @param {{siegeSlot?: number|null}} [options] position in row II (0-3) taken by a siege weapon
 * @returns {null | { ranking: object[], grid: { front: object[], back: object[] }, enemyPower: number, gridPower: number }}
 */
export function recommend(enemyStacks, rosterStacks, rules, options = {}) {
  // Some battles require a siege weapon: one only, at a given position in row II.
  const siegeSlot = Number.isInteger(options.siegeSlot) && options.siegeSlot >= 0 && options.siegeSlot < ROW_SIZE ? options.siegeSlot : null;
  const enemyVampiric = countVampiric(enemyStacks);
  const enemies = enemyStacks
    .filter((s) => s.count > 0)
    .map((s) => ({ ...s, boost: vampiricFactor(s.unit, enemyVampiric) }));
  if (enemies.length === 0) return null;

  const rated = rosterStacks.map((stack) => rate(stack, enemies, rules));
  const picked = pickGrid(rated, siegeSlot === null ? ROW_SIZE : ROW_SIZE - 1, siegeSlot);
  const inGrid = new Set([...picked.front, ...picked.back].map((r) => r.source ?? r));
  const grid = placeInColumns(picked, enemies, rules, siegeSlot);

  for (const r of rated) {
    r.inGrid = inGrid.has(r);
    if (r.inGrid && r.unit.vampiric && grid.vampiricStacks > 1) {
      const boost = vampiricFactor(r.unit, grid.vampiricStacks);
      r.strength *= boost;
      r.reasons.push({
        kind: 'good',
        text: `+${Math.round((boost - 1) * 100)}% Damage and Life from ${grid.vampiricStacks - 1} other Vampiric stacks`,
      });
    }
  }

  const byStrength = (a, b) => b.strength - a.strength;
  return {
    ranking: [...rated].sort((a, b) => b.counter - a.counter || byStrength(a, b)),
    // With enemy columns known, each row has one entry per position (a stack or null).
    grid: { front: grid.front, back: grid.back, siegeSlot, byColumn: !!grid.byColumn },
    enemyPower: enemies.reduce((sum, e) => sum + e.count * e.unit.power, 0),
    gridPower: [...inGrid].reduce((sum, r) => sum + r.power, 0),
  };
}
