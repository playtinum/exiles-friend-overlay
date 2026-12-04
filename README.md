# Exiles Friend

A small, unobtrusive overlay for Path of Exile 2 on Windows. While you play, a single-line badge shows the current Area, its Area Level, your Character Level, the Safe Zone and your XP Multiplier, coloured green, yellow or red when an XP Penalty applies. Everything it knows comes from the game's Client Log.

See [GLOSSARY.md](GLOSSARY.md) for the terms used here and [spec 0001](docs/spec/0001-xp-penalty-overlay.md) for the full behaviour.

## Prerequisites

- Path of Exile 2 installed through Steam (the Client Log is found automatically; other installs need `clientLogPath`, see below).
- The game running in **Windowed Fullscreen** (borderless). Exclusive fullscreen is not supported.
- The **English** game client (the overlay reads English log lines).
- To build: [Rust](https://rustup.rs/) (stable, MSVC toolchain), [Node.js](https://nodejs.org/) for the Tauri CLI, and the Microsoft Edge WebView2 runtime (preinstalled on Windows 10/11).

## Build and run

```powershell
npm install
npm run tauri dev     # run a development build
npm run tauri build   # build an optimised executable (src-tauri\target\release\exiles-friend.exe)
```

Run the Rust tests with `cargo test` in `src-tauri`. The web UI also runs standalone in a browser with mocked data: open `src/index.html` (all badge states) or `src/set-level.html`.

## Using it

- The badge is visible only while the game is the foreground window, and mouse clicks pass through it to the game.
- Hold **Ctrl+Shift** (configurable) to drag the badge; its position is remembered.
- The tray icon menu lets you pick the **Active Character**, **Set level…** manually, **Open config folder** and **Quit**.

## Configuration

Settings live in `%APPDATA%\ExilesFriend\`. `config.json` is optional and only read (create it yourself; the tray's Open config folder opens the folder). Changes apply while running. Example:

```json
{
  "clientLogPath": "E:\\Games\\Path of Exile 2\\logs\\Client.txt",
  "moveHotkey": "Ctrl+Shift"
}
```

| Key | Meaning | Default |
|---|---|---|
| `clientLogPath` | Full path to `Client.txt`, overriding Steam auto-detection. | auto-detect via Steam |
| `moveHotkey` | Modifiers to hold while dragging the badge: a `+`-joined list of `Ctrl`, `Shift`, `Alt` (case-insensitive). Invalid values mean the default. | `Ctrl+Shift` |

`state.json` in the same folder is written by the app (known Characters, Active Character, badge position, read position in the Client Log). Deleting it resets that state.

## Privacy

Exiles Friend reads game data only from the Client Log ([ADR 0002](docs/adr/0002-client-log-is-the-only-game-data-source.md)). It never reads game memory, modifies game files or sends input to the game. The Client Log also contains private chat: it is processed locally only, never uploaded, and only derived state (Characters, levels, current Area, read position) is stored in `state.json`.
