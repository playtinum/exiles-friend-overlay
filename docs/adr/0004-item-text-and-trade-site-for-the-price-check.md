# The Price Check reads Item Text through the game's own copy and asks the Trade Site

Status: proposed with [spec 0004](../spec/0004-price-check-module.md). Amends [ADR 0002](0002-client-log-is-the-only-game-data-source.md) for the Price Check Module only. Amended by [ADR 0006](0006-the-item-copy-has-two-triggers.md): the Crafting hotkey is a second trigger of the same item copy. Amended by [ADR 0008](0008-poe-ninja-for-currency-prices.md): currency prices come from poe.ninja, a second host.

The Client Log says nothing about Items, so a Price Check cannot be built on it. When the user presses the Price Check hotkey, the app sends the game's own item-copy key once, reads the clipboard once, and sends the resulting search to the official Trade Site. GGG's developer policy allows this pattern ("Reading from the screen or clipboard may only be performed once per manual key press", one in-game action per key press), and it is what the established trade tools do. The Module is off by default and says what it does before it is turned on, so the promise of ADR 0002 holds for everyone who does not switch it on.

## Considered Options

- **Stay with the Client Log only**: no Price Check at all; rejected, the owner wants it inside the Overlay.
- **User presses the game's copy key, the app watches the clipboard**: sends no input, but means reading the clipboard continuously, which GGG's rule does not allow, and two key presses per check.
- **Screen reading (OCR)**: no input sent either, but unreliable for modifier tiers and far more work.

## Consequences

- Still never: reading game memory, changing game files, any other input to the game, any login to pathofexile.com.
- The app now makes network requests (Trade Site only, on the user's key press or click) and must follow the Trade Site's rate limits and identify itself with a User-Agent.
- The Trade Site's search addresses are the ones its own pages use, not a documented API; they can change without notice.
- The Client Log rule of ADR 0002 (processed locally, never uploaded) is unchanged.
