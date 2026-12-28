# Spec 0005: Crafting Module

Status: accepted by the owner on 2026-12-27; nothing is implemented. The former open questions are settled and recorded under "Decisions" (7 to 13).
Context: read [GLOSSARY.md](../../GLOSSARY.md), [spec 0004](0004-price-check-module.md) (the Price Check, whose hotkey, item copy, window technique and vendoring this spec reuses), [ADR 0004](../adr/0004-item-text-and-trade-site-for-the-price-check.md) and [ADR 0005](../adr/0005-vendored-lazypoe2-code-and-a-vite-build.md) first. The other Modules, the Group and the Layout stay exactly as they are.

## Goal

The owner wants to plan a craft without leaving the game and without LazyPoe2's window: hover an Item, press a key, and see which Craft Methods work on it, what each can do, and how the Item looks after a chain of Craft Steps. The logic is LazyPoe2's "Advanced Crafting" (GPL-3.0), taken unchanged as in spec 0004; the window is built new in the Overlay's look.

It is a **simulation only**. Nothing is crafted in the game, no random result is rolled or invented: the user says what each step's result was (or the one they want to plan with), and what LazyPoe2's data does not know is said, not guessed.

## What LazyPoe2 has (findings, commit `b51dbd1`)

- **Advanced Crafting** (`AdvancedCrafting.vue`, `CraftingView.vue`): about 800 methods and materials in 22 families (basic orbs, omens, essences, desecration, reforging, instilling, emotions, alloys, fluxes, Runeforging, quality, catalysts, sockets, runes, soul cores, idols, other augments, corruption, gems, copy/preview/extraction, not used on an item, removed), with a search. Each has a status for the copied item: works (✓), may work (?), does not work (✗, with the reason), information only (i). A chosen method is simulated in **stages** the user answers: mark a modifier on the item, pick the modifier and tier that was added, pick one of several texts, pick a passive skill to instil, enter a number (quality), or confirm. Each finished step is added to a list with its log lines and materials; steps can be undone or reset; omens are ticked per method and used up by one step; some methods need assumptions the copy does not state (socket limit, empty sockets, bench unlocked).
- **Around it**: "Method 1" (experimental guided craft, `craft-method*.ts`, `CraftMethodPlan.vue`), saved crafts (`saved-work.ts`, `SavedList.vue`, `saved.rs` → `saved.json`), prices and step costs (poe.ninja, fetched by `prices.rs`), currency icons (loaded from `web.poecdn.com`), and the separate mod check view (`ItemView.vue`: tiers and what can still roll).
- **Where the logic is**: all of it is TypeScript under `src/item/`, with no DOM; LazyPoe2's Rust side has no crafting rules. The pure files and what they import:

  | File | Lines | Imports (besides files already vendored) |
  |---|---|---|
  | `currency.ts` | 894 | `../mod-data` (for `modData.icons` and `modData.omens` only) |
  | `craft-catalogue.ts` | 430 | `currency`, `specialised-crafting`, `utility-crafting`, `crafting-catalogue.json`, `runeforging.json` |
  | `craft-simulation.ts` | 605 | `craft-catalogue`, `currency`, `quality`, `specialised-crafting`, `utility-crafting`; type only: `saved-work` |
  | `utility-crafting.ts` | 188 | `specialised-crafting`, `utility-crafting.json`, `runeforging.json` |
  | `specialised-crafting.ts` | 63 | none |
  | `quality.ts` | 37 | none |
  | `chances.ts` | 114 | none (types) |
  | `item-work.ts` | 19 | none (types) |
  | `saved-work.ts` | 352 | `craft-catalogue`, `craft-simulation`, `quality`, `advanced-trade` |
  | `advanced-trade.ts`, `market.ts` | 426, 109 | each other, `trade`, `currency`, `trade-data.json` |
  | `craft-method.ts`, `craft-method-goal.ts` | 428, 180 | `craft-catalogue`, `currency` |

  Only one import leads to Vue and Tauri: `currency.ts` → `../mod-data` (LazyPoe2's mod data store with its daily download). The texts the engine returns are English strings with `{name}` placeholders, which LazyPoe2 passes through its `t()`.
- **Network and input in LazyPoe2**: the simulation itself makes no request and sends nothing to the game. Around it, LazyPoe2 fetches prices from poe.ninja, icons from `web.poecdn.com`, and newer mod data from GitHub once a day. Its Advanced Crafting shortcut (none by default) copies the hovered item with the same single `Ctrl+C` as its other shortcuts; the game puts the advanced text (prefix/suffix headers, tiers) on the clipboard with that key, which is what the simulation needs.

## User-visible behaviour

### The Module

- A fourth Module, **Crafting** (id `crafting`), **off by default**. Like the Price Check it has no badge: it is not part of the Group, the Layout preview or `layout.order`, and has no window while idle.
- While it is off, nothing changes: no hotkey is registered, nothing is sent to the game, the clipboard is not read.
- On or off, the Crafting Module makes **no network request**.

### Opening it

1. **Crafting hotkey** (default `Alt+V`): in the game, the user hovers an Item and presses it. The app asks the game to copy the hovered Item once and reads the Item Text from the clipboard once, exactly as the Price Check does, and the **Crafting window** opens with that Item.
2. **`Craft` button in the Price Check window** (in its header, shown only while Crafting is on): opens the Crafting window with the Item the Price Check already holds; nothing is sent to the game. The Price Check window closes.

Pressing the hotkey over another Item puts that Item into the window; the Craft Session of the earlier Item is kept (see "Sessions"). Pressing it with no Item under the cursor does nothing visible.

### The Crafting window

A panel in the Overlay's style (dark, rounded, accent edge). **Narrow** (default): 440 logical pixels wide, one column, the Item above the methods. **Wide**: 800 pixels, two columns (Item left, methods right). A header button (`⇔`) switches; the choice is remembered. Height: as its content needs, up to 80 % of the monitor's height, then scrolling (wide: each column scrolls by itself).

- **Header**: `Crafting`, the Item's name and base type in its rarity colour, item level, `⇔`, `×`. The header is the drag handle.
- **Intro line**, always shown: `A simulation on a copy of the item: nothing is done in the game. You choose the result of each step.`
- **Item notice**, when the engine gives one for the whole Item (relic, a material instead of an Item, unidentified, a copy without prefix/suffix headers): its text, and for the first two `You can still browse every method below.`

**The Item** (heading `Item copied`, or `Simulated item` once there is a Craft Step):

- A property line: quality, Armour / Evasion Rating / Energy Shield / Physical Damage (while the engine still has them), Augment Sockets, gem level, and `Corrupted`, `Sanctified`, `Mirrored`.
- Enchantments, granted skills and socketed effects, one line each.
- `Prefixes 2/3` and `Suffixes 3/3`, each Modifier with its Tier chip (`T1`…), its lines, and a chip for `Fractured`, `Desecrated`, `Crafted`. A Modifier a step added or changed is lit and tagged (`Added`, `Rerolled`, `Upgraded`, `Fractured in a step`).
- While a step asks to mark a Modifier: the question above the Modifiers (`Click the modifier to remove`), the markable ones outlined with a box, a marked one struck through with its label (`To be removed`); a Modifier that cannot be marked shows why. For a random pick: `The game picks it at random: you choose which outcome to simulate, not what the game will do.`, and the chance of each where the engine knows it (`25% each`).
- The session's notes (what the Simulated Item no longer states exactly) and, if the chain cannot go on, why.
- **Steps**: numbered, each with its Craft Method and Omens (`Greater Chaos Orb + Omen of Whittling`) and its log lines (`Removed: …`, `Added: …`). Empty: `None yet: pick a method, then the result you got or want.`
- **Materials used**: the Materials of all steps added up by name, each with its icon (`3 × Chaos Orb, 1 × Omen of Whittling`). No prices.
- `Undo last step`, `Reset to the copied item`.

**The methods**, one of two views:

- **List**: a search field (`Search a method, an effect or a modifier…`), a chip `Only what works on this item` (on at first, since 2026-12-28: the owner wants to see what is available and switch to everything by hand; a line under the count says how many it hides and shows them on a click; on an Item nothing works on, the chip hides nothing), a count line explaining the four marks, then the Method Families as folding headings with `n usable` and the total. Inside, each Craft Method with its mark (✓ ? ✗ i) and name; a ✗ shows its reason underneath. Usable methods come first. With a search text every family is unfolded. At the end, the data note (`Names from the public economy lists of {date} and the game data {version}. …`).
- **One method**: `‹ All methods`, the name, the game's effect text and directions, the status in words (`Works on this item`, `May work: depends on something the copy doesn't say`, `Doesn't work on this item`, `Shown for information`) and its reason; what the method removes (in the warning colour); the engine's info, note, preview effect, limit and recipe (`Recipe: 4000 Verisium + …`); then, where they apply:
  - **Assumptions** (`Your assumptions: the copied item doesn't say this`): most sockets, empty sockets, replace an augment, restrictions checked, recipe unlocked at the Anvil: number fields and tick boxes.
  - **Omens that change it**: one chip per Omen with its effect text; a click switches it on or off (Omens that exclude each other switch each other off); an Omen that would do nothing on the Item is disabled with the reason.
  - For an Omen itself: **Use it with**, the Craft Methods it changes, each with its mark; a click opens that method with the Omen on.
  - **The stage** (see below), with `Start this step again` once something was answered.
  - **What it gives, by item type** (essences, alloys, emotions, augments; the lines for this Item first and highlighted) and **Verified recipes** (Runeforging, folded).

**Stages** (the engine's `CraftStage`; every type must be handled):

| Stage | What the window shows |
|---|---|
| `mods` | `Mark it on the item itself: the result comes next.`; the marking happens on the Item (above). |
| `family` | The question (`Which modifier was added?`), `Click the tier obtained. T1 is the best.`, then `Prefixes (n)` and `Suffixes (n)`: each possible Modifier with one button per Tier in reach (tool tip: the Tier's text and modifier level) and, if chances are on and the stage is weighted, its chance (`12%`, `≥ 3%`, `?`). Abyssal Modifiers carry `◆`. |
| `text` | The question and one button per option; a blocked option is disabled with its reason. |
| `instil` | A search field over the 960 passive skills (name or effect); each hit shows its three Liquid Emotions in order; a click picks it. |
| `number` | A number field with `from {min} to {max}`, the tick box `The item became Corrupted` where it can, `Add this step`. |
| `confirm` | The log lines the step will add, `Add this step`. |
| `blocked` | The reason, in the warning colour. |
| `done` | Not shown: the step is added to Steps, its Omens are switched off, and the method view starts again on the new Simulated Item. |

A mark that leaves nothing else to choose still waits for `Add this step`.

**Icons**: a Craft Method, Omen or Material that has a bundled icon (see "Data and vendored code") shows it left of its name, 20 logical pixels in lists, chips, Steps and Materials used, 32 in the head of the one-method view. One without an icon shows its name alone; no stand-in icon is used. Icons are decoration: every name stays written out.

### Window behaviour

- It opens where it was last placed; the first time, centred on the game's monitor. It is kept inside that monitor. Always on top, not in the taskbar or Alt+Tab. Dragging the header moves it; the position is remembered.
- Not click-through; shown without taking the focus from the game; buttons, chips and tick boxes work without activating it. A click into the search field or a number field gives it the keyboard (as the Price Check's number fields do); `Esc` then gives the focus back to the game without closing the window.
- **It stays open while the user plays**: a click in the game does not close it, so that steps can be followed while crafting. It is hidden once neither the game nor the window has been in front for 300 ms (the hand-over of the focus between them passes through such a moment, see "Spike findings") and comes back with the game. It closes with `×` only. `Esc` is **not** registered (the game needs it as long as this window is open).
- The move hotkey (`Ctrl+Shift`) does not apply to it.

### Sessions

- A **Craft Session** belongs to one Item Text. Copying the same Item again (same text) shows its steps and the step being prepared as they were left; the sessions of the last 20 Items are kept (LazyPoe2's `item-work.ts`).
- Sessions live in the window's memory only: closing the window keeps them, quitting the app drops them. Nothing is written to disk (saved crafts: backlog).
- After a real craft in the game the Item's text has changed, so the next copy starts a fresh session on the Item as it is now.

### Settings

A new section **Crafting** in the Settings window, after Price Check, in the Module section style:

- The Module switch. Switching it on shows a notice with `Turn on` and `Cancel`: `Crafting sends one key press to the game (its own item copy) when you press its hotkey and reads the copied item from the clipboard. It is a simulation: nothing is crafted in the game, and nothing is sent to the internet.`
- **Hotkey**: a field as for the Price Check hotkey.
- **Chances**: a tick box `Show chances (experimental, from poe2db's spawn weights)`, on by default.
- A line with the data in use: `Game data 1.0.0.5.3 (2026-12-23), from LazyPoe2.`
- With a malformed `config.json` the controls are disabled (spec 0002 rule).

### Tray

No new tray items.

## Rules

### What is sent to the game and read from it

- One press of the Crafting hotkey triggers **exactly one** copy in the game and **one** clipboard read, by the same code and with the same rules as the Price Check (spec 0004, "What is sent to the game and read from it"): no timer, no retry, no repeat while held, only while PoE2 is in front, text not starting with `Item Class: ` discarded, clipboard never written.
- The `Craft` button of the Price Check window sends nothing and reads nothing: it reuses the Item Text of that Price Check, which the Rust side still holds.
- Nothing else is ever sent to the game. In particular no Craft Method is ever applied in the game, and the window has no control that could do so.

### The hotkey

- Registered with Windows while PoE2 is in front and the Module is on, unregistered otherwise (as the Price Check hotkey). A refused combination shows `This hotkey is in use by another program.` in Settings.
- It must differ from the Price Check hotkey and the Act Timer hotkeys (same validation).

### Network

- None. The Crafting page and its Rust code make no request, to any host.
- Icons are files inside the app (see "Bundled icons"). The running app never loads an image from `web.poecdn.com` or any other host: the URLs the engine puts in its `icon` fields (`CDN + …`) are never given to an `<img>`.
- No prices and no price-based costs; `stepsCost` and `crafting-cost.ts` are not called.
- No mod data download: the data is the vendored copy (spec 0004).
- The built `crafting.html` carries a Content-Security-Policy that allows no remote host (scripts, styles and images from the app itself only), so that a mistake cannot load anything.

### The simulation

- Every rule, status, reason, question, option, log line and note comes from the vendored engine (`craftMethods`, `craftContext`, `methodStatus`, `startCraft` and the stage's `next`); the page writes none of its own and shows the engine's English texts as they are, filling the `{name}` placeholders from the `vars` given with them. This includes sentences that name LazyPoe2 (`LazyPoe2's data doesn't …`).
- The page never picks a random result and never pre-selects one. Chances are shown only where the engine gives them (`removeChance`, `fractureChance`, the stage's `chance`, and `familyChances` for a `weighted` stage).
- An Omen is active for one step: the Omens a step consumed (`activeOmens`) are switched off after it.
- `Undo last step` drops the last step; `Reset to the copied item` drops all. Assumptions belong to the session's current state, as upstream.
- Which Assumptions a method asks for follows LazyPoe2's view: Artificer's Orb: socket limit and empty sockets; Runeforging: bench unlocked; runes, soul cores, idols and other augments: empty sockets, replace an augment, restrictions checked.

### Language

The English game client only. LazyPoe2's French and Spanish paths stay unused.

### Edge cases

| Case | Resolution |
|---|---|
| Hotkey pressed, nothing copied within 1 s, or the clipboard holds no Item Text | Nothing happens; an open window keeps its Item. |
| Copy without prefix/suffix headers (Magic or Rare) | The engine's notice (`This copy doesn't say which modifiers are prefixes or suffixes, …`); methods that need them are blocked by the engine, the others work. |
| Unidentified Item | The engine's notice; quality and socket methods still work. |
| Normal Item | No Modifiers; Transmutation, Alchemy, essences etc. start from it as upstream. |
| Unique Item, gem, jewel, flask, Waystone, tablet | Shown; the engine decides per method (most affix methods ✗ with a reason). |
| Relic, or a currency / material instead of an Item | The engine's notice; the list can be browsed, nothing can be simulated. |
| Base type not in the mod data | The engine's `Unknown base type.` on affix methods; quality and socket methods still work. |
| The chain cannot continue (`stopped`) | The reason under the Item; every method is blocked with it; Undo and Reset work. |
| A result the engine does not know (Vaal Orb beyond its enchantments) | The engine's own options (`Entered by you: …`) and notes, unchanged. |
| Hotkey pressed while a step is being prepared | The new Item is shown; the prepared step is kept with the old Item's session. |
| Price Check window open when the Crafting hotkey is pressed | Both windows are open; the Price Check window closes by its own rules. |
| Module switched off while the window is open | The window closes; the hotkey is unregistered; the sessions are dropped. |
| Game on another monitor / other DPI scale | A remembered position outside every monitor falls back to the centre of the game's monitor. |
| Mod data older than the game | The engine works from what it has; unknown Modifiers keep their text and have no Tier. The Settings line says which game version the data is from. |

## Data and vendored code

Everything follows spec 0004's rules: files at their upstream paths under `vendor/lazypoe2/`, unchanged, listed in `manifest.json` and `SOURCE.md`, refreshed by `npm run sync:lazypoe2`.

- **Added from `src/item/`**: `currency.ts`, `craft-catalogue.ts`, `craft-simulation.ts`, `utility-crafting.ts`, `specialised-crafting.ts`, `quality.ts`, `chances.ts`, `item-work.ts`, `crafting-cost.ts`, and for the type import of `craft-simulation.ts`: `saved-work.ts` with `advanced-trade.ts` and `market.ts`. The last three are not called in this version; they are taken unchanged so that the type check passes without a changed file, and they are what saved crafts would use later.
- **Added from `src/data/`**: `crafting-catalogue.json` (806 entries), `utility-crafting.json` (26 catalysts, 318 augments), `runeforging.json` (760 recipes). Together about 465 KB.
- **Tests**: the upstream tests whose imports the vendored files satisfy, at least `currency`, `craft-catalogue`, `craft-simulation`, `crafting-errors`, `utility-crafting`, `specialised-crafting`, `runeforging-flux`, `gem-infuser`, `quality-and-flux`, `chances`, `item-work`, and if the shim below is enough for them `instilling` and `saved-work` (with `fixtures/saved-craft-0.3.33.json`). A test that needs more is left out and named in `SOURCE.md`.
- **Written here, at an upstream path** (as `src/settings.ts` already is; added to the sync script's `LOCAL` list): `vendor/lazypoe2/src/mod-data.ts`, exporting `modData` (the bundled `mod-data.json`, one object) and `readItem`. Upstream's file is the mod data store with Vue, Tauri events and the daily download. `src/item/item-data.ts` stays the seam for pages and re-exports this one object, so that `currency.ts` and the pages read the same data.
- **Not taken**: every Vue component, `crafting-text.ts`, `i18n*.ts`, `prices.ts`, `craft-method.ts` and `craft-method-goal.ts` (Method 1, see backlog), LazyPoe2's `saved.rs` and `prices.rs`.
- **Built new**: the page (`crafting.html`, `src/crafting/`), its model, the text filling, the Rust window and hotkey, the Settings section.
- **Bundled icons** (written here, not vendored): `scripts/fetch-crafting-icons.mjs`, run by a developer (`npm run icons:crafting`), never by the app and never by the build.
  - It collects name → image path from the vendored `mod-data.json` (`icons`, 193 names) and from the engine's fixed methods whose `icon` is a literal URL in `currency.ts` (read from the engine's exported method list, not parsed from source), downloads each image once from `https://web.poecdn.com/gen/image/` (no cookie, a generic User-Agent, one request at a time), and writes `src/crafting/icons/<file>.png` plus `src/crafting/icons/index.json` (name → file, the source path, and the SHA-256 of each file).
  - The images and `index.json` are committed. Vite bundles them with the page, so the executable carries them and works offline.
  - A second run downloads only what is missing or whose source path changed; it is run again after a `sync:lazypoe2` that changes `icons`. A failed download leaves that name without an icon and is reported; it does not fail the run.
  - The page looks icons up by name in `index.json` only. `iconByName`'s stand-in (an unrelated Omen's image for a name without one) is not used.
  - A vitest check: every file in `index.json` exists with its hash, and no file in the folder is unlisted.
- `NOTICE.md` gains the icons: artwork © Grinding Gear Games, fetched from the game's official image host, not covered by this project's GPL-3.0 and not LazyPoe2's; and the sources LazyPoe2 names for the new data: Runeforging recipes from poe2db, the method names from public economy lists (poe.ninja snapshot) and RePoE.

## Persistence

### `config.json`

```json
{
  "modules": {
    "crafting": {
      "enabled": false,
      "hotkey": "Alt+V",
      "showChances": true,
      "wide": false
    }
  }
}
```

| Key | Meaning | Default |
|---|---|---|
| `modules.crafting.enabled` | The Module switch | `false` |
| `modules.crafting.hotkey` | Crafting hotkey | `"Alt+V"` |
| `modules.crafting.showChances` | Show chances in `family` stages and on random marks | `true` |
| `modules.crafting.wide` | Two-column window | `false` |

Invalid values fall back to the default. `layout.order` ignores `crafting`.

### `state.json`

`craftingPosition` (`{ x, y }`, the window's top-left corner): written once a drag has settled, through the single state writer, like `overlayPositions`. No Craft Session is stored.

## Contracts

### Crafting window (`crafting`, page `crafting.html`)

- Event `crafting://item` → `{ itemText: string, showChances: boolean, wide: boolean }`: an Item to show; the page parses it (`readItem`), registers it (`rememberItem`) and shows its session.
- `get_crafting()` → the last payload, or `null`, for a page that loaded after the event.
- `report_crafting_size({ height })`: the height the content needs, in CSS pixels.
- `set_crafting_wide({ wide })`: stores `modules.crafting.wide` and resizes the window.
- `drag_crafting()`: the header was pressed; the Rust side moves the window with the cursor until the button is released.
- `focus_crafting()` (a text or number field was clicked), `release_crafting_focus()` (`Esc` in a field: focus back to the game), `close_crafting()`.
- `log_message({ message })`, as for the Price Check page.

### Price Check window (addition)

- The payload of `price-check://item` and `get_price_check()` gains `crafting: boolean` (the Crafting Module is on): the page shows the `Craft` button only then.
- `open_crafting_from_price_check()`: no arguments. The Rust side takes the Item Text of the current Price Check, opens the Crafting window with it and closes the Price Check window. Refused while Crafting is off or no Price Check is shown.

### Settings window

- `get_crafting_settings()` → `{ enabled, hotkey, hotkeyError?: string, showChances, wide, configError?: string }`.
- `set_crafting({ patch: { enabled?, hotkey?, showChances? } })` → the settings afterwards, or an error string; only the keys given are written.
- The mod data line is built by the page from `modDataVersion` of `item-data.ts`.

### Capabilities

A new capability `crafting` for the window `crafting` with exactly its commands above plus `core:event:allow-listen` / `allow-unlisten`. It has none of the trade commands. The `price-check` capability gains `open_crafting_from_price_check`.

### Browser mocks

The engine is pure, so a mock is an Item Text (a fixture) plus a list of scripted clicks; no engine output is faked. `crafting.html?mock=<name>` with: `rare` (list, families folded), `search`, `only-usable`, `method` (Chaos Orb, mark stage), `marked` (a Modifier marked, `family` stage with chances), `no-chances`, `omens` (a method with an Omen on), `omen` (an Omen and `Use it with`), `steps` (three steps, changed Modifiers, Materials used), `stopped`, `not-usable` (a ✗ method with its reason), `assumptions` (Artificer's Orb), `number` (quality), `text` (Vaal Orb), `instil` (amulet), `recipes` (Runeforging), `magic`, `normal`, `unique`, `gem`, `unidentified`, `simple-copy`, `material`, `unknown-base`, `wide`, `tall`; without a name, a gallery of all of them. `settings.html?mock=crafting-off`, `crafting-on`, `crafting-consent`, `crafting-hotkey-taken`. `price-check.html?mock=rare-craft` (the `Craft` button).

## Architecture

- **Page**: `crafting.html` as a fourth Vite entry, TypeScript without a UI framework. `src/crafting/model.ts` holds the window's state as a pure reducer over the vendored engine (item, session, chosen method, Omens, stage, marks, search, folded families, assumptions; actions: choose, toggle Omen, mark, answer, undo, reset, assume) and is tested with vitest against the upstream fixtures; `main.ts` renders it; `api.ts` and `mocks.ts` as for the Price Check; `text.ts` fills `{name}` placeholders. The method statuses (about 800 `methodStatus` calls) are computed once per Simulated Item and Omen set, not per render.
- **Rust**: the copy and clipboard read move from `price_check.rs` into a shared `item_copy.rs` used by both hotkeys (behaviour and tests unchanged). New `crafting.rs`: window, hotkey registration, placement, drag, focus. `core/config.rs` gains the keys; `settings.rs` the two commands. No new dependency.
- **Docs**: with the build, an ADR 0006 records that the item copy now has two triggers (amending ADR 0004, whose wording names the Price Check hotkey only), and the README gains the Module.

## Acceptance criteria

1. With the Module off, a key logger and a network capture show no sent key, no clipboard read and no request caused by it; the Price Check window has no `Craft` button.
2. With the Module on, a network capture over a whole crafting session shows **no request at all** from the Crafting window; the icons shown come from the app's own files, also with the network cable pulled.
3. Hovering a rare Item and pressing the hotkey opens the window within 1.5 s with its prefixes, suffixes and Tiers; the game keeps the focus and the Character does not move. Exactly one copy and one clipboard read happen per press.
4. `Craft` in the Price Check window opens the same Item in the Crafting window without a key being sent.
5. For the fixture `rare-gloves.txt`: the list marks the same methods ✓ / ? / ✗ / i with the same reasons as LazyPoe2 0.3.39; a Chaos Orb step (mark, pick a Modifier and Tier) leaves the same Simulated Item, log and materials as upstream's `startCraft` (the vendored tests pass, and the model test replays this chain).
6. Every stage type can be completed by mouse alone, except typing into the search and number fields, which works after a click into them; `Esc` there returns the focus to the game and the window stays.
7. An Omen switched on is consumed by the next step and off afterwards; Omens that exclude each other cannot both be on.
8. `Undo last step` and `Reset to the copied item` restore the earlier Simulated Item exactly; copying the same Item again shows its steps; after an app restart there are none.
9. The window stays open through clicks in the game, hides on Alt+Tab away, returns with the game, and closes with `×`; its position and the narrow/wide choice survive a restart.
10. Every text of a status, reason, stage, log or note is the vendored engine's; no placeholder (`{n}`) is ever visible.
11. All mocks render in a plain browser; the mocks of specs 0001–0004 are unchanged.
12. `cargo test` and `npm test` pass (including the vendored crafting tests); `npm run typecheck` passes with no vendored file changed; `npm run tauri build` produces the executable.

## Suggested order

1. **Spike** (done, see "Spike findings"; throw-away, in the game): a non-activating window that stays open through game clicks, hides and returns with the game, can be dragged by its header, and takes and gives back the keyboard for a text field. Also confirm on a Magic and a Rare Item that the copied text has the prefix/suffix headers. The window technique is spec 0004's; staying open, dragging and returning the focus without closing are new.
2. (Done: 204 icons, every listed upstream test passes with the shim.) Vendor the files and data, write the `mod-data.ts` shim, extend the sync script's lists, run the vendored tests and the type check. Then write and run the icon script once and commit its output.
3. (Done.) `src/crafting/model.ts` with its tests (no DOM).
4. (Done: every mock checked in the browser; the built page refuses a request to another host.) The page with all mocks, narrow and wide.
5. (Done: the window runs in the game.) Rust: shared `item_copy.rs`, config keys, `crafting.rs`, commands, capability; then live in the game.
6. (Done: the four mocks checked in the browser.) Settings section and consent notice.
7. (Done: mock `rare-craft` checked in the browser.) The `Craft` button in the Price Check window.
8. (Done.) README, GLOSSARY check, `NOTICE.md`, ADR 0006.

## Changes after the first version

- 2026-12-28, asked for by the owner after using it: **`Next step`**. When a Craft Step has just been added, the one-method view shows under the stage `Next step: what works on the item now`: the usable methods by Method Family (the family of the method just used unfolded), each one click away, so that the next step does not need the way back through the whole list. It goes as soon as the next step is begun (a Modifier marked, an answer given) or another method is opened, and is not shown after `Undo last step`. Model: `next`; mock `next`.
- 2026-12-28: `Only what works on this item` is on at first (see "The methods"); mock `all` shows the list with it off.

## Out of scope (backlog)

- Method 1, the guided craft (experimental upstream; needs `craft-method*.ts` and a goal editor).
- Saved crafts (named, on disk, reopened without the Item; `saved-work.ts` is already vendored for it).
- Prices and step costs (wanted later; the owner wants chances first. The Trade Site's currency exchange, fetched on a click, is the source that stays within the network rule; poe.ninja is not).
- Instilling by placing the three emotions (this version searches by name or effect only).
- The mod check as its own view (everything that can still roll, with the currency side bar); in this version the possible Modifiers are seen inside a method's `family` stage.
- Price-checking the Simulated Item; a `Price check` button in the Crafting window.
- Item rules, gear score, comparing with worn gear (other LazyPoe2 features).

## Decisions

Confirmed by the owner on 2026-12-27:

1. **No network for this Module at run time**, enforced by a Content-Security-Policy on the page. It keeps the promise "network only to the official trade site" without an exception. The one download belonging to it is the developer's icon script (decision 11), outside the app.
2. **The engine's texts are shown unchanged**, in English, and the page adds no rules of its own. The value of the vendored logic is that it states its limits; rewording them here would drift from upstream with every sync.
3. **`saved-work.ts`, `advanced-trade.ts` and `market.ts` are vendored although unused**, rather than writing a second shim: unchanged files stay replaceable by a sync, and a shim for a file under `src/item/` would shadow real upstream logic.
4. **The mod data shim replaces `item-data.ts`'s own import of the JSON**, so there is exactly one mod data object.
5. **Chances are shown by default**, with a switch: they are bundled data (no request), and upstream marks them experimental, which the Settings label repeats.
6. **Sessions are kept in memory only.**

7. **Scope of the first version: the full Advanced Crafting simulation** (all families, statuses, every stage type, Omens, Assumptions, undo/reset, chances), without Method 1, saved crafts and prices. The engine handles all methods through the same few stage types, so cutting families would save little, while Method 1 and saved crafts each bring a second UI.
8. **It opens by its own hotkey and by the `Craft` button in the Price Check window.** The hotkey makes the single item copy available from a second key: same code, same once-per-press rule, behind the Module's own switch and consent notice. ADR 0006 records this change to the standing rule that the Price Check's copy is the only input sent.
9. **Default hotkey `Alt+V`**, LazyPoe2's item key, by the reasoning of spec 0004's decision 2; changeable in Settings.
10. **No prices in this version**: the owner wants to see chances first. Steps list their Materials by count. Prices are backlog.
11. **Icons are downloaded once by a developer script and shipped inside the app** (the owner's choice, instead of none). The app itself still contacts no image host, so no user's IP address reaches `web.poecdn.com`.
12. **The window stays open while the user plays** and closes only with `×`; `Esc` is not taken from the game.
13. **Texts that name LazyPoe2 are shown as they are**; they are accurate, since the data and rules are LazyPoe2's.

## Spike findings (2026-12-27)

Step 1 of "Suggested order", run by the owner in the game with a throw-away build (`spike_crafting.rs`, `spike-crafting.html`); everything worked:

- A window with `WS_EX_NOACTIVATE`, shown with `SW_SHOWNOACTIVATE`, stays open and usable through clicks in the game; its buttons work while the game keeps the keyboard.
- Dragging works without activation when the Rust side moves the window: the page reports the press on the header, the thread follows the cursor (`SetWindowPos`, every 5 ms) while the left button is down, and puts the window back inside the monitor at the release.
- Hidden while another program is in front and shown again with the game, at the same place; `×` closes it and the next copy opens it where it was.
- A click into a text field takes the keyboard as in spec 0004; `Esc` in the page gives it back to the game (`SetForegroundWindow`) and the window stays.
- **While the focus goes from the window back to the game, the foreground is for 30 to 140 ms neither of them** (the log shows `hidden (foreground Other)` then `shown (foreground Game)`): the window flickered. The Crafting window must hide only after another program has been in front for 300 ms without a break.
- When the game gets the focus back it shows the tool tip of the Item under the cursor, also under the window, and keeps it until the cursor moves. Harmless; nothing is done about it.
- The single `Ctrl+C` copy carries the headers: a Magic amulet gave `1 prefix, 1 suffix`; Normal and Unique Items have none, as expected. (The Price Check already reads prefixes and tiers from the same copy.)
