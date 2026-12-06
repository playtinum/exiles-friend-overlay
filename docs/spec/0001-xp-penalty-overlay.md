# Spec 0001: XP Penalty Overlay

Status: ready for implementation
Context: read [GLOSSARY.md](../../GLOSSARY.md), [ADR 0001](../adr/0001-tauri-for-the-overlay.md) and [ADR 0002](../adr/0002-client-log-is-the-only-game-data-source.md) first. Use glossary terms in code, UI and commits.

> **Partly superseded by [spec 0002](0002-modules-settings-act-timer.md)**: the badge becomes the XP Penalty Module; the tray's Set level… window is replaced by the Settings window; the Active Character rule gains one exception (a newly detected Character becomes Active when its first level-up names it); the app now writes `config.json` from Settings; the view model is nested per Module; each Module has its own Overlay window with its own saved position (`overlayPositions` replaces `overlayPosition`); `[SCENE] Set Source [Act N]` is no longer an Area Name. Where the two differ, spec 0002 wins.

## Goal

While playing Path of Exile 2, the user sees at a glance, in a small and unobtrusive Overlay, whether the Active Character suffers an XP Penalty in the current Area, how large the penalty is, and which Character Levels are inside the Safe Zone.

Scope: PoE2 only, Windows only, Steam install only, English game client, personal use (public release later).

## User-visible behaviour

### The badge

The Overlay is one single-line badge, for example:

```
Cemetery of the Eternals · Area 7 · Lvl 6 · Safe 4–10 · Rec 5 · XP 100 %
```

- If the Area has a Recommended Level (and is not a town/hideout), always show it as `Rec 5` directly after the Safe Zone and before XP (no dot after `Rec`; XP stays last). It is muted like the Safe Zone; when the Character Level is known and below it, only that segment is emphasised subtly (state accent colour, no extra icon or width). Areas without a Recommended Level show no such segment.
- Colour states (subtle: tinted text or accent, semi-transparent dark background, rounded, small; it should look polished but not draw attention):
  - **Neutral (grey)**: town or hideout, Character Level unknown, or no Area seen yet.
  - **Green**: XP Multiplier = 100 %.
  - **Yellow**: 50 % ≤ XP Multiplier < 100 %.
  - **Red**: XP Multiplier < 50 %.
- In towns/hideouts show the Area Name only, with no Area Level, Safe Zone or XP.
- Character Level unknown: show `Lvl ?`, neutral state.
- Recommended Levels may be fractional (`15.5`); display as given.

### Window behaviour

- Transparent, borderless, always-on-top, click-through. Mouse input passes to the game.
- Visible only while the PoE2 game window is the foreground window. Hidden otherwise (alt-tab, desktop).
- **Move**: while **Ctrl+Shift** is held, the Overlay stops being click-through and can be dragged. On release it becomes click-through again. The position persists across restarts. The key combination is configurable in the config file (`moveHotkey`, see Persistence).
- Requires PoE2 to run in *Windowed Fullscreen* / borderless; exclusive fullscreen is out of scope.

### Tray icon

A system-tray icon with a menu:
- **Active Character ▸**: lists all Characters known from the Client Log (name, class, level), most recently seen first, with a check mark on the Active Character; the selected one becomes the Active Character. The list follows level-ups while running.
- **Set level…**: small window to manually override the Active Character's Character Level (1–100). Disabled without an Active Character. This window may take focus; the Overlay never does. *(Superseded by spec 0002: replaced by the Settings window.)*
- **Open config folder**, **Quit** (saves `state.json` before exiting).
- When the Client Log is not found, a disabled hint at the top: `Client Log not found: set clientLogPath in config.json`.

## Domain rules

### XP math (source: [mobalytics guide by GuyThatDies](https://mobalytics.gg/poe-2/profile/guythatdies/guides/how-to-campaign-exp), formula fitted for PoE2)

```
PenaltyThreshold(L)     = 3 + floor(L / 16)
EffectiveDifference(L,A)= max(0, |L − A| − PenaltyThreshold(L))
XPMultiplier(L,A)       = max(0.01, ((L + 5) / (L + 5 + EffectiveDifference^2.5)) ^ 1.3)
SafeZone(A)             = all L in 1..100 with |L − A| ≤ PenaltyThreshold(L)   (display min–max)
```

- The penalty applies **in both directions**: below and above the Area Level.
- The guide states the formula is valid up to level 65. Above that we use the same formula, **unverified**; mark it with a code comment. Level 95+ extra penalties are out of scope.

Reference values (must be unit tests):

| Character Level | Area Level | XP Multiplier |
|---|---|---|
| 7 | 7 | 100.0 % |
| 5 | 9 | 88.3 % |
| 10 | 15 | 66.0 % |
| 24 | 30 | 79.3 % |
| 20 | 12 | 34.3 % |
| 40 | 46 | 97.2 % |
| 1 | 10 | 2.8 % |

| Area Level | Safe Zone |
|---|---|
| 1 | 1–4 |
| 7 | 4–10 |
| 9 | 6–12 |
| 16 | 13–20 |
| 30 | 26–35 |
| 46 | 41–52 |
| 65 | 59–72 |

### Area Level

The Area Level always comes from the Client Log, never from a table. The same Area ID can have different Area Levels; for example `G2_6` was observed at 21 and 26.

### Towns and hideouts

These are Area IDs matching `G\d+_town` or starting with `Hideout`. Other special Areas (e.g. `Abyss_Hub`, `Sanctum_*`) are treated as normal Areas.

### Active Character and Character Level

- The Client Log names no Character at login. Character Levels are only known from level-up lines.
- Every level-up line updates the stored level of the Character it names (any Character, including party members).
- On first start, or when no Active Character is stored, the Active Character is the Character named in the most recent level-up line.
- Afterwards, the Active Character changes **only** through the tray menu. Party members' level-ups therefore never hijack it. *(Spec 0002 adds one exception: when a newly started Character's Run is bound by its first level-up, that Character becomes Active. It also adds Settings as a second place to select it.)*
- Manual level override sets the stored level; later level-up lines overwrite it again.
- Known limitation: a brand-new level-1 Character is unknown until its first level-up. The user can still select it after that, or set the level manually.

### Recommended Level

Recommended Levels come from a curated data file, `data/recommended-levels.json`, keyed by Area ID. Values are taken from the guide above. Areas without an entry show no recommendation. Initial content:

| Area ID | Area Name | Rec. |
|---|---|---|
| G1_4 | The Grelwood | 2 |
| G1_5 | The Red Vale | 2 |
| G1_6 | The Grim Tangle | 4 |
| G1_7 | Cemetery of the Eternals | 5 |
| G1_9 | Tomb of the Consort | 6 |
| G1_8 | Mausoleum of the Praetor | 7 |
| G1_11 | Hunting Grounds | 7 |
| G1_12 | Freythorn | 8 |
| G1_13_1 | Ogham Farmlands | 9 |
| G1_13_2 | Ogham Village | 10 |
| G1_14 | The Manor Ramparts | 11 |
| G1_15 | Ogham Manor | 12 |
| G2_1 | Vastiri Outskirts | 13 |
| G2_10_1 | Mawdun Quarry | 14 |
| G2_10_2 | Mawdun Mine | 15.5 |
| G2_2 | Traitor's Passage | 16 |
| G2_3 | The Halani Gates | 17 |
| G2_3a | The Halani Gates | 17 |
| G2_5_1 | Mastodon Badlands | 18 |
| G2_5_2 | The Bone Pits | 19 |
| G2_4_1 | Keth | 19.5 |
| G2_4_2 | The Lost City | 20 |
| G2_4_3 | Buried Shrines | 21 |
| G2_6 | Valley of the Titans | 22 |
| G2_7 | The Titan Grotto | 23 |
| G2_8 | Deshar | 24 |
| G2_9_1 | Path of Mourning | 25 |
| G2_9_2 | The Spires of Deshar | 25 |
| G3_1 | Sandswept Marsh | 28.5 |
| G4_2_1 | Kedge Bay | 40 |
| G4_1_1 | Isle of Kin | 41 |
| G4_1_2 | Volcanic Warrens | 41 |
| G2_12 | The Dreadnought | 26 |
| G4_3_1 | Whakapanu Island | 42 |
| G4_3_2 | Singing Caverns | 42 |
| G4_5_1 | Abandoned Prison | 42 |
| G4_5_2 | Solitary Confinement | 42 |
| G4_7 | Shrike Island | 43 |
| G4_4_1 | Eye of Hinekora | 44 |
| G4_4_2 | Halls of the Dead | 44 |
| G4_8a | Arastas | 46 |
| G4_8b | Arastas | 46 |
| G4_10 | The Excavation | 46 |
| G4_11_1a | Ngakanu | 47 |
| G4_11_1b | Ngakanu | 47 |
| G4_11_2 | Heart of the Tribe | 47 |

The Area IDs of the last 14 rows come from poe2db.tw (Act 2 / Act 4 area pages), not from the Client Log; correct them if the Client Log shows different IDs.

## Client Log

### Location

1. Path from the config file (`clientLogPath`), if set and the file exists.
2. Otherwise, auto-detect Steam: read `SteamPath` from `HKCU\Software\Valve\Steam`, parse `steamapps\libraryfolders.vdf`, and find the library containing `steamapps\common\Path of Exile 2\logs\Client.txt`. On the owner's machine this is `D:\SteamLibrary\...`.
3. Not found: show the neutral badge `Client Log not found`, plus a tray hint to set the path in the config.

### Lines to parse

Each line has the shape `YYYY/MM/DD HH:MM:SS <ticks> <hash> [LEVEL Client <pid>] <message>`. Match on the message only. Anonymised real examples:

```
2026/12/03 23:57:17 93259968 2caa22f9 [DEBUG Client 12972] Generating level 1 area "G1_1" with seed 2134652277
2026/12/03 23:57:17 93259890 7fbd1225 [INFO Client 12972] [SCENE] Set Source [(null)]
2026/12/03 23:57:17 93260312 7fbd1225 [INFO Client 12972] [SCENE] Set Source [The Riverbank]
2026/12/03 01:08:10 11000000 abcdef01 [INFO Client 21056] : Testchar (Sorceress) is now level 7
2026/12/03 23:46:36 92618828 2caa22f9 [DEBUG Client 11908] Generating level 65 area "HideoutArcaneIsle" with seed 1
```

- `Generating level (\d+) area "([^"]+)"` → new Area: Area Level and Area ID. Clear the Area Name until the next scene line.
- `\[SCENE\] Set Source \[(.+)\]` → Area Name, **ignoring** `(null)` and `(unknown)`.
- `: (.+) \((\w+)\) is now level (\d+)` → Character name, class and level.
- Ignore all other lines. The log contains private chat; never persist or transmit log content other than the derived state below.

### Reading strategy

- **Startup**: show the cached state from `state.json` immediately. If `state.json` stores a read offset for the same `Client.txt` and the file is at least that large, continue reading from that offset. Otherwise read the whole file once from offset 0, in fixed-size chunks (never loaded into memory as a whole), in the background, and apply every event; the view model is pushed once, when this catch-up is done, not per line. If no Active Character is stored, the Character of the last level-up in the catch-up becomes it.
- **Running**: poll every 250 ms for appended bytes. Keep an unterminated last line until its newline arrives; accept `\r\n`; decode invalid UTF-8 lossily. Push the view model only when it changed.
- The file is opened with read, write and delete sharing, so the game is never blocked from writing it.
- If the file shrinks (truncated or rotated), restart reading from offset 0.
- The game may not be running when the Overlay starts, and `Client.txt` may not exist yet. The Overlay waits silently and re-runs the locator every few seconds.

## Persistence

`%APPDATA%\ExilesFriend\`:
- `config.json`, user-editable, re-read while running (no restart needed):
  - `clientLogPath`: Client Log path override, e.g. `"E:\\Games\\Path of Exile 2\\logs\\Client.txt"`.
  - `moveHotkey`: the modifiers that make the Overlay draggable while held, a `+`-joined list of `Ctrl`, `Shift`, `Alt` (case-insensitive), e.g. `"Ctrl+Alt"`. Default `"Ctrl+Shift"`; an invalid value means the default (and does not discard the other keys).
- `state.json`, written by the app: known Characters (name, class, level, last seen), Active Character, Overlay position, last read log offset and size.
  - `state`: `characters` (each `name`, `class`, `level`, `lastSeen`), `activeCharacter`, `currentArea`.
  - "Last seen" is the timestamp of the latest level-up line naming the Character, taken from the log line (local time, `YYYY-MM-DDTHH:MM:SS`).
  - `log`: `path`, `offset`, `size`. The stored offset is the start of the first line not yet applied, together with the Client Log path it belongs to.
  - `overlayPosition`: `x`, `y` of the Overlay window's top-left corner in physical screen pixels; absent until the Overlay is first moved. Saved once a drag has settled (no move for ~0.6 s), not on every move. At startup the window is created there directly; if the start of the badge would not be on any current monitor, the default position is used. A malformed value means the default position, not an empty state.
  - Written atomically (temp file + rename), by a single writer function (so concurrent writers never interleave): when the Client Log changed the state, at most about once per second, once when the startup catch-up completes, right after a tray action (Active Character, Set level), when the Overlay position settles, and once on Quit.
- A missing or malformed `config.json` means defaults; the app never creates it (Open config folder creates the folder only). *(Superseded by spec 0002: the Settings window creates and updates it, keeping hand-written keys.)* A missing or malformed `state.json` means an empty state.

## Architecture guidance

- **Rust core**, with no UI dependencies and fully unit-tested:
  - log line parser
  - XP math
  - Recommended Level lookup
  - state reducer (`(state, logEvent) → state`)
  - Client Log locator and tailer
- **Web UI** (HTML/CSS/TS, framework optional and kept minimal): renders a view model pushed from the core. It must run standalone in a normal browser with mocked view-model states so an agent can screenshot-test every colour state without the game.
- **Platform glue**: foreground-window check (`GetForegroundWindow` → process `PathOfExile*.exe`, ~250 ms poll), Ctrl+Shift detection (`GetAsyncKeyState`), click-through toggling, tray.

## Acceptance criteria

1. All reference values above pass as unit tests. The parser has tests for every example line, including `(null)`/`(unknown)` and party-member level-ups.
2. Entering an Area in PoE2 updates the badge within 1 second.
3. Levelling up updates the badge within 1 second.
4. Towns and hideouts show the neutral state.
5. The badge is hidden when PoE2 is not in the foreground and reappears when it is.
6. Clicks on the badge reach the game. With Ctrl+Shift held, the badge can be dragged, and its position survives a restart.
7. After a restart mid-session, the badge shows the current Area and the last known level without waiting for a new event.
8. The tray menu can switch the Active Character and override the level.
9. Idle resource use stays below ~1 % CPU. The app's own process stays below ~80 MB RAM; the WebView2 child processes that Tauri needs add roughly 150 MB of private memory, which the owner accepted as a known cost of ADR 0001 (measured on 2026-12-04: 31 MB own process, about 145 MB WebView2).

## Suggested order

1. **Spike**: Tauri 2 transparent, click-through, always-on-top window shown above PoE2 in windowed fullscreen. This is the riskiest part; verify it first.
2. Rust core: parser, XP math, reducer, with tests.
3. Locator and tailer, plus persistence.
4. Web UI with mock states.
5. Platform glue: foreground, drag, tray.

## Out of scope (backlog)

- Hover-to-reveal: faint by default, fully visible on hover.
- Standalone (GGG launcher) install detection; non-English clients.
- Verifying the formula above level 65; level 95+ penalty; endgame and map specifics.
- Installer, auto-update, public release.
- PoE1.
