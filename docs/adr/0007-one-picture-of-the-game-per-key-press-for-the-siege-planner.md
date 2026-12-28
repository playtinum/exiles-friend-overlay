# The Siege Planner takes one picture of the game window per key press

Status: accepted with [spec 0006](../spec/0006-siege-planner-module.md). Amends [ADR 0002](0002-client-log-is-the-only-game-data-source.md) for the Siege Planner Module only.

The Client Log says nothing about the armies of a siege, and the game has no copy function for them, so the only way to read them is from the screen. When the user presses the Siege Planner hotkey, the app copies the game window's part of the screen once and reads the army tiles from that picture. GGG's developer policy allows this for apps that run apart from the game: screen information may be read "as long as the user is aware of what you are doing with that data", and "Reading from the screen or clipboard may only be performed once per manual key press". The window's picture button counts the same: one click by the user takes one picture, never more, and nothing takes a picture without a press or a click. GGG's wording names a key press; treating one mouse click on a button as the same manual action is our reading, not something GGG has said. The Module is off by default and says what it does before it is turned on, so the promise of ADR 0002 holds for everyone who does not switch it on.

## Considered Options

- **Stay with pasted screenshots** (the standalone Siege Planner): nothing new in the Overlay, but three steps per reading (snipping tool, switch window, paste) in a league mechanic with many battles.
- **Open the planner by itself when the siege screen appears**: the most convenient, but it means watching the screen without a key press, which GGG's policy names as not allowed ("automated invocations").
- **Windows' newer capture interface (Windows.Graphics.Capture)**: also works for a covered window, but draws a border around the captured window on older Windows versions and needs far more code. A plain copy of the screen is enough because the game is in front when the hotkey fires.

## Consequences

- Still never: reading game memory, changing game files, any input to the game for this Module, any network request by this Module.
- The picture shows whatever the game shows at that moment, which can include chat. It is kept in memory until the Siege Planner window has taken it, is never written to disk and never leaves the computer; only its size goes to the log file.
- A game in exclusive fullscreen gives a picture of a single colour. The Module needs Windowed Fullscreen or a window, as the Overlay does anyway.
- The Module's own window is hidden for the moment of the picture so it cannot cover the army tiles. Other windows above the game (the Overlay's badges, other tools) are in the picture.
- GGG does not approve individual tools and can change its policy. If it does, this Module is the part to switch off.
