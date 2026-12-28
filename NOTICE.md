# Notices

Exiles Friend Overlay is free software under the GNU General Public License, version 3 ([LICENSE](LICENSE)).

Path of Exile is a trademark of Grinding Gear Games. This tool is not affiliated with or endorsed by Grinding Gear Games.

## LazyPoe2

The Item logic and game data under [vendor/lazypoe2](vendor/lazypoe2) are copied from [LazyPoe2](https://github.com/andyanthoine/LazyPoe2) by Andy Anthoine, licensed under GPL-3.0. Which files, from which commit, and which were changed here is recorded in [vendor/lazypoe2/SOURCE.md](vendor/lazypoe2/SOURCE.md).

LazyPoe2 names these sources for its data, which therefore apply to the vendored copies as well:

- Mod data: [RePoE PoE2](https://repoe-fork.github.io/poe2/), extracted from the game files.
- Essences and mod spawn weights: [poe2db](https://poe2db.tw/).
- French texts: [Exiled Exchange 2](https://github.com/Kvan7/Exiled-Exchange-2)'s data (MIT licence).
- Crafting catalogue (the names of the Craft Methods and Materials): [RePoE PoE2](https://repoe-fork.github.io/poe2/) base items and public economy overviews of [poe.ninja](https://poe.ninja/).
- Catalysts, augments and Runeforging recipes: [poe2db](https://poe2db.tw/).

## Siege Planner

The files under [vendor/siege-planner](vendor/siege-planner) (`core`, `ui`) are copied from the Exiles Friend Siege Planner, by the author of this project; which commit is recorded in [vendor/siege-planner/SOURCE.md](vendor/siege-planner/SOURCE.md).

The unit data under [src/public/siege-data](src/public/siege-data) (`units.json`) was generated from [poe2db](https://poe2db.tw/us/Conquerors_of_Wraeclast_league), whose content is under CC BY-NC-SA 3.0. The portraits under `src/public/siege-data/portraits` are artwork © Grinding Gear Games, downloaded from poe2db. Neither is covered by this project's GPL-3.0 licence. The app itself never contacts either site.

## Icons

The images under [src/crafting/icons](src/crafting/icons) are artwork © Grinding Gear Games. They were downloaded from the game's official image host (`web.poecdn.com`) by [scripts/fetch-crafting-icons.mjs](scripts/fetch-crafting-icons.mjs), which records each image's source path and hash in `index.json`. They are not covered by this project's GPL-3.0 licence and are not part of LazyPoe2. The app itself never contacts the image host.
