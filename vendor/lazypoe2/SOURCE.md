# Vendored from LazyPoe2

Written by `scripts/sync-lazypoe2.mjs`; do not edit by hand.

- Upstream: https://github.com/andyanthoine/LazyPoe2 (GPL-3.0, see `LICENSE` in this folder)
- Commit: `b51dbd1539afc383936c3bed1990c2d3f297794b` (2026-12-23)
- Mod data: version 1.0.0.5.3, generated 2026-12-23T13:41:44.741Z

The files keep their upstream paths so that they can be copied unchanged.

## Data (always replaced by a sync)

- `src/data/mod-data.json`
- `src/data/trade-data.json`
- `src/data/instilling.json`
- `src/data/kalguuran-skills.json`
- `src/data/granted-skills-fr.json`
- `src/data/crafting-catalogue.json`
- `src/data/utility-crafting.json`
- `src/data/runeforging.json`

## Code, tests and fixtures (unchanged copies unless listed below)

- `src/item/parser.ts`
- `src/item/weapon.ts`
- `src/item/possible-mods.ts`
- `src/item/french.ts`
- `src/item/instilling.ts`
- `src/item/gem-trade.ts`
- `src/item/trade.ts`
- `src/item/trade-listing.ts`
- `src/item/listing-item.ts`
- `src/item/listing-currency-filter.ts`
- `src/item/listing-sale-type.ts`
- `src/item/latest-search.ts`
- `src/item/currency.ts`
- `src/item/craft-catalogue.ts`
- `src/item/craft-simulation.ts`
- `src/item/utility-crafting.ts`
- `src/item/specialised-crafting.ts`
- `src/item/quality.ts`
- `src/item/chances.ts`
- `src/item/item-work.ts`
- `src/item/crafting-cost.ts`
- `src/item/saved-work.ts`
- `src/item/advanced-trade.ts`
- `src/item/market.ts`
- `src/item/parser.test.ts`
- `src/item/weapon.test.ts`
- `src/item/possible-mods.test.ts`
- `src/item/trade.test.ts`
- `src/item/listing-item.test.ts`
- `src/item/listing-currency-filter.test.ts`
- `src/item/listing-sale-type.test.ts`
- `src/item/latest-search.test.ts`
- `src/item/currency.test.ts`
- `src/item/craft-catalogue.test.ts`
- `src/item/craft-simulation.test.ts`
- `src/item/crafting-errors.test.ts`
- `src/item/utility-crafting.test.ts`
- `src/item/specialised-crafting.test.ts`
- `src/item/runeforging-flux.test.ts`
- `src/item/gem-infuser.test.ts`
- `src/item/quality-and-flux.test.ts`
- `src/item/chances.test.ts`
- `src/item/item-work.test.ts`
- `src/item/instilling.test.ts`
- `src/item/saved-work.test.ts`
- `src/item/fixtures/*.txt` (17 files)
- `src/item/fixtures/saved-craft-0.3.33.json`

## Changed here (GPL-3.0 section 5a)

None.

## Written here, at an upstream path

- `src/settings.ts`: only the `SaleType` type that trade.ts imports; upstream's file is the app's whole settings store
- `src/mod-data.ts`: only `modData` (the bundled data, one object) and `readItem`, which currency.ts and two tests import; upstream's file is the mod data store with Vue, Tauri events and a daily download
