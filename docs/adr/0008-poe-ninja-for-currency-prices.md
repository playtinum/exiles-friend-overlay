# Currency prices come from poe.ninja, a second host beside the Trade Site

Status: proposed with [spec 0007](../spec/0007-price-check-docking-presets-exchange.md), part 3; waits for the owner's decisions there. Amends [ADR 0004](0004-item-text-and-trade-site-for-the-price-check.md), which names the official Trade Site as the only host the Price Check contacts.

The Price Check is to show what a currency-like Item (an orb, a bone, an essence, a rune) is worth, and with it the prices of the other Items of the same league mechanic. The Trade Site's Currency Exchange was tried for this on 2026-12-29 and 2026-12-30 (spec 0007, "Findings from the Currency Exchange spike") and cannot carry it: it takes about one request per Item at ten requests in ninety seconds, its offers are players' own listings that need a request per currency to compare, and on the second day it answered `401 Unauthorized` without a login, which this tool never has.

So the prices of currency-like Items are read from **poe.ninja's public economy overview** (`GET https://poe.ninja/poe2/api/economy/exchange/current/overview?league=<League>&type=<category>`): one request gives every Item of one category (Abyss, Essences, Runes, …) with its value and the rates between exalted, chaos and divine orbs. Rules:

- Off until the owner switches it on in Settings, with a notice naming the host; the Price Check for equipment works without it.
- A request is sent only by a Price Check on a currency-like Item (a key press of the user), for that Item's category only, and at most once in 30 minutes per League and category; the answer is kept in memory. Nothing is loaded at start, in the background or for categories nobody checked.
- What poe.ninja learns: the IP address, the League's name and the category. Not the Item, no account, no character; no cookie is set or kept, redirects are not followed.
- The same User-Agent as for the Trade Site (`ExilesFriend/<version> (contact: <repository>)`).
- A failed request is not retried by itself; the window says so and the next Price Check asks again.
- Equipment prices stay with the Trade Site alone. poe.ninja is asked for nothing else (no builds, no item overviews, no history beyond what the overview carries).

## Considered Options

- **The Trade Site's Currency Exchange** (the first plan): rejected on the spike's findings above.
- **Exiled Exchange 2's price server** (`api.exiledexchange2.dev`): one file per League with everything, but a private server of another project, not offered for other tools; rejected.
- **No currency prices**: keeps one host, and leaves out what the owner asked for; rejected by the owner on 2026-12-30.
- **All categories at once, refreshed in the background** (as LazyPoe2 does): prices are there before the first check, at fifteen requests per refresh whether or not anything is checked; rejected, a request should follow a key press.

## Consequences

- The app has a second host in its network list (spec 0004, "Network"); README and the Settings notice name it.
- poe.ninja's values are its own estimate from the game's exchange, in whole categories: an Item it does not list has no price here, and a wrong name match shows the wrong price. The window names the source and the time of the data.
- The API is public but not promised: if its shape changes the currency check fails with a message and the rest of the Price Check is untouched.
- LazyPoe2's `prices.ts` (GPL-3.0) reads the same overview; its reading rules can be taken as the pattern (ADR 0005), without its Vue state and background refresh.
