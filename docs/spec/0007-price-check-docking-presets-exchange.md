# Spec 0007: Price Check beside the game panel, a `Key stats` preset, and currency with its Price Group

Status: parts 1 and 2 implemented (the owner confirmed part 1 in the game on 2026-12-28); part 3 built on 2026-12-30 with poe.ninja as the Price Source ([ADR 0008](../adr/0008-poe-ninja-for-currency-prices.md)) after the Currency Exchange spike; to be checked by the owner in the game
Context: read [GLOSSARY.md](../../GLOSSARY.md), [spec 0004](0004-price-check-module.md) (the Price Check this spec changes) and [ADR 0004](../adr/0004-item-text-and-trade-site-for-the-price-check.md) first. Everything of spec 0004 that is not named here stays as it is: one item copy per key press, no login, the Trade Site as the only host, the window technique. The other Modules are untouched.

## Goal

The owner uses Exiled Exchange 2 (EE2) beside Exiles Friend and wants three things of its price check in the Overlay's own:

1. **The window always at the same place**: directly beside the game's own panel (inventory or stash) and as tall as the game, instead of somewhere next to the cursor.
2. **Better first ticks**: the few values that decide a price ticked, the single Modifiers visible but unticked.
3. **Currency**: price checking a currency-like Item (which spec 0004 left out), and with it the approximate prices of the other Items of the same league mechanic (an Abyss bone shows the other bones).

How EE2 does each was read from its source (MIT licence, commit `a025aeb`) on 2026-12-28; the findings are at the end. No EE2 code is taken: parts 1 and 2 are rules built here on the vendored LazyPoe2 logic, part 3 was planned on the Trade Site only and, after the spike, reads poe.ninja (ADR 0008).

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
- **Searches the Trade Site finds too complex** (seen in the game on 2026-12-30): without a login it refuses a search with too many filters (`400 Query is too complex`), and does not say what counts how much. Refused was `Base item` on a Rare amulet: the empty slots, Spirit (searched under two stat ids), two more rows and all filters; without the empty slots it was accepted. From that size on `Base item` starts with `Sanctified` and `Fractured` on any. That this is enough is not proven yet. If a search is refused all the same, the window says so and offers `Search without …`, which drops one thing per click and searches again: first those two filters, then the empty slots, then a row searched under several stat ids, then the last ticked row. Nothing is sent without the click. Below it, `Open on trade site (log in there for more filters)` opens the search with the ticked rows in the user's browser; a login there raises the site's limit, and the app never sees it ("No login, ever", spec 0004, stays: GGG's OAuth has no scope for the trade search).
- Not taken from EE2: its rule to offer the base search only for Items with crafting value (here the button is always there).
- With nothing ticked by these rules (a Rare with none of the key values), the search still runs on the kind and the filters; the window shows `Nothing ticked: tick what matters on this item.` above the Listings.

### Rules

- Both presets are computed here (`src/price-check/presets.ts`) from the vendored `TradeRows`; no vendored file changes. Rules of EE2 for which the vendored rows have no row are dropped: block, runic ward and weapon spirit.
- A Modifier that counts in a ticked total is not ticked itself.
- `Similar` and `Exact` stay exactly LazyPoe2's.

### Settings

- `First ticks` (Rare, Unique and Normal Items): `Key stats` (default) or `Similar`. Key `modules.priceCheck.firstTicks`: `"keyStats"` | `"similar"`.
- `First ticks, magic`: `Base item` (default), `Key stats` or `Similar`. Key `modules.priceCheck.firstTicksMagic`: `"base"` | `"keyStats"` | `"similar"`.

## Part 3: currency and its Price Group

Planned anew on 2026-12-30. The first plan (the Trade Site's Currency Exchange) failed its spike; the findings are at the end.

### Behaviour

- A Price Check on a currency-like Item (orbs, fragments, essences, runes, bones, omens, …) no longer answers `Price Check does not support this kind of item yet.` It shows:
  - **Header**: the Item's name and its Price Group (`Abyssal Bones`).
  - **This item**: its price for one piece (`12 ex`; from one divine orb on `1.4 div` with the exalted value small beside it), for a stack also the stack's value, and the change over the last 7 days (`+12 %`).
  - **Same group**: the other Items of the Price Group with their prices, dearest first, the checked one marked. A click on one makes it the checked Item (no key is sent, no request).
  - A line `Prices: poe.ninja, 14 minutes ago`, and `Trade site ↗`, which opens the Trade Site's exchange for the Item in the browser.
- No Search Rows, presets or filters for these Items, and no request to the Trade Site.
- With the source switched off (the default): `Currency prices come from poe.ninja and are switched off: Settings → Price Check.`
- An Item poe.ninja does not list: its name, `No price for this item on poe.ninja.`, and the group if its category is known.

### Rules

- **Source**: poe.ninja's economy overview, under the rules of ADR 0008: one request for the checked Item's category, sent by the Price Check, kept in memory for 30 minutes per League and category. Within that time a check in the same category sends nothing.
- **Which Items**: Items without Modifiers whose name is in the bundled exchange list of the vendored trade data, or in the category the answer carries. Gems are left out.
- **Category of an Item**: from the bundled trade data (the Trade Site's exchange category), mapped to poe.ninja's category of the same content (Currency, Fragments, Abyss, Essences, Runes, Ritual, Expedition, Delirium, Breach, Verisium, Forgemarks, UncutGems; Soul Cores and Idols are their own categories at poe.ninja). An Item of a category without a counterpart (Waystones) stays unsupported. The mapping is a table with a test against the bundled names.
- **Price**: poe.ninja's value for one piece, converted with the rates of the same answer; no own estimate. Shown in exalted orbs below one divine orb, in divine orbs from there on.
- **Price Group**: the Items of the answer's category; a large category is cut as decision 4 says.
- **League**: the Price Check's League. poe.ninja names Leagues its own way; if it does not know the League the window says `poe.ninja has no prices for this league.`
- **Failure**: no answer or an answer that cannot be read: `poe.ninja did not answer.` and a `Try again` button; nothing is retried by itself.
- **Log**: each request with category, status, time taken and the number of prices; each check answered from memory.

### Settings

- Price Check gains `Currency prices from poe.ninja` (off at first), with the notice: `Asks poe.ninja for the prices of one category when you price check a currency. poe.ninja sees your IP address, the league and the category, not the item.`

### Out of this part

Offers and sellers of the Trade Site's exchange, gems, waystones, price charts, what a boss invitation drops, buying through the window, prices in other windows (Crafting materials).

## Glossary (to add with the build)

- **Panel Slot**: the place directly beside one of the game's side panels where the Price Check window goes.
- **Currency-like Item**: a stackable Item without Modifiers that is traded for other currency: orbs, bones, essences, runes, fragments. _Avoid_: stackable, bulk item.
- **Price Group**: the currency-like Items of one league mechanic or kind, shown together with their prices (Abyssal Bones). _Avoid_: Exchange Group (the first plan's word), category.
- **Price Source**: a site prices are read from: the Trade Site for equipment, poe.ninja for Currency-like Items.

## Contracts (changes)

- Payload of `price-check://item` and `get_price_check()` gains `position: "panel" | "cursor"` (how the window was placed: the page fills the height or fits its content), `firstTicks` and `firstTicksMagic`.
- `report_price_check_size` is ignored while the window is in a Panel Slot.
- New command for the page: `currency_prices({ league, category })` → `{ league, category, fetchedAt, prices: [{ name, exalted, change7d? }], divine }` (one divine orb in exalted orbs), from memory when younger than 30 minutes; errors as text. Added to the `price-check` capability, as is `open_trade_exchange({ league, id })`, which opens the Trade Site's exchange page for one Item in the browser. `fetchedAt` is in milliseconds since 1970 and `cached` says whether the answer came from memory. The payload gains `currencyPrices: boolean`.
- `set_price_check` accepts `position`, `firstTicks`, `firstTicksMagic` and `currencyPrices`.
- Browser mocks: `price-check.html?mock=docked` (full height), `rare` (now `Key stats`), `similar`, `key-stats-boots`, `key-stats-weapon`, `magic-base`, `magic-key-stats`, `currency`, `currency-stack`, `currency-large`, `currency-loading`, `currency-off`, `currency-unlisted`, `currency-failed`; `settings.html?mock=price-check-on` shows the two new settings.

## Acceptance criteria

1. At 2560×1440 and 1920×1080 the window's edge is within 2 pixels of the inventory's and of the stash's inner edge, top to bottom of the game.
2. A check from the inventory opens right of centre, from the stash left of centre, at the same place every time.
3. In a 4:3 game window the window opens beside the cursor.
4. For the fixture `rare-gloves.txt`, `Key stats` ticks the totals and defences named above and no Modifier row; `Similar` gives the same ticks as before this spec.
5. A check on an Abyss bone shows its price and the other bones after one request to poe.ninja; a second check on another bone within 30 minutes sends no request (log).
6. With `Currency prices from poe.ninja` off, a network capture shows `www.pathofexile.com` only; with it on, also `poe.ninja`, and only after a check on a Currency-like Item.

## Suggested order

1. (Built together with step 2; to be confirmed by the owner in the game.) **Spike, placement** (in the game, throw-away): the window in both slots; measure the panel's edge at the owner's resolution and one other; confirm the constant and the DPI handling.
2. (Done.) Placement in `price_check.rs` (pure function with tests, as `placement` today), the setting, the page's full-height layout, mock `docked`.
3. (Done: `presets.ts` with tests on the fixtures, mocks checked in the browser; `Base item` added on the owner's request.) `Key stats`: first a table of every rule against the rows the vendored logic gives for the fixtures (which rules have a row, which are dropped), then `key-stats.ts` with tests, the button, the setting, mocks.
4. (Done, 2026-12-30: the exchange cannot carry part 3; findings at the end.) **Spike, Currency Exchange**.
5. (Done.) `currency_prices` in Rust (`prices.rs`: request, reading, 30-minute memory, log, tests against a saved answer and a local server), the setting with its notice.
6. (Done; the categories come from the vendored catalogue's own poe.ninja categories, with the table as the fall-back.) The page: category table with its test, the currency view, the Price Group with decision 4's cut, mocks.
7. The owner checks it in the game: a bone, a stack of orbs, an essence, an Item without a price.
8. (Done.) README, GLOSSARY, `NOTICE.md` (EE2 named as the origin of the placement constant and the `Key stats` rules; LazyPoe2's `prices.ts` as the pattern), spec 0004's network list, ADR 0008 accepted.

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

Taken by the owner on 2026-12-30, each as recommended (the owner chose poe.ninja over the exchange and over dropping part 3 that day):

8. **Its own switch, off at first**: recommended. A second host is a new thing the owner of an installation agrees to, as with the Module itself; the alternative is to switch it on together with the Price Check.
9. **One category per check, kept 30 minutes**: recommended over loading all fifteen categories at once; a request follows a key press and asks for what is looked at.
10. **No offers from the Trade Site's exchange in the window**, only the `Trade site ↗` link: recommended, the exchange answered 401 without a login and its offers were poor.
11. **The 7-day change beside the price, no chart**: recommended, the answer carries it and it says whether a price is moving.
12. **Decision 4 stays** for large groups (Runes, Essences, Ritual): the Items that share the checked Item's tier word or family. Decision 5 no longer applies.

## Findings from Exiled Exchange 2 (2026-12-28)

Read only, nothing built or run; paths are in its repository.

- **Placement** (`renderer/src/web/price-check/PriceCheckWindow.vue`, `overlay/OverlayWindow.vue`): one transparent window over the game; the price check is a column in it. Side: cursor x against the middle of the window. The game panel is taken as `height × 986 / 1600` wide ("sidebar is 986px at Wx1600H"); the column is 28.75 rem (460 px) wide and full height. The panel is not detected; without a side panel the slot is used all the same.
- **First ticks** (`price-check/filters/`): for Magic and Rare Items a "pseudo" preset: search by category, not unique, not corrupted; ticked are total elemental resistance, chaos resistance, total life, movement speed, the defences (at 20 % quality) and the DPS rows (physical from 67 % of the total, elemental from 15 %); every single Modifier is shown unticked. Minimum 10 % under the value (uniques: 10 % of the roll range), maximum open. Uniques: lines with a fixed value hidden, and all ticked when three or fewer remain. A second tab searches the base (item level, tier 1 and 2 Modifiers only).
- **Related prices** (`price-check/related-items/`, `background/Prices.ts`): groups from a hand-kept list (`item-drop.json`, 115 groups; no essences, runes or soul cores). Prices are not from the Trade Site: one overview file per League from the author's own server (`api.exiledexchange2.dev`, apparently a mirror of poe.ninja), reloaded at most every 31 minutes while price checks happen. The Trade Site's Currency Exchange is used only for the checked Item's own offers (`price-check/trade/pathofexile-bulk.ts`: `POST /api/trade2/exchange/{league}`, body `{ engine: "new", query: { have, want, status, minimum }, sort: { have: "asc" } }`).

## Findings from the Currency Exchange spike (2026-12-29 and 2026-12-30)

Eleven requests, each sent by a Price Check of the owner in a throw-away build (`src/price-check/exchange-spike.ts`, `trade_exchange` in `trade.rs`), League `Conquerors of Wraeclast`, no login. The answers are kept outside the repository.

- **Address and body** hold: `POST /api/trade2/exchange/poe2/{league}`, body `{ query: { status: { option }, have: [ids], want: [ids] }, sort: { have: "asc" }, engine: "new" }`. One answer carries everything: `{ id, complexity, total, result: { <id>: { listing: { indexed, account, offers: [{ exchange: { currency, amount }, item: { currency, amount, stock } }] } } } }`, at most 100 sellers, no second request for the offers.
- **Several Items in one request: refused.** `want` with the 16 Abyssal Bones, and with 38 Currency Items, answers `400 Too many items \`want\` items selected.` The largest number the site takes was not found. A group therefore costs about one request per Item.
- **Limits** (policy `trade-exchange-request-limit`, by IP): 5 in 15 s, 10 in 90 s, 30 in 300 s; the penalties are 60 s, 300 s and 1800 s. A group of 16 takes at least two and a half minutes; nothing larger than 30 Items fits in five minutes.
- **What the offers are**: players' own bulk listings, not the game's automatic exchange. The sort `have: asc` goes by the bare amount whatever the currency: with `have` of exalted, divine and chaos the first hundred offers of a Gnawed Jawbone were `1` each, 67 of them one divine orb. So one currency per request, or the price means nothing.
- **How thin they are**: Ancient Jawbone for exalted orbs: one offer in all. Divine Orb for exalted orbs: 26 offers, the first two at 5 and 200, then 320 to 360, the last at 71 million. Greater Body Rune (any status): 549 offers from 1 to 5. Leaving out the two cheapest and taking a middle value of the next ones would do where there are twenty offers or more; below that there is no honest price.
- **Without login it stopped answering**: on 2026-12-30 all four requests got `401 Unauthorized` with no limit headers, while the Item search answered as usual forty minutes earlier. Whether that lasts is not known.

**What follows**: with one request per Item, ten requests in ninety seconds, prices that need a request per currency, and an address that may now need a login (which this tool never has: spec 0004), the Currency Exchange cannot carry the `Same group` list. Decision 5's condition for looking at another source is met; the owner decides.
