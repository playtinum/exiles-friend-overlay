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

## Icons

The images under [src/crafting/icons](src/crafting/icons) are artwork © Grinding Gear Games. They were downloaded from the game's official image host (`web.poecdn.com`) by [scripts/fetch-crafting-icons.mjs](scripts/fetch-crafting-icons.mjs), which records each image's source path and hash in `index.json`. They are not covered by this project's GPL-3.0 licence and are not part of LazyPoe2. The app itself never contacts the image host.
