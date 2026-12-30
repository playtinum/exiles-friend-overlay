# Spec 0004: Price Check Module

Status: draft, decisions taken (see "Decisions" at the end); nothing is implemented
Context: read [GLOSSARY.md](../../GLOSSARY.md), [ADR 0004](../adr/0004-item-text-and-trade-site-for-the-price-check.md), [ADR 0005](../adr/0005-vendored-lazypoe2-code-and-a-vite-build.md) and [spec 0002](0002-modules-settings-act-timer.md) first ("Modules", "Settings window", "Hotkeys"). This spec adds a Module of a new kind. The XP Penalty and Act Timer Modules, the Group and the Layout stay exactly as in specs 0002 and 0003.

## Goal

The owner wants to price an item without leaving the game and without a second tool: hover an Item, press a key, and see what similar Items are listed for on the Trade Site. The logic (reading the Item Text, building the search) is taken from [LazyPoe2](https://github.com/andyanthoine/LazyPoe2) (GPL-3.0), which already does this well; the window is built new, in the Overlay's own look. A Crafting Module will follow in a later spec and reuse the same Item parser and mod data, so both are set up here so that they can be shared.

## User-visible behaviour

### The Module

- A third Module, **Price Check** (id `priceCheck`), **off by default**. It has no badge: it is not part of the Group, does not appear in the Layout preview or in `layout.order`, and has no window while idle.
- While it is off, the app behaves exactly as before: no hotkey is registered, nothing is sent to the game, the clipboard is not read and no network request is made.

### Running a Price Check

1. In the game, the user hovers an Item and presses the **Price Check hotkey** (default `Alt+F`).
2. The app asks the game to copy the hovered Item (the game's own copy key) and reads the Item Text from the clipboard once.
3. The **Price Check window** opens next to the cursor and shows the Item with its Search Rows, the best ones ticked.
4. One search is sent to the Trade Site right away, and the cheapest Listings appear under the rows.

Pressing the hotkey over another Item replaces the window's content. Pressing it with no Item under the cursor does nothing visible: no window opens, and a window that is already open keeps its Item.

### The Price Check window

A panel in the Overlay's badge style (dark, rounded, accent edge), 420 logical pixels wide, as tall as its content up to 80 % of the height of the monitor the cursor is on, then scrolling.

- **Header**: the Item's name and base type in its rarity colour, item level, and a close button (`×`).
- **Search Rows**, grouped under small headings in this order: Weapon, Defences, Totals, Sockets, Implicit, Prefixes, Suffixes, Modifiers (uniques), Enchantments, Granted skills, Runes. Each row has:
  - a tick box (ticked rows are part of the search),
  - the label (the modifier line, or e.g. `Total Life`, `Physical DPS`, `Evasion Rating`),
  - the tier as a small chip (`T1`, `T2`…) where known,
  - `min` and `max` number fields, and for a ticked row a slider for `min` between the tier's lowest roll (or half the value) and the Item's value.
- **Buttons** above the rows: `Similar` (default), `Exact`, `Base only`, `Tick all`, `Untick all`.
- **Filters** under the rows: `Same base type` (tick box), rarity (`Any rarity`, `Normal only`, `Magic only`, `Rare only`), and Corrupted, Mirrored, Sanctified, Fractured, each `any` (default), `yes` or `no`. They are chips that step to the next choice on a click, not drop-downs: the window does not take the focus, and a drop-down would need it.
- **Actions**: `Search` (sends the search as ticked now) and `Trade site ↗` (opens the search on pathofexile.com in the default browser; sends nothing from the app. The page gets every modifier row with its bounds, the ticked ones switched on and the others switched off, so that they can be ticked there; unticked Weapon and Defences rows are left out, because the site has them as number fields that cannot be switched off).
- **Listings**: up to 10 (setting: 10 or 20), cheapest first: price with currency, item level, seller's account name, age (`3 h`). A click on a Listing unfolds its name, properties and modifiers with their tiers. Listings without a price are left out. Under them `Showing 10 of 143` and, if more were found, `Load 10 more`.
- **Notices** in place of the Listings: `Searching…`, `No listings found.`, `The ticks changed: press Search.` (shown above the old Listings, which are dimmed), `Trade site limit reached: wait 42 s.` (counts down, Search disabled meanwhile), `No league chosen: pick one in Settings.`, `This item's base type is unknown, so no search was sent.`, `Trade site requests are not set up in this build.` (a build without the contact, see "Network"), and the Trade Site's own error text.

### Window behaviour

- The window appears on the side of the cursor where there is more room, vertically centred on the cursor and kept inside the game window's monitor. It is always on top and not in the taskbar or Alt+Tab.
- It is **not** click-through. It is shown without taking focus from the game; clicks on boxes, buttons and sliders work without activating it. Clicking into a number field gives the window keyboard focus so that the user can type; closing it gives the focus back to the game.
- It closes with its `×`, with `Esc`, with a click in the game outside the window, and when neither the game nor the window is in front. `Esc` closes only the window: while the window is open and the game has the keyboard, `Esc` is registered like the hotkey, so the game does not see it (the inventory stays open); it is unregistered as soon as the window closes.
- Closing the window drops its Listings; no request is repeated or kept running for a closed window.
- The move hotkey (`Ctrl+Shift`) does not apply to it.

### Settings

A new section **Price Check** in the Settings window, between XP Penalty and Act Timer (whose History stays at the bottom), in the Module section style:

- The Module switch. Switching it on shows a notice inside the section, with `Turn on` and `Cancel`: `Price Check sends one key press to the game (its own item copy), reads the copied item from the clipboard, and sends your search to pathofexile.com, which sees your IP address. No login and no other data are sent.`
- **League**: a text field, empty until chosen. `Refresh` loads the Trade Site's league list as the field's suggestions; the name can also be typed as the Trade Site writes it (needed in a build that sends no requests, for `Trade site ↗`).
- **Hotkey**: a field as for the Act Timer hotkeys (default `Alt+F`).
- **Listings**: `10` or `20`.
- With a malformed `config.json` the controls are disabled (spec 0002 rule).

### Tray

No new tray items.

## Rules

### What is sent to the game and read from it

- One press of the Price Check hotkey triggers **exactly one** copy in the game and **one** clipboard read (GGG: "Reading from the screen or clipboard may only be performed once per manual key press"). No timer, no retry, no repeat while the key is held.
- The copy is the key sequence the game itself uses for copying an Item, sent with `SendInput`; modifier keys of the hotkey that would change it are released first. Nothing else is ever sent to the game: no clicks, no chat, no other keys.
- The clipboard's sequence number is watched for up to 1 second; once it changed and held still for 60 ms, the text is read. If it does not start with `Item Class: `, it is discarded and nothing opens. The Item Text stays on the clipboard, as after the game's own copy; the app never writes to the clipboard.
- The hotkey works only while PoE2 is the foreground window.

### The hotkey

- Unlike the other hotkeys (observed by polling), the Price Check hotkey is **registered** with Windows while PoE2 is in front and the Module is on, and unregistered otherwise. A registered combination does not reach the game, so the hotkey's letter does not also trigger its key binding there.
- Format: modifiers plus one key, as in spec 0002. A combination that Windows refuses (already taken) is shown in Settings as `This hotkey is in use by another program.`; the Module then has no hotkey until it is changed.
- It must differ from the Act Timer hotkeys (same validation as between those).

### The search

- The Search Rows, the first ticks (`Similar`), `Exact`, `Base only` and the query sent are those of LazyPoe2's price check (`tradeRows`, `presetPicks`, `tradeQuery`), with its default options. Sale type is "Instant buyout and in person".
- Each Price Check sends **one search** and **one fetch** (10 Listings) by itself. Anything more (`Search`, `Load 10 more`, a second fetch for 20 Listings) happens only on a click or by the Listings setting.
- A Listing without a price is left out and not counted as shown.
- The rate limits the Trade Site sends in its `X-Rate-Limit-*` headers are followed, per kind of request (search, fetch). Before the first answer, conservative limits apply (search: 5 in 10 s, 15 in 60 s, 30 in 300 s; fetch: 12 in 4 s, 16 in 12 s). One request of every limit is kept as a margin, because the user's browser and other tools count against the same limits. A request that would reach a limit is not sent; the window says how long to wait. A `429` blocks that kind of request for its `Retry-After` (60 s if absent). Requests are never queued or retried by the app.
- A reply that belongs to an older Item (the hotkey was pressed again meanwhile) is dropped.

### Network

- The only hosts contacted are `www.pathofexile.com` (HTTPS), under `/api/trade2/`: `search/poe2/{league}`, `fetch/{ids}?query={id}` and `data/leagues`. The browser is opened only at `https://www.pathofexile.com/trade2/search/poe2/…` and, since spec 0007, `…/trade2/exchange/poe2/…`. Since spec 0007 (part 3, ADR 0008) a second host is contacted, only while `Currency prices from poe.ninja` is switched on and only by a Price Check on a Currency-like Item: `poe.ninja` (HTTPS), at `/poe2/api/economy/exchange/current/overview`.
- Requests are made by the Rust side (the Trade Site allows no cross-origin calls from a page), with a 15 s timeout and the User-Agent `ExilesFriend/<version> (contact: <public repository URL>)`. The contact is one constant in `trade.rs`; a build in which it is empty refuses every Trade Site request and the window says `Trade site requests are not set up in this build.` (see "Decisions").
- **No login, ever**: no `POESESSID`, no account name, no cookies kept between requests. Features that need a login (travel to hideout, live search, weighted sums) are not part of Exiles Friend.
- The league list is fetched when Settings opens with the Module on, and on `Refresh`; never by a timer.

### Language

The English game client only, as for the rest of the Overlay. LazyPoe2's French and Spanish code is vendored but not used: Item Text in another language is treated as not being an Item.

### Edge cases

| Case | Resolution |
|---|---|
| Hotkey pressed, nothing copied within 1 s | Nothing happens: no window, no request. |
| Clipboard holds something that is not Item Text | Nothing happens; the text is discarded. |
| Currency, other stackable Items, gems | Shown with their header and `Price Check does not support this kind of item yet.`; no request (see backlog). |
| Unidentified Item | Rows that exist (base, defences) are shown; search allowed. |
| Item whose base type is not in the mod data | Notice, no search (see "Notices"). |
| No league chosen | Rows shown, notice, no search; `Trade site ↗` disabled. |
| League no longer exists (league ended) | The Trade Site's error is shown in the window. |
| No network / timeout | `The trade site did not answer.`; `Search` tries again on click. |
| Hotkey pressed while a search is running | The new Item wins; the old replies are dropped (their requests still count for the limits). |
| Module switched off while the window is open | The window closes; the hotkey is unregistered. |
| Game on another monitor / other DPI scale | The window is placed and sized for the monitor the cursor is on. |
| Mod data older than the game (new league) | Unknown modifiers still get a row by their text where the Trade Site knows the stat; otherwise the row is shown unticked and disabled with `Unknown modifier`. |

## Data and vendored code

- Code and data from LazyPoe2 live under `vendor/lazypoe2/`, at their upstream paths, pinned to one upstream commit. `vendor/lazypoe2/manifest.json` records the commit and each file's hash; `SOURCE.md` beside it is generated from that and lists the files and which ones were changed here.
- Taken over from `src/item/`: `parser.ts`, `weapon.ts`, `possible-mods.ts`, `french.ts`, `instilling.ts`, `gem-trade.ts`, `trade.ts`, `trade-listing.ts`, `listing-item.ts`, `listing-currency-filter.ts`, `listing-sale-type.ts`, `latest-search.ts`, the tests that need nothing else, and the `.txt` fixtures. From `src/data/`: `mod-data.json`, `trade-data.json`, `instilling.json`, `kalguuran-skills.json`, `granted-skills-fr.json`.
- *Decided:* the files are copied **unchanged**, including the French and Spanish code paths, which simply stay unused with the English client. Cutting them out would make every file a changed one that a sync can no longer replace. None of the files above imports Vue, Tauri or UI text; the one import that would (`../settings`, for a type) is satisfied by a small file written here. Files changed here later keep a header line saying so (GPL-3.0 §5a).
- Not taken over: `listing.ts` and `tiers-tooltip.ts` (they pull in LazyPoe2's UI text and its crafting currency table); the Price Check window formats currencies and tier hints itself.
- `src/item/item-data.ts` is the seam: it exports the bundled mod data and `readItem(text)`. Pages import from there. It has no DOM and no Tauri calls, so the Crafting Module can use it too.
- `npm run sync:lazypoe2 -- <path to a LazyPoe2 checkout>` replaces the data files, replaces code files whose local copy is still the vendored one, reports (without overwriting) files changed here, and rewrites the manifest and `SOURCE.md`. There is no download of data at runtime.
- On the Rust side, LazyPoe2's `item_copy.rs` (copy and clipboard read) and the limiter and request code of `trade.rs` are ported without the login and travel parts, with their tests.

## Persistence

### `config.json`

```json
{
  "modules": {
    "priceCheck": {
      "enabled": false,
      "hotkey": "Alt+F",
      "league": "",
      "listings": 10
    }
  }
}
```

| Key | Meaning | Default |
|---|---|---|
| `modules.priceCheck.enabled` | The Module switch | `false` |
| `modules.priceCheck.hotkey` | Price Check hotkey | `"Alt+F"` |
| `modules.priceCheck.league` | League id as the Trade Site names it; empty: none chosen | `""` |
| `modules.priceCheck.listings` | `10` or `20`; anything else counts as `10` | `10` |

Invalid values fall back to the default, as for the other keys. `layout.order` ignores `priceCheck`.

### `exiles-friend.log`

The app's log file in the same folder (`log.rs`, `logln!`): each Price Check (the Item's first four lines and its line count, or that no Item was under the cursor), each Trade Site request (kind, status, milliseconds, the limit headers), each search's query and outcome, each fetch's counts, every error given to the page, and script errors of the page (command `log_message`). Past 1 MB it is renamed to `exiles-friend.old.log`.

### `state.json`

Nothing new. The Price Check keeps no history and no cache on disk.

## Contracts

### Price Check window (`price-check`, page `price-check.html`)

- Event `price-check://item` → `{ itemText: string, league: string, listings: 10 | 20 }`: a new Price Check; the page parses, shows the rows and starts the search.
- `get_price_check()` → the last payload while the window is shown, for a page that loaded after the event.
- Event `price-check://closed`: the window was hidden; the page drops its Listings.
- `trade_search({ league, query })` → `{ id, total, result: string[] }` or an error string; `wait:<seconds>` for a limit.
- `trade_fetch({ searchId, ids })` → the Trade Site's listing objects; at most 10 ids, ids restricted to `[A-Za-z0-9_-]`.
- `open_trade_site({ league, query })`: opens the browser; the URL is built on the Rust side and can only be the Trade Site's search address. A League id with a slash, a backslash, `..` or a control character is refused everywhere.
- `report_price_check_size({ height })` (the height the content needs, in CSS pixels), `focus_price_check()` (a number field was clicked: the window takes the keyboard), `close_price_check()`.

### Settings window

- `get_price_check_settings()` → `{ enabled, hotkey, hotkeyError?: string, league, listings, configError?: string }`. The section has its own model, apart from `get_settings`: Price Check has no badge and is not a Module of the Layout.
- `set_price_check({ patch: { enabled?, hotkey?, league?, listings? } })` → the settings afterwards, or an error string; only the keys given are written.
- `trade_leagues()` → `{ id, text }[]` (the Trade Site's PoE2 Leagues), only on `Refresh`.

### Capabilities

A new capability `price-check` for the window `price-check` with exactly the commands above plus `core:event:allow-listen` / `allow-unlisten`. The Overlay windows' capability is unchanged.

### Browser mocks

`price-check.html?mock=<name>` with: `rare` (rows and Listings), `unique`, `searching`, `no-listings`, `stale`, `rate-limited`, `no-league`, `unknown-base`, `unsupported`, `error`, `not-set-up`, `tall` (scrolling); without a name, a gallery of all of them. `settings.html?mock=price-check-off`, `price-check-on`, `price-check-consent`, `price-check-hotkey-taken`.

## Architecture

- **Build**: the web UI gets a Vite build with TypeScript (ADR 0005). `index.html`, `settings.html` and `price-check.html` are entry pages; `frontendDist` becomes `../dist`. The existing pages and their mocks keep working unchanged in behaviour (`npm run dev:web` serves them with the mock URLs of the README). The Price Check page is written in TypeScript without a UI framework, like the other pages.
- **Rust**: new modules `core/rate_limit.rs` (pure limiter, tested with given instants and headers), `trade.rs` (requests), `price_check.rs` (window, hotkey registration, the copy and the clipboard read, placement; its pure parts, is-item-text, key sequence, placement and height, are tested there). New dependencies: an HTTPS client (`reqwest` with rustls) and `ShellExecuteW` for the browser; the clipboard and `SendInput` use `windows-sys`.
- **Tests**: the vendored vitest tests run with `npm test`; Rust tests cover the limiter, the id validation, the URL builder (only the Trade Site's address can come out) and the config keys.
- **Licence**: the repository gets a `LICENSE` (GPL-3.0) and a notice naming LazyPoe2 and its sources (ADR 0005).

## Acceptance criteria

1. With the Module off, a network capture and a key logger show no request, no sent key and no clipboard read.
2. Hovering a rare Item and pressing `Alt+F` opens the window within 1.5 s with its rows; Listings follow; the game keeps the focus and the Character does not move.
3. Exactly one copy and one clipboard read happen per key press; holding the key does not repeat them.
4. `Similar`, `Exact`, `Base only`, ticking, sliders and typed bounds change the query as LazyPoe2 0.3.39 does for the same Item (the vendored tests pass).
5. `Trade site ↗` opens the same search in the browser.
6. Quick searches stop before the Trade Site's limit: with its usual 5 in 10 s, four go out and the next is not sent (one request of each limit is left for the user's own use of the site); the window counts down; a `429` is honoured.
7. The window closes by `×`, `Esc`, a click in the game, and Alt+Tab away; the game has the focus afterwards.
8. No request carries a cookie or a login; the User-Agent is as specified.
9. All mocks render in a plain browser; the existing mocks of specs 0001–0003 are unchanged.
10. `cargo test` and `npm test` pass; `npm run tauri build` produces the executable.

## Suggested order

1. **Spike** (throw-away; done, see "Spike findings"): registered hotkey while the game is in front, one copy, one clipboard read, and a non-activating but clickable window that can take focus for typing. Everything else depends on this working without stealing focus.
2. Vite build with the existing pages unchanged. (Done.)
3. Vendor the logic and data with their tests; sync script. (Done.)
4. Rust: limiter, requests, commands, capability. (Done, tested against a local stand-in server only: `core/rate_limit.rs`, `trade.rs`, `capabilities/price-check.json`.) The public repository exists and its URL is the `CONTACT` constant in `trade.rs`; the `data/leagues` address, the limit headers and the shape of the fetch answer were confirmed with the first live requests (2026-12-26).
5. The window with mocks (done), then live: `price_check.rs` replaced the spike; the hotkey, the copy and the window still need a run in the game, and the Listings a build with the contact.
6. Settings section, league list, consent notice. (Done.)
7. README, `LICENSE`, notices. (Done.)

## Out of scope (backlog)

- Currency and stackable Items through the bulk exchange: next after this spec (see "Decisions").
- Gems, waystones.
- Advanced Trading (the Trade Site's full filter form), saved searches.
- Gear score, tier colours, listing scores.
- Travel to hideout, whispers, live search: not planned (need a login).
- Pinned or several Price Check windows; a hotkey for `Trade site ↗`.
- The Crafting Module (next spec; reuses `vendor/lazypoe2`).
- Mod data updates at runtime.

## Decisions

Taken by the owner on 2026-12-24, following the recommendations made with the draft:

1. **Contact in the User-Agent**: the URL of a public repository of Exiles Friend Overlay. The project becomes GPL-3.0 anyway (ADR 0005), so publishing its source fits, and a repository URL is what other trade tools give GGG. The owner's e-mail address is never used. The repository does not exist yet: creating it is the owner's step and comes before the first live request (step 4 of "Suggested order"); until then the contact constant stays empty and the build sends nothing to the Trade Site. Mocks, the vendored logic and the Rust tests do not need it.
2. **Default hotkey**: `Alt+F`. First decided as `Ctrl+D`; changed by the owner after the spike, where Windows refused `Ctrl+D` because Exiled Exchange 2, which the owner runs, has it registered. `Alt+F` is LazyPoe2's price check key, so the two clash only while LazyPoe2 runs as well; the hotkey can be changed in Settings.
3. **Currency Items**: not in this version. They need the bulk exchange (another request, another kind of result list) and would double the window's work. They are the first item of the backlog and get their own small spec once this Module runs.

## Spike findings (2026-12-24)

Step 1 of "Suggested order", run by the owner in the game with a throw-away build:

- A hotkey registered with `RegisterHotKey` only while PoE2 is in front works, and Windows reports a taken combination (`Ctrl+D`, held by Exiled Exchange 2) at once.
- One synthetic copy plus one clipboard read returned the Item Text in about 190 ms.
- A window shown with `SW_SHOWNOACTIVATE` and `WS_EX_NOACTIVATE` leaves the game in front; tick boxes and sliders work by mouse without it taking the focus.
- `document.hasFocus()` is true in such a window although the game has the keyboard: the page cannot tell, the Rust side must (`GetForegroundWindow`).
- `Esc` never reaches the page while the game has the keyboard, so the Rust side must handle it. Only observing it also closed the game's own window, which the owner does not want: it is registered while the window is open.
- A window opened near a screen edge ran off the screen: placement must clamp to the cursor's monitor (already a rule under "Window behaviour").
- The owner does not want any window when no Item was copied.
- Typing works: on a click into a number field the Rust side clears `WS_EX_NOACTIVATE` and calls `SetForegroundWindow` (allowed, the click was the last input); keys then reach the page, `Esc` there closes the window, and `SetForegroundWindow` on the game window gives the focus back without a click.
- Result: all three spike questions are answered with yes; the owner confirmed the behaviour in the game. The spike code (`src-tauri/src/spike_price_check.rs`, `src/spike-price-check.html`, `capabilities/spike.json`, lines marked `SPIKE`) stays as the reference for steps 4 and 5 and is deleted when `price_check.rs` replaces it.
