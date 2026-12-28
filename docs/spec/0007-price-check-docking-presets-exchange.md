# Spec 0007: Price Check beside the game panel, a `Key stats` preset, and currency with its Exchange Group

Status: parts 1 and 2 implemented (the owner confirmed part 1 in the game on 2026-12-28); part 3 not started
Context: read [GLOSSARY.md](../../GLOSSARY.md), [spec 0004](0004-price-check-module.md) (the Price Check this spec changes) and [ADR 0004](../adr/0004-item-text-and-trade-site-for-the-price-check.md) first. Everything of spec 0004 that is not named here stays as it is: one item copy per key press, no login, the Trade Site as the only host, the window technique. The other Modules are untouched.

## Goal

The owner uses Exiled Exchange 2 (EE2) beside Exiles Friend and wants three things of its price check in the Overlay's own:

1. **The window always at the same place**: directly beside the game's own panel (inventory or stash) and as tall as the game, instead of somewhere next to the cursor.
2. **Better first ticks**: the few values that decide a price ticked, the single Modifiers visible but unticked.
3. **Currency**: price checking a currency-like Item (which spec 0004 left out), and with it the approximate prices of the other Items of the same league mechanic (an Abyss bone shows the other bones).

How EE2 does each was read from its source (MIT licence, commit `a025aeb`) on 2026-12-28; the findings are at the end. No EE2 code is taken: parts 1 and 2 are rules built here on the vendored LazyPoe2 logic, part 3 uses the Trade Site only.

## Part 1: the window beside the game panel

### Behaviour

- The game's side panels (inventory on the right, stash and vendors on the left) are as wide as a fixed share of the game's height. The Price Check window is placed in the **Panel Slot** next to one of them: its edge touches the panel's inner edge, its top is the top of the game's client area, and it is as tall as the client area.
- **Which side**: the cursor at the key press. In the right half of the game: the right slot (beside the inventory). In the left half: the left slot (beside the stash).
- The window is 420 logical pixels wide as before. With the full height, the Search Rows and the Listings scroll together inside it as today; the header and the action row stay in view.
- The slot is used whether or not a panel is open there (an Item on the ground, a vendor in the middle): the place is the same every time, which is the point. The panel itself is never detected (no screen reading).
- Everything else is unchanged: no focus taken, closes with `×`, `Esc`, a click in the game, or when neither the game nor the window is in front.

### Rules

- Panel width in physical pixels: `client height × 986 / 1600` (EE2's constant; step 1 checks it on the owner's screen and on an ultrawide one).
- Left slot: `x = client left + panel width`. Right slot: `x = client right − panel width − window width`. `y = client top`, `height = client height`.
- The game's client rectangle is read from its window at the key press (`GetClientRect` and `ClientToScreen`); nothing is read from the game itself.
- **Not enough room** (`client width < 2 × panel width + window width`, e.g. a 4:3 window): the window goes beside the cursor as in spec 0004.
- The game not found or minimised: beside the cursor as in spec 0004.

### Settings

`Window position` in the Price Check section: `Beside the game panel` (default) or `At the cursor` (spec 0004's placement and content height). Key `modules.priceCheck.position`: `"panel"` | `"cursor"`.

## Part 2: the `Key stats` and `Base item` presets

### Behaviour

- Four preset buttons: `Key stats`, `Similar`, `Exact`, `Base item`. `Key stats` is new; `Base item` replaces LazyPoe2's `Base only` (which only unticked everything). A Rare, Unique or Normal Item starts with `Key stats`, a Magic one with `Base item` (see "Settings" below).
- A preset sets its filters as well as its ticks; `Similar` and `Exact` put the filters back to where a check starts (any base, any state, any item level).
- For a Magic or Rare Item it ticks only what usually decides the price, and leaves every Modifier row visible and unticked for the user:
  - **Totals**: elemental resistance (the sum, or one element's where the Item has only one), chaos resistance, maximum life; and the movement speed Modifier, for which the rows have no total. A total that only a rune fills is not ticked.
  - **Defences**: armour, evasion, energy shield (at 20 % quality, as the rows already are).
  - **Weapons**: physical DPS when it is at least 67 % of the total DPS; elemental DPS when it is at least 15 %; total DPS when the weapon has elemental damage.
  - Mana, attributes, block, attack speed and critical rows: shown, unticked.
- Each ticked value is searched from **90 %** of the Item's value, maximum open.
- Filters set by the preset: any base of the kind (`Same base type` off), `Any rarity`, and for an Item that is not corrupted `Corrupted: no`, not mirrored `Mirrored: no`. A corrupted or mirrored Item leaves them at `any`.
- **Uniques**: the lines whose value was rolled are ticked, as `Similar` does; the minimum is the value less 10 % of the line's roll range where the range is known (a perfect roll is searched exactly).
- **Normal and unidentified Items, flasks, charms, tablets, relics, jewels, waystones**: `Key stats` gives the same ticks and filters as `Similar`.

### `Base item`

Is the base itself worth something? Built after Exiled Exchange 2's "base item" search:

- **Filters**: `Same base type` on; `Magic only` for a Magic Item, `Any rarity` otherwise; `Item level ≥ n`, where n is the Item's level up to the level that still matters (82; wands and staves 81; none for jewels, tablets, waystones); `Corrupted: no`, `Mirrored: no`, `Sanctified: no`, `Fractured: no`, each left at `any` when the Item is in that state.
- **Ticked**: the implicit, enchantments and granted skills, and only the Modifiers of **tier 1 and 2**, each from 98 % of its value. Totals, defences, DPS, sockets and runes are not ticked.
- A fractured Item: no Modifier and no implicit ticked (the rows do not say which Modifier is the fractured one).
- A unique has no base to price: the button gives LazyPoe2's `Base only` (nothing ticked).
- The item level filter is a chip like the others (`Item level: any` / `Item level ≥ 71`) and can be used with every preset.
- **Empty Modifier slots** (asked for by the owner after trying it): a Magic or Rare Item that has Modifiers and still room for more gets a row under Totals, `Empty Prefix Modifiers: 1`, `Empty Suffix Modifiers: 2` or `Empty Modifiers: 3` (prefixes when the suffixes are full, suffixes when the prefixes are, otherwise both together; a Magic Item has one slot of each, a Rare three, a Rare jewel, tablet or relic two). `Base item` ticks it with the count as the minimum; the other presets show it unticked. It is searched with the Trade Site's own count (`pseudo.pseudo_number_of_empty_…_mods`). No row for an Item that is full, corrupted, mirrored, sanctified or unidentified, or whose copy has no prefix and suffix headers. The row is added here (`emptySlotsRow`), not by the vendored logic.
- Not taken from EE2: its rule to offer the base search only for Items with crafting value (here the button is always there).
- With nothing ticked by these rules (a Rare with none of the key values), the search still runs on the kind and the filters; the window shows `Nothing ticked: tick what matters on this item.` above the Listings.

### Rules

- Both presets are computed here (`src/price-check/presets.ts`) from the vendored `TradeRows`; no vendored file changes. Rules of EE2 for which the vendored rows have no row are dropped: block, runic ward and weapon spirit.
- A Modifier that counts in a ticked total is not ticked itself.
- `Similar` and `Exact` stay exactly LazyPoe2's.

### Settings

- `First ticks` (Rare, Unique and Normal Items): `Key stats` (default) or `Similar`. Key `modules.priceCheck.firstTicks`: `"keyStats"` | `"similar"`.
- `First ticks, magic`: `Base item` (default), `Key stats` or `Similar`. Key `modules.priceCheck.firstTicksMagic`: `"base"` | `"keyStats"` | `"similar"`.

## Part 3: currency and its Exchange Group

### Behaviour

- A Price Check on an Item the Trade Site trades on its **Currency Exchange** (orbs, fragments, essences, runes, bones, omens, …) no longer answers `Price Check does not support this kind of item yet.` It shows:
  - **Header**: the Item's name and its Exchange Group (`Abyssal Bones`).
  - **This item**: its approximate price (`~ 12 ex`, above one divine `~ 1.4 div`), then the cheapest Exchange Offers, each with what is paid for what, the stock and the seller.
  - **Same group**: the other Items of the Exchange Group, each with its approximate price, the checked one marked. A click on one makes it the checked Item (no key is sent).
  - `Trade site ↗` opens the exchange for the Item in the browser.
- Prices in the group fill in as they arrive; one that is not loaded yet shows `…`, one without offers `no offers`.
- No Search Rows, presets or filters for these Items.

### Rules

- **Source**: the Trade Site's Currency Exchange only (`www.pathofexile.com`), with the User-Agent and the limits of spec 0004. No other price site is contacted.
- **Which Items**: those with an exchange id in the bundled trade data (`market.ts`, `advanced-trade.ts` of the vendored logic).
- **Exchange Group**: the Trade Site's own category of the Item, from the bundled trade data (14 categories: Currency, Fragments, Runes, Expedition, Delirium, Breach, Ritual, Abyssal Bones, Essences, …). A category with more than 35 Items is too large for one view; how it is cut is decision 4.
- **Approximate price**: from the cheapest offers that have the stock for one piece, leaving out the two cheapest (price fixing), in exalted orbs. The exact rule is fixed after the spike in step 4, with real answers.
- **Requests**: a Price Check on such an Item sends by itself the request for the Item, and then the requests for its group as far as the limits allow. Prices are kept in memory per League for 30 minutes, so a second check in the same group sends nothing. How many requests a group costs is not known yet (step 4); if it is one per Item, decision 5 applies.
- Nothing is queued past a limit: the remaining group prices show `Trade site limit reached` and a `Load prices` button.
- The network list of spec 0004 gains one path: `/api/trade2/exchange/…`. The browser is opened only at `https://www.pathofexile.com/trade2/exchange/poe2/…`.

### Out of this part

Gems, waystones as Items with Modifiers, price history and charts, what a boss invitation drops (EE2's `items` column), buying through the window.

## Glossary (to add with the build)

- **Panel Slot**: the place directly beside one of the game's side panels where the Price Check window goes.
- **Currency Exchange**: the part of the Trade Site where stackable Items are traded against each other in bulk. _Avoid_: bulk exchange, market.
- **Exchange Offer**: one seller's offer on the Currency Exchange: what they give, what they take, and their stock. _Avoid_: Listing (that is one Item with a price).
- **Exchange Group**: the Items the Trade Site puts in one category of its Currency Exchange, e.g. Abyssal Bones.
- **Approximate Price**: what one piece costs on the Currency Exchange right now, worked out from the cheapest Exchange Offers. _Avoid_: market price, value.

## Contracts (changes)

- Payload of `price-check://item` and `get_price_check()` gains `position: "panel" | "cursor"` (how the window was placed: the page fills the height or fits its content), `firstTicks` and `firstTicksMagic`.
- `report_price_check_size` is ignored while the window is in a Panel Slot.
- New commands for the page: `trade_exchange({ league, query })` → the Trade Site's answer; same error and `wait:<s>` contract as `trade_search`. Added to the `price-check` capability.
- `set_price_check` accepts `position`, `firstTicks` and `firstTicksMagic`.
- Browser mocks: `price-check.html?mock=docked` (full height), `rare` (now `Key stats`), `similar`, `key-stats-boots`, `key-stats-weapon`, `magic-base`, `magic-key-stats`, `currency`, `currency-loading`, `currency-limited`; `settings.html?mock=price-check-on` shows the two new settings.

## Acceptance criteria

1. At 2560×1440 and 1920×1080 the window's edge is within 2 pixels of the inventory's and of the stash's inner edge, top to bottom of the game.
2. A check from the inventory opens right of centre, from the stash left of centre, at the same place every time.
3. In a 4:3 game window the window opens beside the cursor.
4. For the fixture `rare-gloves.txt`, `Key stats` ticks the totals and defences named above and no Modifier row; `Similar` gives the same ticks as before this spec.
5. A check on an Abyss bone shows its Approximate Price and the other bones; a second check on another bone within 30 minutes sends no request (log).
6. A network capture shows `www.pathofexile.com` only.

## Suggested order

1. (Built together with step 2; to be confirmed by the owner in the game.) **Spike, placement** (in the game, throw-away): the window in both slots; measure the panel's edge at the owner's resolution and one other; confirm the constant and the DPI handling.
2. (Done.) Placement in `price_check.rs` (pure function with tests, as `placement` today), the setting, the page's full-height layout, mock `docked`.
3. (Done: `presets.ts` with tests on the fixtures, mocks checked in the browser; `Base item` added on the owner's request.) `Key stats`: first a table of every rule against the rows the vendored logic gives for the fixtures (which rules have a row, which are dropped), then `key-stats.ts` with tests, the button, the setting, mocks.
4. **Spike, Currency Exchange** (a few requests, sent by the owner's key press in a throw-away build, logged in full): the exact address and body, whether one request can ask for several Items and what comes back, the limits the site names, and which offers a sensible Approximate Price ignores.
5. Currency check for one Item: Rust command, page, mocks.
6. The Exchange Group with its cache and the limit handling.
7. README, GLOSSARY, `NOTICE.md` (EE2 named as the origin of the placement constant and the `Key stats` rules), spec 0004's network list.

Parts 1 and 2 do not depend on part 3 and can be released first.

## Decisions

Taken by the owner on 2026-12-28, each as recommended with the draft:

1. **Default position**: `Beside the game panel`. Recommended, it is what the owner asked for; `At the cursor` stays as a setting.
2. **`Key stats` as the default preset**, `Similar` kept as the second button. Recommended over replacing `Similar`: LazyPoe2's preset stays untouched and one click away.
3. **`Key stats` ticks no single Modifier**, also not a tier 1 one. Recommended to start as EE2 does and judge it in play; the alternative is to tick tier 1 Modifiers that count in no total, which narrows the search on Items whose price is one rare Modifier.
4. **Large Exchange Groups** (Runes 146, Essences 82, Ritual 73, Vaal 66 Items): recommended to show only the Items that share the checked Item's tier word or family (`Greater Essence of …`, `Lesser … Rune`), worked out from the names, and the whole group for the small categories. Alternative: take EE2's hand-kept group list (MIT, 115 groups, no essences or runes) with attribution.
5. **If a group costs one request per Item** and the limits make that slow: recommended to load the checked Item first, then the group in the order shown until the limit, and the rest on `Load prices`. Asking another price site (poe.ninja) instead would break the rule "network only to the official Trade Site" and needs its own ADR and a second line in the notice; not recommended unless the exchange proves unusable.
6. **Corrupted and mirrored filters set by `Key stats`** (`no` for an Item that is neither): recommended, an uncorrupted Item should not be priced against corrupted ones; the chips show it and one click changes it.
7. **Magic Items start with `Base item`, built after EE2's base search, with its own setting** (asked for by the owner on 2026-12-28 after trying part 1): a Magic Item is usually worth its base, not its two Modifiers.

## Findings from Exiled Exchange 2 (2026-12-28)

Read only, nothing built or run; paths are in its repository.

- **Placement** (`renderer/src/web/price-check/PriceCheckWindow.vue`, `overlay/OverlayWindow.vue`): one transparent window over the game; the price check is a column in it. Side: cursor x against the middle of the window. The game panel is taken as `height × 986 / 1600` wide ("sidebar is 986px at Wx1600H"); the column is 28.75 rem (460 px) wide and full height. The panel is not detected; without a side panel the slot is used all the same.
- **First ticks** (`price-check/filters/`): for Magic and Rare Items a "pseudo" preset: search by category, not unique, not corrupted; ticked are total elemental resistance, chaos resistance, total life, movement speed, the defences (at 20 % quality) and the DPS rows (physical from 67 % of the total, elemental from 15 %); every single Modifier is shown unticked. Minimum 10 % under the value (uniques: 10 % of the roll range), maximum open. Uniques: lines with a fixed value hidden, and all ticked when three or fewer remain. A second tab searches the base (item level, tier 1 and 2 Modifiers only).
- **Related prices** (`price-check/related-items/`, `background/Prices.ts`): groups from a hand-kept list (`item-drop.json`, 115 groups; no essences, runes or soul cores). Prices are not from the Trade Site: one overview file per League from the author's own server (`api.exiledexchange2.dev`, apparently a mirror of poe.ninja), reloaded at most every 31 minutes while price checks happen. The Trade Site's Currency Exchange is used only for the checked Item's own offers (`price-check/trade/pathofexile-bulk.ts`: `POST /api/trade2/exchange/{league}`, body `{ engine: "new", query: { have, want, status, minimum }, sort: { have: "asc" } }`).
