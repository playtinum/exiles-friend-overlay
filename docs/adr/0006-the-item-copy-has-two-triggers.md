# The item copy has two triggers: the Price Check hotkey and the Crafting hotkey

Status: accepted with [spec 0005](../spec/0005-crafting-module.md). Amends [ADR 0004](0004-item-text-and-trade-site-for-the-price-check.md), whose wording names the Price Check hotkey as the only cause of input sent to the game.

The Crafting Module needs the same Item Text as the Price Check, and the owner wants to open it directly from the game, not only by way of a Price Check. So the Crafting hotkey also sends the game's item-copy key once and reads the clipboard once. Both hotkeys call the same code (`item_copy.rs`), so the rules of ADR 0004 hold for both without being written twice: one copy and one clipboard read per manual key press, no timer, no retry, no repeat while the key is held, only while the game is in front, text that is not an Item Text is discarded, the clipboard is never written. Each trigger sits behind its own Module switch, off by default, with its own notice before it is turned on.

The `Craft` button of the Price Check window is not a third trigger: it hands over the Item Text the Price Check already holds and sends nothing to the game.

## Considered Options

- **Only the `Craft` button, no second hotkey**: keeps one trigger, but every craft look-up would first send a search to the Trade Site, which is a needless request and needs a League; rejected.
- **One hotkey for both, with a choice in the window**: one trigger, but couples two Modules that are switched on separately and makes the Price Check window a menu; rejected.
- **A second copy routine for Crafting**: rejected, two implementations of a rule that must hold exactly are how it stops holding.

## Consequences

- "Input sent to the game" now means: the single item copy, caused by the Price Check hotkey or the Crafting hotkey. Still never anything else; in particular no Craft Method is ever applied in the game.
- The two hotkeys must differ (validated together with the Act Timer hotkeys), so one key press can never cause two copies.
- With both Modules off, no key is sent and the clipboard is not read.
- A later Module that needs the Item Text must use `item_copy.rs` and gets its own switch, notice and line in this list.
