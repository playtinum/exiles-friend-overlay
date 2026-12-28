# Spec 0006: Siege Planner Module

Status: implemented on branch `feat/siege-planner`; not yet tried in a real siege
Context: read [GLOSSARY.md](../../GLOSSARY.md), [ADR 0007](../adr/0007-one-picture-of-the-game-per-key-press-for-the-siege-planner.md) and [spec 0004](0004-price-check-module.md) first ("The Module", "The hotkey"): this Module follows the Price Check's pattern (off by default, no badge, a hotkey, a window on demand). All other Modules stay exactly as they are.

## Goal

In the league mechanic Conquerors of Wraeclast the owner fights sieges: an Enemy Army of up to eight Stacks against a Line-up chosen from their own Troops. The standalone Siege Planner already reads both from a screenshot and recommends a Line-up, but every reading needs a screenshot tool, a window switch and a paste. In the Overlay one key press in the game does all of that.

## User-visible behaviour

### The Module

- A Module **Siege Planner** (id `siegePlanner`), **off by default**. It has no badge: it is not part of the Group, the Layout or `layout.order`.
- While it is off, the app behaves exactly as before: no hotkey is registered, no picture is taken and the window does not exist.
- Turning it on in Settings asks first and says what it does (see "Settings").

### Reading a siege

1. In PoE2, open a siege's enemy panel or your own army screen.
2. Press the hotkey (default `Alt+B`). The app takes one picture of the game window.
3. The Siege Planner window opens at the right edge of the game's monitor with the review dialog: every Stack it found with its portrait and count, to check and correct. `Apply` takes them over as the Enemy Army or as your Troops.
4. The window shows the Recommendation: the Line-up for rows I and II from your Troops, the siege weapon position, and your units ranked by how well they counter this enemy.
5. Pressing the hotkey again takes a new picture, for example of your army screen after the enemy panel.

A press while a dialog of the window is open is ignored by the page (the picture is dropped). If the picture shows no army tiles, the window says so and nothing changes.

### The Siege Planner window

- The page is the standalone Siege Planner's page, unchanged, in one column: Screenshot, Enemy army, Your troops, Recommendation. On top the Overlay adds a title bar to drag the window and a close button; at the bottom the notice that the tool is not affiliated with Grinding Gear Games.
- Everything the standalone page can do works here too: picking units and typing counts by hand, and pasting or dropping a screenshot.
- 460 px wide and four fifths of the monitor's height; the content scrolls.

### Window behaviour

- The window opens without taking the keyboard from the game. A click into it gives it the keyboard like any window; a click into the game gives it back.
- It stays open over the game, so the Line-up can be read while placing units. It closes with its `✕` or with `Esc` while it has the keyboard and no dialog is open. `Esc` in the game is left to the game.
- While neither the game nor the app is in front, it is hidden; it comes back with the game.
- It can be dragged by its title bar. Its place is kept until the app ends or the Module is switched off; it is not saved.
- The Enemy Army, your Troops and the siege weapon position are kept between sessions.

### Settings

A section **Siege Planner** with the switch and the hotkey field.

- Turning the switch on shows first: "Siege Planner takes one picture of the game window each time you press its hotkey, and reads the army tiles from it. The picture stays on this computer, is not saved and is not sent anywhere. Nothing is sent to the game, and the screen is never read without a key press." with `Turn on` and `Cancel`.
- The hotkey follows the rules of the other action hotkeys (at least one modifier plus one key; empty disables it). It must differ from the Act Timer's and the Price Check's hotkeys. If another program holds it, the section says "This hotkey is in use by another program."

## Rules

### What is read from the game and sent to it

- One picture of the game window's client area per press of the hotkey, and at no other time: no timer, no watching for the siege screen, no second picture after a failed reading.
- The picture is copied from the screen as Windows shows it. No game memory is read, no game file is touched, nothing is injected.
- Nothing is sent to the game. The hotkey is registered with Windows only while the Module is on and the game is in front, so the game does not see it.
- The picture is held in memory until the window has taken it (or the window is closed, or the Module is switched off), then dropped. It is never written to disk.

### The hotkey

- Registered only while the Module is on, the game is in front and the window exists. Windows refusing it is retried every 5 s and shown in Settings.
- In `config.json`, a hotkey equal to an Act Timer hotkey or the Price Check's leaves the Siege Planner without one.

### Network

None. The built page carries a Content Security Policy that allows no remote host; data and portraits are files of the app.

### Edge cases

- **Exclusive fullscreen**: the picture is one colour. The window says the game probably runs in exclusive fullscreen and asks for Windowed Fullscreen; the log notes it.
- **The window covers the tiles**: it is hidden for the picture and shown again.
- **Other windows over the game** are in the picture; the Overlay's badges are small and do not look like army tiles.
- **Several monitors, scaling**: the picture is in physical pixels of the game window; recognition works at any size (Siege Planner tests cover 60% to 220%).
- **Hotkey pressed outside a siege**: the review does not open; the window says no army tiles were found.

## Data and vendored code

- Recognition, scoring and the page are developed and tested in the Exiles Friend Siege Planner repository. `scripts/sync-siege-planner.mjs` copies them unchanged to `vendor/siege-planner/core` and `vendor/siege-planner/ui`, the data to `src/public/siege-data`, and records the commit in `vendor/siege-planner/SOURCE.md` and `manifest.json`.
- Written here: `vendor/siege-planner/platform` (how the page loads data, receives pictures and stores its state inside the Overlay), `src/siege-planner.html` (the Siege Planner's page plus a title bar), `src/siege-planner/main.js` and `src/siege-planner.css`.
- Unit data comes from poe2db.tw (CC BY-NC-SA 3.0); the portraits are artwork © Grinding Gear Games. See [NOTICE.md](../../NOTICE.md).

## Persistence

### `config.json`

```json
{ "modules": { "siegePlanner": { "enabled": false, "hotkey": "Alt+B" } } }
```

Both keys are optional and read leniently: a wrong type means the default, an invalid hotkey means the default, `""` disables the hotkey.

### The window's local storage

The Enemy Army, your Troops, the siege weapon position, and up to 60 portrait templates learned from corrections in the review. On this computer only.

### `exiles-friend.log`

The Module being switched on and off, each picture (size, time taken, whether it was one colour), the page taking it (size in KB), a refused hotkey and page errors. Never the picture itself or anything read from it.

## Contracts

### Siege Planner window (`siege-planner`, page `siege-planner.html`)

- Event `siege-planner://picture` `{ width, height, blank }`: a picture is ready (`blank`: it is one colour).
- Command `take_siege_picture` → the bytes of a BMP file (32 bits per pixel, top row first), once; empty if there is none.
- Command `capture_siege_picture`: one click on the window's picture button (title bar or Screenshot section) asks for one picture of the game window the last picture came from; the picture arrives as the event above. It does nothing while the Module is off.
- Command `close_siege_planner`: hides the window; if it had the keyboard, the game gets it back.
- Command `log_message` (shared).

### Settings window

- `get_siege_planner_settings` → `{ enabled, hotkey, hotkeyError, configError }`.
- `set_siege_planner({ patch: { enabled?, hotkey? } })` → the same model afterwards, or an error text.

### Capabilities

`capabilities/siege-planner.json`: listen to events, start dragging, the two commands above and `log_message`. The Settings capability gets the two settings commands.

### Browser mocks

`siege-planner.html` runs as a plain page (pictures by paste, drop or file). `settings.html?mock=siege-planner-off | siege-planner-on | siege-planner-consent | siege-planner-hotkey-taken`.

## Architecture

- `src-tauri/src/capture.rs`: the screen copy and the BMP file (pure parts tested).
- `src-tauri/src/siege_planner.rs`: the Module's thread (window, hotkey registration, visibility), the two commands.
- `src-tauri/src/core/config.rs`: `SiegePlannerConfig`, parsing and hotkey validation. `settings.rs`: the two settings commands.

## Acceptance criteria

1. With the Module off, no hotkey is registered and no picture is ever taken.
2. One press of the hotkey in the game takes exactly one picture and opens the window with the review of the Stacks on screen.
3. Applying an enemy panel and an army screen gives the same Recommendation as the standalone Siege Planner for the same pictures.
4. The window does not take the keyboard when it opens; typing a count works after a click into it.
5. The window stays over the game while placing units and is hidden while another program is in front.
6. A game in exclusive fullscreen gives the message about Windowed Fullscreen, not a wrong reading.
7. No network request is made by the Module.

## Out of scope (backlog)

- Saving the window's place and size in `state.json`.
- Reading the siege weapon's position from the picture.
- Skipping the review when every Stack was read with high confidence.
- A tray item.
- Cropping the picture to the army panel before it is handed to the page.

## Decisions

- **One picture per key press, never by itself** (ADR 0007).
- **The page is vendored unchanged** instead of rewritten in TypeScript: one place to develop and test recognition and scoring.
- **A normal window instead of a click-through badge**: counts and units must be editable, and the Line-up must stay readable during placement.
- **`Alt+B` as the default**: not next to the movement keys, and free in the game's default bindings as far as known.
