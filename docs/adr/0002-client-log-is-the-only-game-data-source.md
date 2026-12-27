# The Client Log is the only source of game data

Status: amended by [ADR 0004](0004-item-text-and-trade-site-for-the-price-check.md) for the Price Check Module (proposed) and by [ADR 0006](0006-one-picture-of-the-game-per-key-press-for-the-siege-planner.md) for the Siege Planner Module; unchanged for everything else.

The Overlay reads game state exclusively from the PoE2 Client Log; it never reads game memory, modifies game files, or sends input to the game. GGG's developer policy allows tools that use "the game's logs" (with the user aware of what happens to the data) and forbids memory reading and input automation under the Terms of Use. This means some facts (e.g. Character Level right after login) must be inferred or cached rather than read directly. The log also contains private chat, so it is processed locally only and never uploaded.
