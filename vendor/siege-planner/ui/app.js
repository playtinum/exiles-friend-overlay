import { buildCatalog, parseCount, formatCount } from '../core/units.js';
import { recommend } from '../core/scoring.js';
import { recognize, makeTemplate, tileVector } from '../core/recognize.js';
import { toEnemySlots, toRoster } from '../core/apply.js';
import { loadData, loadState, saveState, portraitUrl, loadLearned, saveLearned } from '../platform/storage.js';
import { decodeImage, loadPixels, onScreenshot } from '../platform/images.js';
import { openReview } from './review.js';

// Slot order follows the enemy panel in game: row II (ranged) on top, row I (melee) below.
const ENEMY_ROWS = [
  { label: 'II', role: 'ranged' },
  { label: 'I', role: 'melee' },
];
const OWN_ROWS = [
  { label: 'I', role: 'melee', key: 'front' },
  { label: 'II', role: 'ranged', key: 'back' },
];
const ROW_SIZE = 4;

const $ = (id) => document.getElementById(id);

/** Tiny element builder: h('div', { class: 'x', onclick }, child, 'text') */
function h(tag, props = {}, ...children) {
  const el = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value == null || value === false) continue;
    if (key.startsWith('on')) el.addEventListener(key.slice(2), value);
    else if (key === 'class') el.className = value;
    else el.setAttribute(key, value === true ? '' : value);
  }
  el.append(...children.filter((c) => c != null && c !== false));
  return el;
}

let catalog;
let rules;
const state = { enemy: Array(ROW_SIZE * 2).fill(null), roster: [], siegeSlot: null, collapsed: [] };

function persist() {
  saveState(state);
}

function restore() {
  const saved = loadState();
  if (!saved) return;
  const known = (s) => s && catalog.byId.has(s.id);
  if (Array.isArray(saved.enemy))
    state.enemy = state.enemy.map((_, i) => (known(saved.enemy[i]) ? saved.enemy[i] : null));
  if (Array.isArray(saved.roster)) state.roster = mergeSame(saved.roster.filter(known));
  if (Number.isInteger(saved.siegeSlot) && saved.siegeSlot >= 0 && saved.siegeSlot < ROW_SIZE) state.siegeSlot = saved.siegeSlot;
  if (Array.isArray(saved.collapsed)) state.collapsed = saved.collapsed.filter((id) => typeof id === 'string');
}

/** Every section with a header folds to its header line; which ones are folded is kept. */
function setupCollapsing() {
  for (const section of document.querySelectorAll('section.module')) {
    const header = section.querySelector(':scope > header');
    const title = header?.querySelector('h2');
    if (!title || !section.id) continue;
    const button = h('button', { type: 'button', class: 'fold' });
    const apply = () => {
      const folded = state.collapsed.includes(section.id);
      section.classList.toggle('collapsed', folded);
      button.setAttribute('aria-expanded', String(!folded));
      button.title = folded ? 'Show this section' : 'Hide this section';
      button.setAttribute('aria-label', button.title);
    };
    button.addEventListener('click', () => {
      state.collapsed = state.collapsed.includes(section.id)
        ? state.collapsed.filter((id) => id !== section.id)
        : [...state.collapsed, section.id];
      persist();
      apply();
    });
    title.prepend(button);
    apply();
  }
}

/** The enemy slots are row II then row I: the column is the position within the row. */
const toEnemyStacks = (slots) =>
  slots
    .map((e, i) => e && { unit: catalog.byId.get(e.id), count: e.count, ranked: !!e.ranked, column: i % ROW_SIZE })
    .filter(Boolean);

const toStacks = (entries) =>
  entries.filter(Boolean).map((e) => ({ unit: catalog.byId.get(e.id), count: e.count, ranked: !!e.ranked }));

/** One troop entry per unit and rank: entries that have become the same are added up. */
function mergeSame(roster) {
  const out = [];
  for (const e of roster) {
    const same = out.find((o) => o.id === e.id && !!o.ranked === !!e.ranked);
    if (same) same.count += e.count;
    else out.push(e);
  }
  return out;
}

/** The pennant the game shows on a stack of a higher rank. */
const pennant = () => h('span', { class: 'pennant', title: 'Higher rank', 'aria-label': 'Higher rank' });

// ---------- tiles ----------

function countInput(entry, onChange) {
  return h('input', {
    class: 'count',
    type: 'text',
    inputmode: 'numeric',
    value: entry.count ? formatCount(entry.count) : '',
    placeholder: '0',
    'aria-label': 'Count',
    onclick: (e) => e.stopPropagation(),
    onfocus: (e) => e.target.select(),
    oninput: (e) => {
      entry.count = parseCount(e.target.value);
      onChange();
    },
    onblur: (e) => {
      e.target.value = entry.count ? formatCount(entry.count) : '';
    },
  });
}

function tile(unit, ...children) {
  return h(
    'div',
    { class: 'tile', title: unit.name, style: `background-image:url("${portraitUrl(unit, 'medium')}")` },
    h('span', { class: 'tile-name' }, unit.name),
    ...children,
  );
}

const emptyTile = (role, props = {}) =>
  h('button', { type: 'button', class: `tile empty ${role}`, ...props }, role === 'melee' ? '⚔' : '➶');

const rowLabel = (label) => h('span', { class: 'row-label' }, label);

// ---------- enemy ----------

function renderEnemy() {
  const grid = $('enemy-grid');
  grid.replaceChildren();
  ENEMY_ROWS.forEach((row, r) => {
    for (let c = 0; c < ROW_SIZE; c += 1) {
      const index = r * ROW_SIZE + c;
      const entry = state.enemy[index];
      const pick = () =>
        openPicker({
          title: `Enemy row ${row.label}`,
          role: row.role,
          onPick: (unit) => {
            state.enemy[index] = { id: unit.id, count: entry?.count ?? 0 };
            persist();
            renderEnemy();
            renderResult();
            grid.querySelectorAll('.count')[state.enemy.slice(0, index + 1).filter(Boolean).length - 1]?.focus();
          },
        });
      if (!entry) {
        grid.append(emptyTile(row.role, { onclick: pick, 'aria-label': `Pick a unit for row ${row.label}` }));
        continue;
      }
      const el = tile(
        catalog.byId.get(entry.id),
        entry.ranked && pennant(),
        h('button', {
          type: 'button', class: 'tile-remove', 'aria-label': 'Remove',
          onclick: (e) => {
            e.stopPropagation();
            state.enemy[index] = null;
            persist();
            renderEnemy();
            renderResult();
          },
        }, '✕'),
        countInput(entry, () => { persist(); renderResult(); }),
      );
      el.addEventListener('click', pick);
      grid.append(el);
    }
    grid.append(rowLabel(row.label));
  });
}

// ---------- roster ----------

function renderRoster() {
  const list = $('roster');
  list.replaceChildren();
  if (state.roster.length === 0) list.append(h('p', { class: 'muted' }, 'No units yet.'));
  for (const entry of state.roster) {
    const unit = catalog.byId.get(entry.id);
    list.append(
      h('div', { class: 'roster-row' },
        h('img', { src: portraitUrl(unit, 'small'), alt: '', width: 32, height: 32 }),
        h('span', { class: 'who' }, unit.name),
        h('span', { class: 'muted small' }, `${unit.faction} · ${unit.role}`),
        h('button', {
          type: 'button', class: `icon rank-toggle${entry.ranked ? ' active' : ''}`,
          'aria-pressed': String(!!entry.ranked),
          title: entry.ranked
            ? 'Higher rank (pennant on the tile): click for the base rank'
            : 'Base rank: click if this stack has the pennant of a higher rank',
          onclick: () => {
            if (entry.ranked) delete entry.ranked;
            else entry.ranked = true;
            state.roster = mergeSame(state.roster);
            persist();
            renderRoster();
            renderResult();
          },
        }, pennant()),
        countInput(entry, () => { persist(); renderResult(); }),
        h('button', {
          type: 'button', class: 'icon', 'aria-label': `Remove ${unit.name}`,
          onclick: () => {
            state.roster = state.roster.filter((e) => e !== entry);
            persist();
            renderRoster();
            renderResult();
          },
        }, '✕'),
      ),
    );
  }
}

// ---------- result ----------

const counterClass = (counter) => (counter >= 1.15 ? 'good' : counter <= 0.87 ? 'bad' : 'even');

function renderResult() {
  const rosterStacks = toStacks(state.roster);
  const result = recommend(toEnemyStacks(state.enemy), rosterStacks, rules, { siegeSlot: state.siegeSlot });
  const setSiege = (slot) => { state.siegeSlot = slot; persist(); renderResult(); };

  $('siege-weapons').replaceChildren(
    ...[null, 0, 1, 2, 3].map((slot) =>
      h('button', {
        type: 'button', class: `chip${slot === state.siegeSlot ? ' active' : ''}`,
        'aria-pressed': String(slot === state.siegeSlot),
        onclick: () => setSiege(slot),
      }, slot === null ? 'None' : String(slot + 1)),
    ),
  );

  $('enemy-power').textContent = formatCount(result?.enemyPower ?? 0);
  $('roster-power').textContent = formatCount(rosterStacks.reduce((sum, s) => sum + s.count * s.unit.power, 0));
  $('grid-power').textContent = formatCount(result?.gridPower ?? 0);

  const grid = $('result-grid');
  const ranking = $('ranking');
  grid.replaceChildren();
  ranking.replaceChildren();

  const hint = !result
    ? 'Enter at least one enemy unit with a count.'
    : rosterStacks.length === 0
      ? 'Add your troops to get a recommendation.'
      : `Best line-up for ${state.siegeSlot === null ? 8 : 7} slots against this enemy: row I takes the melee stacks that hold best, row II ranged stacks first: a melee stack there stands behind row I and does not fight, so it only fills a slot that no ranged stack can take. Each stack then gets the column where it matches the enemy stacks opposite best; the rating on a tile is for its column, and red arrows count the enemy stacks there that hit it harder, as in game. A stack far larger than the others is split over several slots of row I, so split it in game to the counts shown. Stacks of a higher rank (pennant) stay separate. A red rating means the unit is a poor match and only fills the slot.`;
  $('result-hint').textContent = hint;
  if (!result) return;

  for (const row of OWN_ROWS) {
    const siege = row.key === 'back' ? result.grid.siegeSlot : null;
    const picked = [...result.grid[row.key]];
    for (let c = 0; c < ROW_SIZE; c += 1) {
      if (c === siege) {
        grid.append(h('button', { type: 'button', class: 'tile siege', title: 'Siege weapon: click to remove', onclick: () => setSiege(null) }, h('span', {}, 'Siege weapon')));
        continue;
      }
      const r = result.grid.byColumn ? picked[c] : picked.shift();
      grid.append(
        r
          ? tile(r.unit, r.ranked && pennant(), h('span', { class: `badge ${counterClass(r.counter)}`, title: 'Counter rating against the enemy stacks of this column' }, `×${r.counter.toFixed(2)}`), r.arrows > 0 && h('span', { class: 'arrows', title: `${r.arrows} enemy stack${r.arrows > 1 ? 's' : ''} in this column hit this unit harder (the game shows red arrows)` }, '▼'.repeat(r.arrows)), h('span', { class: 'count' }, formatCount(r.count)))
          : emptyTile(row.role, { disabled: true }),
      );
    }
    grid.append(rowLabel(row.label));
  }

  for (const r of result.ranking) {
    ranking.append(
      h('div', { class: `rank ${counterClass(r.counter)}${r.inGrid ? '' : ' benched'}` },
        h('img', { src: portraitUrl(r.unit, 'small'), alt: '', width: 32, height: 32 }),
        h('div', { class: 'rank-body' },
          h('div', { class: 'rank-head' },
            h('span', { class: 'who' }, r.unit.name),
            r.ranked && pennant(),
            h('span', { class: 'muted small' }, `${formatCount(r.count)} · ${r.unit.role}`),
            r.inGrid && h('span', { class: 'tag' }, 'in grid'),
            r.inGrid && counterClass(r.counter) === 'bad' && h('span', { class: 'tag weak' }, 'weak here, but nothing better'),
          ),
          ...r.reasons.map((reason) => h('p', { class: `reason ${reason.kind}` }, reason.text)),
          r.reasons.length === 0 && h('p', { class: 'reason muted' }, 'No counter either way.'),
          ...r.notes.map((note) => h('p', { class: 'reason muted' }, `Not scored: ${note.text}`)),
        ),
        h('span', { class: 'badge', title: 'Counter rating: 1 is even, higher is better' }, `×${r.counter.toFixed(2)}`),
      ),
    );
  }
}

// ---------- picker ----------

const picker = { role: 'all', faction: 'all', onPick: null, exclude: new Set() };

function chips(container, options, current, onSelect) {
  container.replaceChildren(
    ...options.map((option) =>
      h('button', {
        type: 'button', class: `chip${option === current ? ' active' : ''}`,
        onclick: () => onSelect(option),
      }, option === 'all' ? 'All' : option[0].toUpperCase() + option.slice(1)),
    ),
  );
}

function renderPicker() {
  const factions = ['all', ...new Set(catalog.units.map((u) => u.faction))];
  chips($('picker-roles'), ['all', 'melee', 'ranged'], picker.role, (role) => { picker.role = role; renderPicker(); });
  chips($('picker-factions'), factions, picker.faction, (faction) => { picker.faction = faction; renderPicker(); });

  const query = $('picker-search').value.trim().toLowerCase();
  const matches = catalog.units.filter((u) => {
    if (picker.exclude.has(u.id)) return false;
    if (picker.role !== 'all' && u.role !== picker.role) return false;
    if (picker.faction !== 'all' && u.faction !== picker.faction) return false;
    if (!query) return true;
    const haystack = [u.name, u.faction, u.role, ...u.tags, ...u.traits.map((t) => t.text)].join(' ').toLowerCase();
    return query.split(/\s+/).every((word) => haystack.includes(word));
  });

  $('picker-list').replaceChildren(
    ...matches.map((unit) =>
      h('button', {
        type: 'button', class: 'pick',
        title: unit.traits.map((t) => t.text).join('\n'),
        onclick: () => { $('picker').close(); picker.onPick(unit); },
      },
        h('img', { src: portraitUrl(unit, 'medium'), alt: '', loading: 'lazy' }),
        h('span', { class: 'who' }, unit.name),
        h('span', { class: 'muted small' }, [unit.faction, ...unit.tags].join(' · ')),
        h('span', { class: 'muted small num' }, `Power ${unit.power}`),
      ),
    ),
  );
  if (matches.length === 0) $('picker-list').append(h('p', { class: 'muted' }, 'No unit matches.'));
}

function openPicker({ title, role = 'all', exclude = [], onPick }) {
  Object.assign(picker, { role, faction: 'all', onPick, exclude: new Set(exclude) });
  $('picker-title').textContent = title;
  $('picker-search').value = '';
  renderPicker();
  $('picker').showModal();
  $('picker-search').focus();
}

// ---------- screenshots ----------

let digits;
let templates; // loaded on the first screenshot

async function loadTemplates() {
  const base = await Promise.all(
    catalog.units.map(async (unit) => makeTemplate(unit.id, await loadPixels(portraitUrl(unit, 'medium')))),
  );
  const learned = loadLearned()
    .filter((t) => catalog.byId.has(t.unitId))
    .map((t) => ({ unitId: t.unitId, vector: Float32Array.from(t.vector) }));
  return [...base, ...learned];
}

/** A correction in the review becomes an extra template, so the same tile is recognized next time. */
function learn(pixels, corrections) {
  if (corrections.length === 0) return;
  const learned = loadLearned();
  for (const item of corrections) {
    const vector = tileVector(pixels, item.rect);
    templates.push({ unitId: item.unitId, vector });
    learned.push({ unitId: item.unitId, vector: Array.from(vector, (v) => Math.round(v * 1e4) / 1e4) });
  }
  saveLearned(learned);
}

async function handleScreenshot(blob) {
  const status = $('screenshot-status');
  const idle = status.dataset.idle ?? (status.dataset.idle = status.textContent);
  const say = (text, error = false) => {
    status.textContent = text;
    status.classList.toggle('error-text', error);
  };
  if (document.querySelector('dialog[open]')) return;
  say('Reading the screenshot…');
  try {
    const { pixels, bitmap } = await decodeImage(blob);
    templates ??= await loadTemplates();
    digits ??= await loadData('digits');
    // Let the status text paint before the heavy work starts.
    await new Promise((resolve) => setTimeout(resolve, 30));
    const result = recognize(pixels, templates, digits);
    if (result.blocks.every((b) => b.role === 'other')) {
      say('No army tiles found in this image. The count boxes under the portraits must be visible.', true);
      return;
    }
    say(idle);
    openReview({
      result, bitmap, catalog, h, openPicker,
      onApply: ({ target, replace, block, items, allItems }) => {
        const stacks = items.map((i) => ({ unitId: i.unitId, count: i.count ?? 0, row: i.row, col: i.col, ranked: !!i.ranked }));
        if (target === 'enemy') {
          state.enemy = toEnemySlots(stacks, block, (id) => catalog.byId.get(id).role);
        } else {
          state.roster = toRoster(stacks, state.roster, replace);
        }
        learn(pixels, allItems.filter((i) => !i.excluded && i.unitId !== i.original));
        persist();
        renderEnemy();
        renderRoster();
        renderResult();
      },
    });
  } catch (error) {
    console.error(error);
    say(`Could not read this image: ${error.message}`, true);
  }
}

// ---------- start ----------

async function start() {
  try {
    const [units, rulesJson, overrides] = await Promise.all([loadData('units'), loadData('rules'), loadData('overrides')]);
    rules = rulesJson;
    catalog = buildCatalog(units, rules, overrides);
  } catch (error) {
    $('notice').textContent = `${error.message}. Start the page with "npm start"; opening the file directly does not work.`;
    $('notice').hidden = false;
    return;
  }

  restore();
  setupCollapsing();

  $('picker-search').addEventListener('input', renderPicker);
  $('picker-close').addEventListener('click', () => $('picker').close());
  $('enemy-clear').addEventListener('click', () => {
    state.enemy.fill(null);
    persist();
    renderEnemy();
    renderResult();
  });
  $('roster-add').addEventListener('click', () =>
    openPicker({
      title: 'Add one of your units',
      // A unit can be in the list twice: once per rank.
      exclude: state.roster.filter((e) => state.roster.some((o) => o.id === e.id && !!o.ranked !== !!e.ranked)).map((e) => e.id),
      onPick: (unit) => {
        const base = state.roster.some((e) => e.id === unit.id && !e.ranked);
        state.roster.push(base ? { id: unit.id, count: 0, ranked: true } : { id: unit.id, count: 0 });
        persist();
        renderRoster();
        renderResult();
        $('roster').querySelector('.roster-row:last-child .count')?.focus();
      },
    }),
  );

  onScreenshot($('screenshot-file'), handleScreenshot);

  renderEnemy();
  renderRoster();
  renderResult();
}

start();
