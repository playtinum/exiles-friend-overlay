# Item logic is vendored from LazyPoe2 (GPL-3.0), built with Vite

Status: proposed with [spec 0004](../spec/0004-price-check-module.md).

The Item parser, the mod data and the trade query builder are taken from [LazyPoe2](https://github.com/andyanthoine/LazyPoe2) instead of being written again: they are several thousand lines of game knowledge with tests, kept current by their author, and the Crafting Module will need the same parts. LazyPoe2 is licensed under GPL-3.0, so Exiles Friend Overlay becomes GPL-3.0 as a whole: fine for private use, and if it is ever given to others it must come with its source under the same licence. The vendored code is TypeScript, so the web UI gets a Vite build; the pages stay framework-free.

## Considered Options

- **Write the logic ourselves** from the same public data (RePoE, the Trade Site's stat list): keeps the licence free, but repeats months of work and its upkeep; rejected.
- **Keep using LazyPoe2 beside the Overlay**: no work, but the owner dislikes its interface and wants one tool.
- **Fork LazyPoe2 and restyle it**: every upstream update would conflict with the restyled Vue components; taking only the logic keeps the seam small.
- **Take over its Vue components too**: would bring Vue and LazyPoe2's look into the Overlay; rejected.

## Consequences

- `vendor/lazypoe2/` is pinned to an upstream commit; a sync script refreshes the data and reports changed code. Changed files are marked as changed.
- A `LICENSE` (GPL-3.0) and a notice naming LazyPoe2 and its data sources (RePoE PoE2, poe2db, Exiled Exchange 2) are added.
- The web UI is no longer served as plain files: `npm run build` runs before `tauri build`, and the browser mocks are served by Vite.
- The mod data ages with every game patch until the next sync.
