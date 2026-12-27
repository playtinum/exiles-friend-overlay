// Review dialog: shows what was recognized in a screenshot, lets the user
// correct units and counts, and hands the result back.

import { formatCount, parseCount } from '../core/units.js';
import { cropCanvas } from '../platform/images.js';
import { portraitUrl } from '../platform/storage.js';

const $ = (id) => document.getElementById(id);
const BLOCK_TITLES = { grid: 'Army', army: 'Your Army', reserve: 'Reserve Troops' };

/**
 * @param options.result output of core/recognize.js
 * @param options.bitmap the screenshot, for the tile crops
 * @param options.catalog unit catalog
 * @param options.h element builder
 * @param options.openPicker opens the unit picker
 * @param options.onApply ({ target: 'enemy'|'roster', replace: boolean, block, items }) => void
 */
export function openReview({ result, bitmap, catalog, h, openPicker, onApply }) {
  const blocks = result.blocks.filter((b) => b.role !== 'other');
  const skipped = result.blocks.length - blocks.length;
  const items = blocks.flatMap((block) =>
    block.stacks.map((stack) => ({ ...stack, block, original: stack.unitId, excluded: false })),
  );

  const isArmyScreen = result.kind === 'army';
  let target = isArmyScreen || !blocks[0].enemy ? 'roster' : 'enemy';
  $('review-replace').checked = isArmyScreen;

  const used = () => {
    // As the enemy, only one grid can be used: the first block.
    const pool = target === 'enemy' ? items.filter((i) => i.block === blocks[0]) : items;
    return pool.filter((i) => !i.excluded);
  };

  const powerOf = (block) =>
    items
      .filter((i) => i.block === block && !i.excluded)
      .reduce((sum, i) => sum + (i.count ?? 0) * catalog.byId.get(i.unitId).power, 0);

  function renderSummary() {
    document.querySelectorAll('#review-blocks .block-power').forEach((el, i) => {
      el.textContent = formatCount(powerOf(blocks[i]));
    });
    const active = used();
    const doubts = active.filter((i) => i.unsure.unit || i.unsure.count).length;
    $('review-summary').replaceChildren(
      `${active.length} stacks. Compare the Power below with the number in game: if it matches, everything was read correctly.`,
      doubts ? h('span', { class: 'warn' }, ` ${doubts} marked yellow: please check.`) : '',
      skipped ? ' Commander armies are ignored.' : '',
    );
    $('review-replace-row').hidden = target !== 'roster';
  }

  function renderTarget() {
    $('review-target').replaceChildren(
      ...[['enemy', 'Use as enemy army'], ['roster', 'Use as your troops']].map(([value, label]) =>
        h('button', {
          type: 'button', class: `chip${target === value ? ' active' : ''}`,
          onclick: () => { target = value; render(); },
        }, label),
      ),
    );
  }

  function card(item) {
    const unit = catalog.byId.get(item.unitId);
    const ignored = item.excluded || (target === 'enemy' && item.block !== blocks[0]);
    return h('div', {
      class: `review-card${ignored ? ' excluded' : ''}`,
      style: `grid-column:${item.col + 1};grid-row:${item.row + 1}`,
    },
      cropCanvas(bitmap, item.rect, 112, 94),
      h('button', {
        type: 'button', class: `review-unit${item.unsure.unit ? ' unsure' : ''}`,
        title: 'Click to change the unit',
        onclick: () =>
          openPicker({
            title: 'Which unit is this?',
            onPick: (picked) => {
              item.unitId = picked.id;
              item.unsure = { ...item.unsure, unit: false };
              render();
            },
          }),
      },
        h('img', { src: portraitUrl(unit, 'small'), alt: '', width: 24, height: 24 }),
        h('span', { class: 'who' }, unit.name),
      ),
      h('div', { class: 'review-count' },
        h('input', {
          type: 'text', inputmode: 'numeric', 'aria-label': `Count of ${unit.name}`,
          class: item.unsure.count ? 'unsure' : '',
          value: item.count == null ? '' : formatCount(item.count),
          placeholder: '?',
          onfocus: (e) => e.target.select(),
          oninput: (e) => {
            item.count = parseCount(e.target.value);
            item.unsure = { ...item.unsure, count: false };
            e.target.classList.remove('unsure');
            renderSummary();
          },
        }),
        h('button', {
          type: 'button', class: `icon rank-toggle${item.ranked ? ' active' : ''}`,
          'aria-pressed': String(!!item.ranked),
          title: item.ranked ? 'Higher rank (pennant): click if this is the base rank' : 'Base rank: click if the tile has the pennant of a higher rank',
          onclick: () => { item.ranked = !item.ranked; render(); },
        }, h('span', { class: 'pennant', 'aria-label': 'Higher rank' })),
        h('button', {
          type: 'button', class: 'icon', title: item.excluded ? 'Use this stack' : 'Leave this stack out',
          'aria-label': item.excluded ? 'Use this stack' : 'Leave this stack out',
          onclick: () => { item.excluded = !item.excluded; render(); },
        }, item.excluded ? '↺' : '✕'),
      ),
    );
  }

  function render() {
    renderTarget();
    renderSummary();
    $('review-blocks').replaceChildren(
      ...blocks.map((block) =>
        h('section', { class: 'review-block' },
          h('h3', {}, `${block.enemy ? 'Enemy army' : BLOCK_TITLES[block.role]} · Power `, h('span', { class: 'num block-power' }, formatCount(powerOf(block)))),
          h('div', { class: 'review-grid' }, ...items.filter((i) => i.block === block).map(card)),
        ),
      ),
    );
  }

  const dialog = $('review');
  $('review-apply').onclick = () => {
    dialog.close();
    onApply({ target, replace: $('review-replace').checked, block: blocks[0], items: used(), allItems: items });
  };
  $('review-cancel').onclick = () => dialog.close();
  $('review-close').onclick = () => dialog.close();
  render();
  dialog.showModal();
}
