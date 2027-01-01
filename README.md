# Exiles Friend

A small, unobtrusive overlay for Path of Exile 2 on Windows. It is a set of **Modules**, each a compact badge row you can switch on and off:

- **XP Penalty**: the current Area, its Area Level, your Character Level, the Safe Zone and your XP Multiplier, coloured green, yellow or red when an XP Penalty applies.
- **Act Timer**: how much Game Time the Current Run has spent in the current Act and in total (`Act 2 · 0:47:12 · Run 2:05:40`). Act Times are recorded per Character and listed in Settings, so you can compare campaign Runs.
- **Price Check** (off by default, no badge): press a hotkey (`Alt+F`) in the game with the cursor over an item, and a window beside the cursor shows the item's Search Rows and the cheapest Listings from the official trade site.
- **Crafting** (off by default, no badge): press a hotkey (`Alt+V`) over an item, and a window shows which Craft Methods work on it and simulates the Craft Steps you choose. Nothing is crafted in the game.
- **Siege Planner** (off by default, no badge): press a hotkey (`Alt+B`) in the game with a siege's enemy panel or your army screen open, and a window reads the armies from one picture of the game and recommends a line-up from your troops.

XP Penalty and Act Timer know everything from the game's Client Log. Price Check, once you switch it on, sends one key press to the game (its own item copy), reads the copied item from the clipboard, and sends your search to pathofexile.com; it never logs in. Its currency prices, a second switch that is also off at first, come from poe.ninja. Crafting, once you switch it on, makes the same single item copy on its own hotkey and sends nothing to the internet. Siege Planner, once you switch it on, takes one picture of the game window per press of its hotkey or click on its picture button; the picture stays on your computer and is not saved.

See [GLOSSARY.md](GLOSSARY.md) for the terms used here, [spec 0001](docs/spec/0001-xp-penalty-overlay.md), [spec 0002](docs/spec/0002-modules-settings-act-timer.md) [spec 0003](docs/spec/0003-module-grouping.md), [spec 0004](docs/spec/0004-price-check-module.md), [spec 0005](docs/spec/0005-crafting-module.md) and [spec 0006](docs/spec/0006-siege-planner-module.md) for the full behaviour.

## Prerequisites

- Path of Exile 2 installed through Steam (the Client Log is found automatically; other installs need `clientLogPath`, see below).
- The game running in **Windowed Fullscreen** (borderless). Exclusive fullscreen is not supported.
- The **English** game client (the overlay reads English log lines).
- To build: [Rust](https://rustup.rs/) (stable, MSVC toolchain), [Node.js](https://nodejs.org/) for the Tauri CLI, and the Microsoft Edge WebView2 runtime (preinstalled on Windows 10/11).

## Price Check

Switch it on in Settings (tray icon → Settings → Price Check), enter your League as the trade site names it (or load the list with `Refresh`), and press `Alt+F` over an item in the game. The window opens directly beside the game's side panel, as tall as the game: beside the inventory when the cursor is in the right half, beside the stash in the left half (`Window position` in Settings puts it next to the cursor instead, which also happens in a game window too narrow for it). The window closes with `×`, `Esc` or a click in the game. Four buttons set the ticks: `Key stats` (only what usually decides the price: totals of life and resistances, the defences, the DPS that matters; every modifier stays visible to tick), `Similar` (the modifiers of tier 1 and 2), `Exact`, and `Base item` (is the base worth something: the same base at its item level, untouched, with only its tier 1 and 2 modifiers and at least as many empty modifier slots). A Rare item starts with `Key stats`, a Magic one with `Base item`; Settings changes both. The hotkey and the number of Listings (10 or 20) can be changed in Settings; if another program holds the hotkey, Settings says so.

**Currency.** With `Currency prices from poe.ninja` switched on in Settings, `Alt+F` over an orb, a bone, an essence, a rune or the like shows what one piece is worth (and the stack), how the price moved in 7 days, and the prices of the other items of its group (all Abyssal Bones; for a large group such as essences, the ones of the same tier and the other tiers of the same one). A click on an item of the group shows that one. Each check asks poe.ninja for one category at most, and not again for 30 minutes; poe.ninja sees your IP address, the league and the category, not the item ([ADR 0008](docs/adr/0008-poe-ninja-for-currency-prices.md)). `Trade site ↗` opens the item's exchange page in your browser. With the switch off, the window says so and nothing is sent.

A build sends requests to the trade site only if `CONTACT` in `src-tauri/src/trade.rs` holds the URL of the project's public repository (the trade site asks every tool to name a contact in its User-Agent); it is `https://github.com/playtinum/exiles-friend-overlay`. In a build without it the window, the rows and `Trade site ↗` (your browser opens the same search) work, and the Listings show `Trade site requests are not set up in this build.`

## Siege Planner

Switch it on in Settings (tray icon → Settings → Siege Planner). In a siege of Conquerors of Wraeclast, open the enemy panel and press `Alt+B`: the window opens at the right edge of the screen and shows the stacks it read, to check and apply. Do the same on your army screen for your own troops. The window then shows the line-up for rows I and II, with a position for the siege weapon if the siege needs one, and stays open while you place your units. Close it with `✕`, or `Esc` while it has the keyboard; drag it by its title bar.

The game must run in **Windowed Fullscreen** or in a window: in exclusive fullscreen the picture is black, and the window says so. The hotkey can be changed in Settings. Units and counts can also be entered by hand, and a screenshot can be pasted with `Ctrl+V`.

The recommendation is an estimate: it knows the units' published numbers and counters, not how the game resolves a battle. See the Siege Planner repository for how it scores and how far to trust it.

The Module's recognition, scoring, unit data and portraits are copied from the Exiles Friend Siege Planner. To take over a newer version:

```powershell
npm run sync:siege-planner -- "..\Exiles Friend Siege Planner"
```

## Build and run

```powershell
npm install
npm run tauri dev     # run a development build (starts the Vite dev server for the web UI)
npm run tauri build   # build an optimised executable (src-tauri\target\release\exiles-friend.exe)
npm run dev:web       # only the web UI, in a browser with mocked data (http://localhost:5173)
```

The web UI in `src/` is built with [Vite](https://vite.dev/) into `dist/`, which the executable embeds; `tauri dev` and `tauri build` run Vite by themselves. A plain `cargo build` in `src-tauri` makes a development executable that expects the Vite dev server to be running. `npm run typecheck` checks the TypeScript files and `npm test` runs the TypeScript unit tests.

Run the Rust tests with `cargo test` in `src-tauri`. The web UI also runs standalone in a browser with mocked data (`npm run dev:web`, or `npm run build:web` and `npm run preview:web` for the built pages): `index.html` shows every Overlay state (each Module window as its own frame, the Group window as one frame), `index.html?mock=<name>` one state, `settings.html?mock=<name>` the Settings window (`default`, `no-active-character`, `config-error`, `timer-off`, `unbound-run`, `finished-run`, `long-history`, and the Layout section: `grouped`, `grouped-right`, `grouped-side-by-side`, `grouped-timer-off`, `grouped-none-on`, `grouped-config-error`, and the Price Check section: `price-check-off`, `price-check-on`, `price-check-consent`, `price-check-hotkey-taken`, and the Crafting section: `crafting-off`, `crafting-on`, `crafting-consent`, `crafting-hotkey-taken`). `price-check.html` shows every state of the Price Check window, `price-check (the currency view as `?mock=currency`, `currency-stack`, `currency-large`, `currency-loading`, `currency-off`, `currency-unlisted`, `currency-failed`).html?mock=<name>` one (`rare`, `similar`, `key-stats-boots`, `key-stats-weapon`, `magic-base`, `base-empty`, `magic-key-stats`, `rare-craft`, `docked`, `unique`, `searching`, `no-listings`, `stale`, `rate-limited`, `no-league`, `unknown-base`, `unsupported`, `error`, `too-complex`, `not-set-up`, `tall`). `crafting.html` shows every state of the Crafting window, `crafting.html?mock=<name>` one (`rare`, `search`, `only-usable`, `method`, `marked`, `no-chances`, `omens`, `omen`, `next`, `all`, `steps`, `stopped`, `not-usable`, `assumptions`, `number`, `text`, `instil`, `recipes`, `magic`, `normal`, `unique`, `gem`, `unidentified`, `simple-copy`, `material`, `unknown-base`, `wide`, `tall`).

## Using it

- The Overlay is visible only while the game is the foreground window, and mouse clicks pass through it to the game. Each enabled Module has its own small badge window; by default the Act Timer sits right below the XP Penalty badge. A Module you switch off has no window at all.
- Hold **Ctrl+Shift** (configurable) and drag each badge wherever you want it; every badge remembers its own position. (Updating from a build with one shared window keeps the XP Penalty badge where it was and puts the Act Timer right below it.)
- **Group Modules** (Settings, Layout section) puts all enabled badges together in one window instead: stacked or side by side, in the order you drag them into in the small preview, aligned left or right, always 6 px apart. The group appears where the first badge was and is dragged as a whole with Ctrl+Shift; switching a Module off closes the gap. Turning grouping off puts every badge back where you had placed it. The alignment edge stays in place when a badge gets wider (pick Right for a group at the right side of the screen).
- The tray icon menu has **Active Character**, **Settings…**, the Act Timer items (Pause/Resume timer, Reset Run ▸ Confirm reset or Start Run, Finish Run or Undo Finish), **Open config folder** and **Quit**.
- **Settings** has the Layout (Group Modules, direction, order, alignment), the Module switches, the Active Character and a manual Character Level (the old Set level), the Current Run with its Act Times, the Act Timer buttons and hotkeys, and the History of all Runs (finish, delete, or assign a Run to another Character with **Belongs to**).

### Act Timer

- A Run starts by itself when a new Character enters the first Area of Act 1 (on the opening line of the Wounded Man). It is bound to the Character named in the first level 2 line in Act 1, which then becomes the Active Character.
- Game Time counts while you are in game, including towns, hideouts, loading screens, alt-tab and AFK. It stops at character select, when the game is closed or crashes, and while you pause it.
- Entering a higher Act for the first time starts that Act's time (a Split); going back to a lower Act keeps counting on the highest Act reached.
- **Select your Character before playing.** The Client Log cannot tell which of your Characters you play: Game Time always goes to the Active Character's Run. Pick the Character in the tray or in Settings, best at character select, before you enter the game with another Character.
- Hotkeys work only while the Act Timer is on and the game is in front. They are only observed, never sent or blocked, so the game still sees the keys:

| Hotkey | Default | Action |
|---|---|---|
| Pause/Resume | `Ctrl+Shift+P` | on press |
| Reset Run (or Start Run) | `Ctrl+Shift+R` | hold 1 second; the row shows `Hold to reset` with a filling bar |
| Finish Run | `Ctrl+Shift+F` | hold 1 second; the row shows `Hold to finish` |

After Reset or Start Run the row shows `Starts in next Area`, and the new Run starts with the next Area you enter.

## Crafting

Switch it on in Settings (tray icon → Settings → Crafting) and press `Alt+V` over an item in the game, or press `Craft` in the head of a Price Check window to open that item without another copy. The window lists the Craft Methods that work on this item by family; switch `Only what works on this item` off to see every method, each marked as usable, uncertain or not usable with the reason. Pick a method, then the result you got or want: the window shows the Simulated Item, the Craft Steps so far and the Materials used. After a step, the methods that work on the item now are listed right under it, one click away. `Undo last step` and `Reset to the copied item` go back.

The window stays open while you play and closes with `×` only. Drag it by its head; it opens again where you left it. `⇔` switches between one and two columns. A click into the search field takes the keyboard, `Esc` gives it back to the game. Copying the same item again shows its steps as you left them (the last 20 items, until the app is quit).

It is a simulation from bundled game data: it never applies a Craft Method in the game, never picks a random result for you, and makes no network request. The rules and texts are LazyPoe2's, shown unchanged; chances (experimental, from poe2db's spawn weights) appear only where a step is a single weighted roll and can be switched off in Settings.

## Configuration

Settings live in `%APPDATA%\ExilesFriend\`. `config.json` is optional. The Settings window writes it (only the keys it changes; everything else in the file is kept), and you can edit it by hand: changes apply while running. If it is not valid JSON, the defaults are used and Settings shows an error instead of overwriting it. Example:

```json
{
  "clientLogPath": "E:\\Games\\Path of Exile 2\\logs\\Client.txt",
  "moveHotkey": "Ctrl+Shift",
  "modules": {
    "xpPenalty": { "enabled": true },
    "actTimer": {
      "enabled": true,
      "pauseHotkey": "Ctrl+Shift+P",
      "resetHotkey": "Ctrl+Shift+R",
      "finishHotkey": "Ctrl+Shift+F"
    }
  },
  "layout": {
    "grouped": false,
    "direction": "vertical",
    "align": "left",
    "order": ["xpPenalty", "actTimer"]
  }
}
```

| Key | Meaning | Default |
|---|---|---|
| `clientLogPath` | Full path to `Client.txt`, overriding Steam auto-detection. | auto-detect via Steam |
| `moveHotkey` | Modifiers to hold while dragging the Overlay badges: a `+`-joined list of `Ctrl`, `Shift`, `Alt` (case-insensitive). Invalid values mean the default. | `Ctrl+Shift` |
| `modules.xpPenalty.enabled` | Show the XP Penalty badge. | `true` |
| `modules.actTimer.enabled` | Show the Act Timer badge, its tray items and enable its hotkeys. | `true` |
| `modules.actTimer.pauseHotkey` | Pause/resume on press. | `"Ctrl+Shift+P"` |
| `modules.actTimer.resetHotkey` | Reset Run (or Start Run) when held 1 s. | `"Ctrl+Shift+R"` |
| `modules.actTimer.finishHotkey` | Finish Run when held 1 s. | `"Ctrl+Shift+F"` |
| `modules.priceCheck.enabled` | Switch the Price Check on. | `false` |
| `modules.priceCheck.hotkey` | Price Check hotkey. | `"Alt+F"` |
| `modules.priceCheck.league` | League id as the trade site names it. | `""` |
| `modules.priceCheck.listings` | Listings shown: `10` or `20`. | `10` |
| `modules.priceCheck.firstTicks` | The ticks a check on a Rare or Unique item starts with: `"keyStats"` or `"similar"`. | `"keyStats"` |
| `modules.priceCheck.firstTicksMagic` | The same for Magic items: `"base"`, `"keyStats"` or `"similar"`. | `"base"` |
| `modules.priceCheck.currencyPrices` | Price check currency-like items with prices from poe.ninja. | `false` |
| `modules.priceCheck.position` | Where the window opens: `"panel"` (beside the game's inventory or stash, as tall as the game) or `"cursor"`. | `"panel"` |
| `modules.crafting.enabled` | Switch Crafting on. | `false` |
| `modules.crafting.hotkey` | Crafting hotkey. | `"Alt+V"` |
| `modules.crafting.showChances` | Show chances where the engine gives them. | `true` |
| `modules.crafting.wide` | Two-column Crafting window. | `false` |
| `modules.siegePlanner.enabled` | Switch the Siege Planner on (its hotkey and window). | `false` |
| `modules.siegePlanner.hotkey` | Takes one picture of the game and opens the Siege Planner window. Must differ from the other Modules' hotkeys. | `"Alt+B"` |
| `layout.grouped` | Show all enabled Modules together in one window. | `false` |
| `layout.direction` | `"vertical"` (stacked) or `"horizontal"` (side by side). | `"vertical"` |
| `layout.align` | `"left"` or `"right"`: the edge the badges line up on, which also stays in place when the group gets wider. | `"left"` |
| `layout.order` | Module ids, first = top or left. Unknown ids are ignored, missing Modules go to the end. | `["xpPenalty", "actTimer"]` |

An action hotkey is modifiers (`Ctrl`, `Shift`, `Alt`, at least one) plus one key (`A`–`Z`, `0`–`9`, `F1`–`F24`), e.g. `Ctrl+Alt+F9`. An empty string disables it; an invalid value means the default. The Price Check and Crafting hotkeys must differ from each other and from the Act Timer hotkeys.

`state.json` in the same folder is written by the app (known Characters, Active Character, the position of each Overlay badge, of the group and of the Crafting window, read position in the Client Log, and the Act Timer's Runs and your timer actions). Deleting it resets that state; the Runs are then rebuilt from the Client Log on the next start.

`exiles-friend.log` in the same folder is the app's log: its start, problems with the config or a window, each Price Check and each Crafting copy (the Item's first lines), each trade site request (kind, status, time, limits) and every error it showed. Look there first when something does not work. Past 1 MB it becomes `exiles-friend.old.log` and a new one starts. It holds nothing of the Client Log's chat and is never uploaded.

## Privacy

Exiles Friend reads game data only from the Client Log ([ADR 0002](docs/adr/0002-client-log-is-the-only-game-data-source.md)). It never reads game memory or modifies game files. It sends input to the game only as the single item copy of the Price Check and Crafting Modules, each off by default, once per press of their hotkey ([ADR 0004](docs/adr/0004-item-text-and-trade-site-for-the-price-check.md), [ADR 0006](docs/adr/0006-the-item-copy-has-two-triggers.md)); Crafting makes no network request. The Price Check talks to pathofexile.com, and to poe.ninja only if you switch its currency prices on and only when you price check a currency ([ADR 0008](docs/adr/0008-poe-ninja-for-currency-prices.md)). The Siege Planner, only if you switch it on, takes one picture of the game window each time you press its hotkey or click its picture button ([ADR 0007](docs/adr/0007-one-picture-of-the-game-per-key-press-for-the-siege-planner.md)); the picture is read on your computer, not saved and not sent anywhere. To know whether the game is still running, it checks the names of running processes. The Client Log also contains private chat: it is processed locally only, never uploaded, and only derived state (Characters, levels, current Area, Runs and Act Times, read position) is stored in `state.json`.

## Licence and vendored code

Exiles Friend Overlay is licensed under [GPL-3.0](LICENSE). The Item logic and game data in `vendor/lazypoe2` come from [LazyPoe2](https://github.com/andyanthoine/LazyPoe2) (GPL-3.0); see [NOTICE.md](NOTICE.md) and [ADR 0005](docs/adr/0005-vendored-lazypoe2-code-and-a-vite-build.md).

To take over newer game data (after a game patch) and upstream fixes, update a LazyPoe2 checkout and run:

```powershell
npm run sync:lazypoe2 -- ..\LazyPoe2
npm test
```

The sync replaces the data files, replaces code files that were not changed here, reports the ones that were, and rewrites `vendor/lazypoe2/SOURCE.md`.
