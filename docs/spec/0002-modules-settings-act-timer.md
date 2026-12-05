# Spec 0002: Modules, Settings and Act Timer

Status: implemented (decisions taken during implementation are recorded in place and listed under "Implementation notes" at the end)
Context: read [GLOSSARY.md](../../GLOSSARY.md), [ADR 0001](../adr/0001-tauri-for-the-overlay.md), [ADR 0002](../adr/0002-client-log-is-the-only-game-data-source.md), [ADR 0003](../adr/0003-act-timer-is-derived-from-client-log-timestamps.md) and [spec 0001](0001-xp-penalty-overlay.md) first. This spec builds on the code of spec 0001 and changes it where it says so. Use glossary terms in code, UI and commits.

## Goal

The Overlay becomes a set of Modules the user can switch on and off in one Settings window. Next to the existing XP Penalty Module, a new Act Timer Module shows, in a second compact badge (its own window, placed independently), how much Game Time the Current Run has spent in the current Act and in total. Act Times are recorded per Character and listed in Settings, so the user can compare campaign Runs later.

Scope as in spec 0001: PoE2 only, Windows only, Steam install, English client, personal use. ADR 0002 stays in force: the Client Log is the only game data source; nothing is read from game memory and no input is sent to the game.

## User-visible behaviour

### Modules

- Two Modules exist: **XP Penalty** (the badge of spec 0001) and **Act Timer** (new). Each can be switched on and off in Settings and has its own settings there.
- A Module that is off shows nothing in the Overlay and, for the Act Timer, has no tray items and no active hotkeys. Its data keeps being derived from the Client Log while it is off (Characters and levels, Runs and Act Times), so switching it on later shows correct values immediately.
- Defaults for a new install: both Modules on.

### The Overlay rows

The Overlay shows one badge per enabled Module, each in its own small window that the user places independently (see Window behaviour). By default the Act Timer window sits directly below the XP Penalty window, so the two badges look like the stacked rows of earlier builds. A disabled Module has no window at all; the other Module's window stays where it is. Both Modules off means no Overlay window exists.

The XP Penalty row is exactly the badge of spec 0001.

The Act Timer row uses the same badge style (dark translucent background, rounded, accent border and dot, 13 px text) and stays compact. Examples:

```
Act 2 · 0:47:12 · Run 2:05:40
Act 2 · 0:47:12 · Run 2:05:40 · Paused
Act 4 · 1:02:33 · Run 7:12:05 · Done
Starts in next Area
No Run yet
```

| Timer status | Row text | Accent and dot |
|---|---|---|
| Running | `Act <n> · <Act Time> · Run <Run Time>`; the times tick once per second | green |
| Paused by the user | same as Running, plus a last segment `Paused` | yellow; times muted |
| Paused automatically (character select, game closed or crashed) | same as Running, nothing added | neutral (grey); times static |
| Finished | `Act <last Act> · <its Act Time> · Run <Run Time> · Done` | neutral; `Done` in the normal text colour |
| Ready (after Reset or Start Run, waiting for the next Area) | `Starts in next Area` | neutral, muted text |
| No Run | `No Run yet` | neutral, muted text |
| Hotkey hold in progress (Reset or Finish) | `Hold to reset` or `Hold to finish` replaces the row text; a 2 px bar along the row's bottom edge shows the hold progress: it appears at 150 ms already 15 % full and fills to 100 % at 1000 ms | red for reset, yellow for finish |

- Time format `H:MM:SS`, hours unbounded and not padded (`0:47:12`, `12:03:44`, `123:00:00`). Values are rounded down to whole seconds. Use tabular figures (`font-variant-numeric: tabular-nums`) so a ticking row does not change width.
- `Act <n>` always names the highest Act the Run has reached (see Splits), even while the Character is in a lower Act, a town or a hideout.
- The XP Penalty row's labels are unchanged; the Act Timer row has no Character name (Settings shows it).

### Window behaviour (changes to spec 0001)

*Changed after the first implementation (owner request: move the badges independently).*

*Extended by [spec 0003](0003-module-grouping.md):* everything in this section describes the Overlay with grouping off (the default). With `layout.grouped` on, all enabled Modules share one Group window with its own saved position (`overlayPositions.group`), the Module windows do not exist, and their positions stay stored untouched until grouping is switched off. The view model contract below gains the Group window's payload; a Module window's contract is unchanged.

- **One window per Module.** Each enabled Module has its own Overlay window (labels `xp-penalty` and `act-timer`, titles `Exiles Friend: XP Penalty` / `Exiles Friend: Act Timer`) containing only its badge. Every Module window is 560 × 42 logical pixels: the badge (at most 30 px tall) with a 6 px margin all round. Sizes are logical, so they scale with the monitor's DPI (840 × 63 physical at 150 %).
- **Overlay properties, per window.** Transparent, borderless, always on top, not in the taskbar, click-through, non-activating (`WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`; the windows are created non-focusable and the 50 ms loop re-applies both bits whenever the window library rewrites the extended style, e.g. when click-through is toggled), never takes focus from the game. Visibility is CSS opacity via `overlay-visible` events, never `show()`/`hide()`: every Module window is visible exactly while PoE2 or the app itself is the foreground window (spec 0001 rule plus decision 12), or while the move hotkey is held after editing started.
- **Moving.** While the move hotkey (`moveHotkey`, default Ctrl+Shift) is held, every Module window shows the edit outline and stops being click-through, and each can be dragged on its own. On release all become click-through again.
- **Positions.** Each Module window's top-left corner is saved separately in `state.json` (`overlayPositions`, see Persistence), once its drag has settled (no move for ~0.6 s), through the single state writer. Moving one window changes only that Module's position. At startup each window is created directly at its saved position with spec 0001's rules (the monitor showing the start of the badge, clamped to that monitor; off every monitor means the Module's default). `BADGE_ANCHOR` in `persist.rs` points into each window's badge.
- **Defaults.** XP Penalty window at (40, 40) logical pixels on the primary monitor; Act Timer window one row pitch (36 logical px) lower, at (40, 76), where its row used to be. Adjacent windows at that distance overlap only in their transparent 6 px margins.
- **Migration.** When `state.json` has no `overlayPositions` but the old single-window `overlayPosition`, that position becomes the XP Penalty window's, and the Act Timer window goes 36 logical pixels lower (scaled with the monitor that shows the XP Penalty badge: +54 physical px at 150 %), exactly where its row was. Both positions are written with the next save, and `overlayPosition` is no longer written. So nothing jumps on the first start after the update, and the Act Timer does not follow later XP Penalty moves.
- **Switching a Module off and on.** Off: its window is destroyed (no window, nothing that could intercept clicks or show the edit outline). On: the window is created again at its saved position, non-focusable and shown without activation, exactly like at startup. *Decided:* closing instead of hiding, because each Module window costs a WebView2 renderer process (about 22 MB private memory measured), creating uses the same, already verified non-activating path as startup, and a destroyed window cannot intercept clicks or appear during the move hotkey. Closing the last window (both Modules off, Settings closed) does not end the app; only Quit does.

### Settings window

Replaces the Set level window of spec 0001 (`set-level.html/.js/.css`, its commands and its capability are removed). Opened from the tray item **Settings…**; if already open it is focused. It may take focus; the Overlay never does. It is a normal decorated window, 480 × 760 logical pixels (640 left the History only about one Run tall), resizable vertically down to 360, dark like the badge (reuse the colours of `set-level.css`), always on top like the old Set level window. Escape closes it. All changes apply immediately (no Save button for the whole window).

Content, top to bottom:

1. A disabled hint line when the Client Log is not found (same text as the tray hint), and an error line when `config.json` is malformed (see Persistence).
2. **XP Penalty** section
   - On/off switch.
   - **Active Character**: a dropdown of all known Characters, most recently seen first, as `Name (Class, level N)`; selecting one makes it the Active Character (same effect as the tray submenu). Empty state: `No Characters known yet (level up once)`.
   - **Character Level**: number field 1–100 with a **Set** button; overrides the Active Character's Character Level (what Set level did, same validation and messages). Disabled without an Active Character.
3. **Act Timer** section
   - On/off switch.
   - **Current Run** block: Character (`Name (Class)`, or `New Character` while the Run is not yet bound), the live row text as in the Overlay, and a small table of the Run's Act Times (`Act 1 0:59:30`, `Act 2 0:48:00`, …, `Run 1:47:30`), the current Act ticking while running. A **Belongs to** dropdown (known Characters) reassigns the Current Run to another Character (see Manual actions). Shown as `No Run yet` when there is none.
   - Buttons: **Pause** / **Resume**; **Reset Run** (or **Start Run** when the Active Character has no Run); **Finish Run** / **Undo Finish**. Reset and Delete ask inline for a second click (`Reset Run` turns into `Really reset? Click again`, reverting after 4 seconds). Buttons that do not apply are disabled (rules in Manual actions).
   - **Hotkeys**: three text fields, Pause/Resume, Reset (hold 1 s), Finish (hold 1 s), showing the configured hotkeys, e.g. `Ctrl+Shift+P`. Editing one and pressing Enter or leaving the field validates and saves it to `config.json`; an invalid or duplicate value shows an error under the field and is not saved; an empty field disables that hotkey.
4. **History** (its own panel below the Act Timer section, so it can take the remaining height): all Runs, newest first: Character and class (or `New Character`), start date (`2026-12-03 10:00`), status (`current`, `unfinished`, `finished`), Act Times per Act and the Run Time. Each row that is not the Current Run has **Finish** (unfinished Runs only) and **Delete**. One button **Delete unfinished Runs** removes every unfinished Run except the Current Run (with the inline second click). The list scrolls; the rest of the window does not.

A Module's settings remain visible and editable while the Module is off.

### Tray icon (replaces the menu of spec 0001)

```
[Client Log not found: set clientLogPath in config.json]   (disabled, only when not found)
Active Character ▸        (as in spec 0001)
Settings…
───────────────
Pause timer (Ctrl+Shift+P)  |  Resume timer (Ctrl+Shift+P)
Reset Run ▸  Confirm reset          |  Start Run
Finish Run (Ctrl+Shift+F)   |  Undo Finish
───────────────
Open config folder
Quit
```

- The middle block exists only while the Act Timer Module is on. A hotkey is shown in the label only when it is configured.
- **Reset Run** is a submenu whose single item **Confirm reset** performs the reset (a cheap confirmation against misclicks). **Start Run** (shown instead when the Active Character has no Run) acts directly.
- Items that do not apply are disabled (same rules as the Settings buttons).
- **Set level…** is gone; its function lives in Settings.
- The menu is rebuilt when what it shows changes, as in spec 0001 (`MenuModel` gains the timer fields it displays).

### Hotkeys

- Configurable in `config.json` and in Settings: pause/resume (default `Ctrl+Shift+P`, acts on press), reset (default `Ctrl+Shift+R`, must be held 1 second), finish (default `Ctrl+Shift+F`, must be held 1 second).
- Hotkeys are only observed by polling (`GetAsyncKeyState`, every 50 ms), exactly like the move hotkey. Nothing is registered globally, nothing is sent to the game, and the keys still reach the game.
- They are active only while the Act Timer Module is on and the PoE2 game window is the foreground window (not the Overlay, not the Settings window, so typing in Settings or in another app never triggers them).
- A hotkey matches when its key and exactly its modifiers are down (an extra Ctrl, Shift or Alt means no match). A press is the transition from "not matching" in one poll to "matching" in the next; taps shorter than one poll may be missed.
- Hold (reset, finish): after 150 ms of continuous matching the Overlay shows the hold feedback; at 1000 ms the action fires once; releasing earlier cancels silently. The hotkey must be released before it can fire again.
- Overlap with the move hotkey is allowed: holding Ctrl+Shift+R also makes the Overlay draggable while held, which is harmless.

## Domain rules

### Acts and Areas

- An Area belongs to **Act n** when its Area ID matches `^G(\d+)_` with n ≥ 1 (e.g. `G1_1`, `G2_10_2`, `G3_town`, `G10_4`). This is generic: Acts 5 and later are handled when they appear.
- Every other Area ID belongs to no Act: `Abyss_Hub`, `Abyss_Intro`, `Sanctum_1_Foyer_1`, `HideoutArcaneIsle`, `ExpeditionSubArea_*`, and any not yet observed prefix (interludes, endgame maps, a possible second difficulty). Such Areas never Split; Game Time spent there counts towards the Run's current Act.
- Trial Areas keep their Act's prefix and are also entered from later Acts (`G3_10`, `G3_10_Airlock` from `G4_town`; `G2_13` is the Trial of the Sekhemas). Entering a lower Act never Splits.

### Game Time and the clock

Game Time counts while the game client is open and the player is in game, including towns, hideouts, loading screens, alt-tab and AFK. It does not count while the client is closed, while at login or character select, or while the user paused the timer.

The reducer tracks a **presence** from the Client Log:

| Line | Presence afterwards |
|---|---|
| `***** LOG FILE OPENING *****` (client start) | first applies the crash rule below, then `lobby` |
| `Async connecting to <host>:<port>` (login server, at client start and after logging out to character select) | `lobby` |
| `Generating level N area "<ID>" with seed S` (entering any instance) | `inGame` |
| `Closing game gracefully` | `closed` |

Game Time runs exactly while presence is `inGame`, no manual pause is active, and there is a Current Run that is not waiting after a Reset (see Current Run). `[WINDOW] Lost focus` / `Gained focus`, AFK lines, `[LOADING SCREEN]`, `Got Instance Details`, `Client-Safe Instance ID` and `Connected to` lines do not change presence and are ignored.

**Crash rule.** A crashed client writes no closing line; the log just stops. When `LOG FILE OPENING` arrives while presence is `inGame`, the previous Client Session ended at its last line: any running time is closed at the timestamp of the last Client Log line before the `LOG FILE OPENING` line (`lastLineAt`), not at the new line's time.

**Game process check (live display only).** Platform glue checks every 2 seconds whether a process named `PathOfExile*.exe` (case-insensitive prefix `pathofexile`, as the foreground check) exists. This reads no game memory and is allowed under ADR 0002. If the reducer says Game Time is running but no such process exists, the Overlay and Settings show the timer paused (reason `gameClosed`) at the value it had at `lastLineAt`. This never changes the reducer state: the next `LOG FILE OPENING` applies the crash rule with the same `lastLineAt`, so the live display and a later replay agree. If the game hangs before crashing, the display keeps running until the process disappears and then drops back to the `lastLineAt` value; the hang is not counted.

### Time arithmetic

Every reducer input carries a **time point**: the line's local wall-clock time (`YYYY/MM/DD HH:MM:SS`, seconds) and, when present, its `<ticks>` value (milliseconds of OS uptime, the same clock as `GetTickCount64`, about 15.6 ms granularity, unchanged across client restarts, reset only by a reboot). `LOG FILE OPENING` lines have no ticks.

`elapsed(a, b)`, the duration from time point a to a later input b:
- if both have ticks and `b.ticks ≥ a.ticks`: `b.ticks − a.ticks` milliseconds;
- otherwise: `max(0, b.wall − a.wall)` seconds, as milliseconds. A negative tick delta is never trusted.

Running time is accumulated in whole milliseconds per Act. Because every running interval starts and ends inside one Client Session (the crash rule and the `lobby`/`closed` transitions close it), the tick branch applies in practice, which makes Act Times immune to wall-clock changes (DST, manual clock changes, NTP jumps) during play. Wall-clock arithmetic needs no time zone: treat the local time as a naive date-time (a days-from-civil function is enough; no new crate is required).

User actions (below) are stamped by the Overlay with the local wall clock and `GetTickCount64()` at the moment of the action. This assumes the log's ticks are `GetTickCount64`; suggested-order step 1 verifies it. If the check fails, user actions and "now" carry no ticks and their intervals use the wall clock (±1 s per interval).

The display's "now" is a time point taken the same way when the view model is built.

### Run start detection

A new Character's campaign start is recognised in two steps, both required:

1. `Generating level 1 area "G1_1" with seed S`, where S is not in the reducer's set of seen `G1_1` seeds. This makes a **start candidate** at that line's time point. Every `G1_1` seed is added to the seen set, start or not.
2. The NPC line `Wounded Man: By the First Ones! You're alive!` arrives while the candidate exists. In the owner's log it follows 10 to 20 seconds after the area line.
3. The candidate is dropped, without a Run, by the next `Generating level` line, `Async connecting to`, `LOG FILE OPENING` or `Closing game gracefully` before the NPC line.

On confirmation (step 2) a new Run is created, **retroactively from the candidate's time point**: the Run's id is `<candidate wall time>#<seed>` (e.g. `2026-12-03T10:00:30#111`), its first Act is Act 1, its Character is unknown (an **unbound** Run), and it becomes the Current Run. Any running time of the previous Current Run is cut at the candidate's time point (the few seconds between area line and NPC line belong to the new Run). A Run start also clears a manual pause: a fresh start is explicit intent.

On the owner's log (36 `G1_1` level-1 generations) this yields 32 starts; 3 of the other 4 are revisits with a seen seed (death, re-entry), and 1 is a new seed without the NPC line, which this rule deliberately does not count (see Edge cases).

Only one unbound Run exists at a time: a new start while one is still unbound discards the older unbound Run (it never got a name, so it never enters the history).

### Binding a Run to its Character

The Character's name is unknown at the start; the first level-up line names it about a minute later (`: <Name> (<Class>) is now level 2`). Party members' level-ups look the same. An unbound Run is **bound** to the Character named in the first level-up line that satisfies all of:

- the level is exactly 2;
- the current Area belongs to Act 1;
- the unbound Run's Run Time is at most 30 minutes.

On binding: the Run's Character and class are set, the Character becomes the **Active Character** (the one exception to spec 0001's "only through the tray menu" rule), and the Run stays the Current Run. A level-2 line whose name is already known (a deleted Character's name reused) still binds; the Character's stored level and class are overwritten by the usual level-up rule.

Level-ups that do not bind follow spec 0001 unchanged: they update the named Character's level and never switch the Active Character. Party members' level-ups therefore never switch it, except in the residual case below.

Residual risk: when a party member's level-2 line arrives in Act 1 before the user's own (e.g. two friends starting new Characters together), the Run is bound to the party member, who also becomes the Active Character. The user fixes it with **Belongs to** in Settings. A Run that was never bound (the window passed) stays `New Character` until the user assigns it.

### Active Character (changes to spec 0001)

- New exception: binding a Run makes its Character the Active Character (above).
- `reduce_batch`: the "most recent level-up becomes Active when none was set before the batch" rule applies only if no binding happened in the batch; otherwise the latest binding stands.
- Selecting the Active Character (tray or Settings) is a user action recorded for the timer (below), because it decides which Run receives Game Time.

### Current Run

Game Time is credited to the **Current Run**, determined after every input:

1. If an unbound Run exists and the user has not selected an Active Character since it started: the unbound Run.
2. Else, if a Reset or Start Run is waiting for the Active Character: no Run (status Ready; no Game Time is credited).
3. Else, the Active Character's most recently started Run, finished or not.
4. Else: no Run (status No Run).

A finished Current Run keeps accumulating in the background exactly like an unfinished one (so Undo Finish is exact), but everything displays and records its frozen finish values.

The Client Log cannot tell which of the user's Characters is being played. When the user plays a Character other than the Active Character, Game Time goes to the Active Character's Run. The user must select the right Active Character, ideally at character select (presence `lobby`, so nothing is misattributed). The Settings window and the README must say this.

### Splits

When an area line is entered while there is a Current Run and its Act n equals the Current Run's highest Act + 1, the Run **Splits** at that line's time point: the running Act's time is closed, Act n gets its own Act Time starting at 0, and Act n becomes the highest Act.

- n ≤ highest Act (travelling back, Trials, towns of earlier Acts): no Split.
- n > highest Act + 1: no Split. The campaign cannot skip an Act, so this almost always means the user is playing a different Character than the Active Character; time keeps going to the current Act. (Without this guard such a jump would permanently corrupt the wrong Run.)
- Splits happen even while manually paused (the Act changed; the time is just not counted).
- Act Time of Act n = Game Time from the Split into Act n until the Split into Act n+1, or until the Run is finished.

### Manual actions

All manual actions are **user events**: stored in the timer state with their time point and the Client Log offset at which they were applied, so a replay reproduces the same result. All of them go through the same reducer as log events.

| User event | Effect | Available when |
|---|---|---|
| `pause` | Manual pause on. Global (not per Run); survives restarts until resumed. | not paused |
| `resume` | Manual pause off. | paused |
| `reset {runId}` | Discards the Current Run (it never appears in the history) and makes the Active Character wait: status Ready. At the next area line of an Act Area, a new Run starts for that Character at that line's time point, its first Act being that Area's Act, id `<wall>#<seed>` of that line (`#0` when the line has no seed). Areas without an Act do not start it. *Decided:* the waiting start happens only while the waiting Character is the Active Character (Current Run rule 2 applies only then), and it does not clear a manual pause (unlike a detected Run start). | Current Run exists, is bound and unfinished |
| `reset {runId: null}` (Start Run) | Same waiting state for the Active Character, without discarding anything. Covers Characters whose start was not detected. | Active Character exists and has no Run; *decided:* not while the Current Run is unbound (rule 1 would hide the wait) and not while a wait for that Character already exists |
| `finish {runId}` | Freezes the Run: stores the finish time point and a snapshot of its Act Times (the running Act's time up to this moment). Displays `Done`. | Current Run exists, is bound and unfinished; from the history also for any unfinished non-current Run (its values do not change) |
| `undoFinish {runId}` | Removes the frozen snapshot; the Run continues as if never finished, including the Game Time accumulated in the meantime. | the Current Run is finished |
| `selectCharacter {name}` | Sets the Active Character (spec 0001 rule). Ends rule 1 of Current Run for the existing unbound Run (it can still be bound later by a level-2 line, which switches back to it). | name is a known Character |
| `assignRun {runId, name}` | Binds or rebinds the Run to the Character (class from the stored Character) and makes it the Active Character. *Decided:* a Reset/Start Run waiting for that Character is dropped (the Character now has a Run). | the Run is the Current Run; name is known |
| `deleteRun {runId}` | Removes the Run from the history. If it was the Current Run, rule 3 picks the Character's previous Run, if any. | any Run |

- *Decided:* a user event that is not available at the moment it is applied changes nothing and is not recorded in `userEvents` (so a replay never meets an unavailable action).
- Reset, Finish and their hotkeys do nothing while the Current Run is unbound (`New Character`); Assign it first or wait for level 2.
- A finished Run cannot be reset; history is protected. Delete it instead.
- A Reset waiting for a Character is dropped when that Character gets a new Run by start detection; otherwise it waits indefinitely, also across restarts.
- Pausing has no other side effects: Splits and Run starts still happen while paused (a Run start clears the pause, see Run start detection).

### Accrual algorithm (for the implementer)

Keep `openSince: Option<TimePoint>`, set exactly while Game Time runs. For every input with time point t:

1. Remember the Current Run, its highest Act and whether Game Time runs before the input.
2. Apply the input (presence change, candidate, start, binding, Split, user event, …).
3. If the Current Run, its highest Act or the running flag changed: if `openSince` is set, add `elapsed(openSince, close point)` to the previous Current Run's previous highest Act; then set `openSince` to the open point if Game Time now runs, else clear it.

The close and open points are t, except: the crash rule closes at `lastLineAt`; a Run start closes the previous Run and opens the new one at the candidate's time point. A finish snapshot is the Run's Act Times plus `elapsed(openSince, t)` for the running Act. The display value at "now" is the same computation with t = now, without changing the state.

### Replay, persistence of the timer and determinism

- The timer state is part of `state.json` and is updated incrementally like the rest of the state: after a restart, reading continues at the stored offset, so an Overlay started mid-Run, or not running during whole sessions, catches up from the log.
- **Rebuild**: when `state.json` has no `timer` block, or its `schemaVersion` differs from the current one, the timer is rebuilt once by replaying the Client Log from offset 0 up to the stored `log.offset` (the point the rest of the state has reached) into a fresh state, re-applying stored user events at their `logOffset`. The replayed state's `timer` replaces the stored one; Characters, the Active Character, the current Area and levels keep their stored values. Normal tailing then continues from the stored offset. Without a stored offset the normal catch-up from 0 builds everything at once. The owner's 3.5 MB log replays in well under 100 ms; it runs on the reader thread before the first view model push.
- `runs` entries are the long-lived record and must stay readable by later schema versions (add fields only, with defaults). On a schema-version rebuild, stored Runs whose id the replay does not reproduce (their lines were deleted with `Client.txt`) are kept as stored; reproduced ones are replaced by the replay's version. User events whose `logOffset` lies beyond the replayed range, or whose Client Log no longer is the same file (different path or `openedAt`, see Persistence), are applied after the replay in their stored order. *Decided:* during the replay a user event is applied right before the first line whose start offset is at or past its `logOffset`; events not reached that way (also ones stored out of offset order) follow after the replay. When the rebuild is triggered while the stored offset is 0, the replay is skipped, but stored Runs are still kept. After loading `state.json` and after a rebuild, `openSince` is made consistent with whether Game Time runs (set to `lastLineAt` if it should run, cleared otherwise), because the kept Characters may differ from the replay's.
- **Restart guard**: when the tailer restarts at offset 0 because the file shrank, the timer ignores lines that are older than `lastLineAt` by both clocks (wall ≤ `lastLineAt.wall` and, if both have ticks, ticks ≤ `lastLineAt.ticks`) until the first newer line; the XP Penalty state handles the restart as in spec 0001. *Decided:* the guard is a field of the timer state (`restartGuard`, bool, saved in `state.json`) so it survives a restart of the Overlay in the middle of skipping.
- **Determinism**: the reducer is pure. Feeding the same lines and user events in one batch or one by one, with the state serialised to JSON and read back between any two inputs, gives the same state. User actions are applied in the reader thread right after it has read all lines present in the Client Log at that moment, and recorded with that offset; a replay applies them at the same offset.

### Edge cases

| Case | Resolution |
|---|---|
| Overlay started mid-Run (game running) | Catch-up from the stored offset applies all lines since; Game Time runs from the last presence change found in the log, not from the Overlay's start. |
| Overlay not running for whole sessions | Same catch-up; those sessions are counted from the log. |
| Run begun before the Overlay ever ran this version | Rebuild from offset 0 reconstructs every Run in the log (the owner's log gives 32 starts; 2 of them never got a level-2 line and were discarded as unbound by the next start, so 30 Runs remain, all bound). Old Runs remain `unfinished` because no finish exists for them; the user finishes or deletes them in Settings (Delete unfinished Runs). The most recent Run is current if its Character is the Active Character. |
| New seed in `G1_1` without the NPC line (1 of 36 in the owner's log) | No Run. If it really was a new Character, the user selects it after its first level-up and uses Start Run; timing then starts at the next Act Area entry (the minutes before are lost). |
| `G1_1` revisit with a seen seed (death, re-entry) | No Run; time continues for the Current Run. |
| New Character created while another Run is unfinished | The new Run becomes current at its start; the old Run's running time is cut at the new start and the old Run stays unfinished, untouched. Its Character can be selected again later to continue it. |
| Switching between two Characters with unfinished Runs | The log cannot tell. The user selects the Active Character (tray or Settings), best at character select. Time between entering the game and the selection goes to the previously Active Character's Run. The Split guard prevents a wrong Split when the other Character is more than one Act ahead; one Act ahead still Splits the wrong Run (documented risk; Delete or Reset is the remedy). |
| Party member's level-up right after a new start | Binding needs level exactly 2, an Act 1 Area and ≤ 30 min Run Time; other level-ups never bind. Residual risk and fix: see Binding. |
| Party member's level-up at any other time | Updates that Character's level only (spec 0001). |
| Entering a party member's instance in a later Act | Splits if it is exactly the next Act (indistinguishable from progress); otherwise no Split. Known limitation. |
| Game crash | Crash rule: running time ends at the last line before the next `LOG FILE OPENING`; the live display pauses as soon as the process is gone. AFK time between the last line and the crash is lost. |
| Game hangs, then crashes | Counted until the last line written; the display drops back when the process disappears. |
| Overlay crash or kill | `state.json` is at most about 1 s old; the lines after the stored offset are re-read and the same result follows (the stored offset and timer state are saved together). |
| Client Log truncated or rotated while running | Tailer restarts at 0 (spec 0001); restart guard skips old lines; Runs and history are in `state.json` and survive. |
| `Client.txt` deleted while the game was closed and regrown past the stored offset before the Overlay starts | Detected by `log.openedAt` (first line's timestamp differs), read from 0 (new in this spec, see Persistence). |
| System clock changed, DST switch | Intervals inside a Client Session use ticks and are unaffected. Ordering across sessions and the restart guard use the wall clock with a ticks cross-check. |
| Reboot | Ticks restart low; never compared across sessions because sessions close running time. A negative tick delta falls back to the wall clock. |
| Act 5+, interludes, endgame, second difficulty | `G<n>_` Areas Split generically; other prefixes never Split and count towards the last Act until the user finishes the Run. The user should press Finish when the campaign is done; until then endgame play inflates the last Act Time. |
| Character deleted in game | Its Runs stay in the history until deleted in Settings. |
| Two Runs for the same Character name (name reused) | Both exist; rule 3 picks the most recently started. |
| Manual pause, then the game is closed and restarted | Still paused after restart until Resume (or a new Run start). |
| Act Timer switched off | Its window, tray items and hotkeys disappear; the reducer keeps running; switching it on brings the window back at its saved position with current values. |

### Reducer test cases

Conventions: dates are 2026-12-03 unless stated; ticks advance exactly with the wall clock within a Client Session (tests may choose any base). Inputs: `OPEN` (`LOG FILE OPENING`), `LOGIN` (`Async connecting to`), `AREA <id> <seed>` (area line; level irrelevant), `GREET` (NPC line), `LVL <Name> <Class> <n>`, `CLOSE` (`Closing game gracefully`), `LINE` (any other line, only updates `lastLineAt`), user events `PAUSE`, `RESUME`, `RESET`, `START`, `FINISH`, `UNDO`, `SELECT <Name>`, `ASSIGN <Name>`. `now t` evaluates the display at t with the game process present unless stated. Times below are `H:MM:SS` or `MM:SS`.

These must be unit tests of the reducer (plus parser tests for every line form).

1. **Fresh start, binding and Split**
   `10:00:00 OPEN`, `10:00:05 LOGIN`, `10:00:30 AREA G1_1 111`, `10:00:42 GREET`, `10:01:30 LVL Newbie Witch 2`, `10:40:00 AREA G1_town 1`, `11:00:00 AREA G2_1 222`, `now 11:30:00`.
   Expect: one Run, id `2026-12-03T10:00:30#111`, Character Newbie (Witch), Active Character Newbie; Act 1 = 59:30; Act 2 = 30:00 running; Run Time 1:29:30. At `now 10:00:40` (before GREET): status No Run. At `now 10:01:00`: unbound Run, Act 1 = 0:30, running.
2. **Character select and exit pause** (continues 1, Act 2 running since 11:00:00)
   `11:10:00 LOGIN`, `11:12:00 AREA G2_town 1`, `11:20:00 CLOSE`, then on 2026-12-04 `09:00:00 OPEN`, `09:00:10 LOGIN`, `09:01:00 AREA G2_2 333`, `now 09:31:00`.
   Expect: Act 2 = 10:00 + 8:00 + 30:00 = 48:00; Act 1 still 59:30; Run 1:47:30. At `now 11:11:00` (day 1): paused (`notInGame`), Act 2 = 10:00. At `now 11:25:00`: paused (`gameClosed`), Act 2 = 18:00.
3. **Crash** (continues 1, Act 2 running since 11:00:00)
   `11:20:00 LINE` (last line), `11:25:00 OPEN`, `11:25:10 LOGIN`, `11:26:00 AREA G2_town 1`, `now 11:30:00`.
   Expect: Act 2 = 20:00 + 4:00 = 24:00. Display at `now 11:22:00` with the process absent: paused (`gameClosed`), Act 2 = 20:00; with the process present: running, 22:00.
4. **Backtracking does not Split** (Run in Act 3 since 12:00:00)
   `12:30:00 AREA G2_town 1`, `12:35:00 AREA G2_13 444`, `12:40:00 AREA G3_town 1`, `now 12:50:00`.
   Expect: highest Act 3; Act 2 unchanged; Act 3 = 50:00.
5. **Trials and non-Act Areas** (Run in Act 4 since 14:00:00)
   `14:10:00 AREA G3_10 555`, `14:12:00 AREA G3_10_Airlock 556`, `14:20:00 AREA HideoutArcaneIsle 1`, `14:25:00 AREA Abyss_Hub 7`, `14:30:00 AREA Sanctum_1_Foyer_1 8`, `now 14:40:00`.
   Expect: no Split; Act 4 = 40:00; row shows `Act 4`.
6. **Seen-seed revisit** (after 1, at 10:05:00 in Act 1)
   `10:05:00 AREA G1_1 111`, `10:05:10 GREET`, `10:05:30 AREA G1_2 9`.
   Expect: still one Run (seed 111 seen); Act 1 keeps running.
7. **New seed without NPC line** (Run R in Act 2 running since 11:00:00)
   `11:30:00 AREA G1_1 777`, `11:31:00 AREA G1_2 778`, `now 11:40:00`.
   Expect: no new Run; 777 is now a seen seed; R's Act 2 = 40:00.
8. **Manual pause across character select** (Act 2 running since 11:00:00)
   `11:10:00 PAUSE`, `11:15:00 LOGIN`, `11:16:00 AREA G2_town 1`, `11:20:00 RESUME`, `now 11:30:00`.
   Expect: Act 2 = 10:00 + 10:00 = 20:00; at `now 11:18:00` status paused (`manual`).
9. **Reset** (Run R of Newbie: Act 1 = 59:30, Act 2 running since 11:00:00)
   `11:15:00 RESET`, `now 11:15:30`, `11:16:00 AREA G2_3 900`, `now 11:20:00`.
   Expect: at 11:15:30 status Ready, R no longer exists (not in history); new Run `2026-12-03T11:16:00#900` for Newbie, first Act 2, Act 2 = 4:00, Run 4:00, no Act 1 entry. Variant: after RESET, `11:16:00 AREA HideoutArcaneIsle 1` does not start it; `11:17:00 AREA G2_town 1` does (Act 2 from 11:17:00).
10. **Start Run** for a Character without a Run: `SELECT Oldie` (known, no Run), `START` at 15:00:00, `15:01:00 AREA G3_town 1`, `now 15:11:00`: new Run for Oldie, first Act 3 = 10:00.
11. **Finish and Undo Finish** (Acts 1–3 = 1:00:00 each, Act 4 running since 14:00:00)
    `15:00:00 FINISH`, `now 15:30:00`, `15:30:00 UNDO`, `now 15:40:00`.
    Expect: at 15:30:00 status finished, row `Act 4 · 1:00:00 · Run 4:00:00 · Done`, history finishedAt 15:00:00; at 15:40:00 running, Act 4 = 1:40:00, Run 4:40:00.
12. **New Character while another Run is unfinished** (Run A of Alpha, Act 3 running since 12:00:00)
    `12:50:00 LOGIN`, `12:51:00 AREA G1_1 1001`, `12:51:12 GREET`, `12:52:30 LVL Beta Ranger 2`, `13:00:00 AREA G1_2 1002`, `now 13:10:00`.
    Expect: A: Act 3 = 50:00 exactly (the 12 s between area line and GREET are cut retroactively), unfinished; new Run B `2026-12-03T12:51:00#1001` for Beta, Act 1 = 19:00; Active Character Beta.
13. **Party member level-ups around a start** (as 12 up to GREET)
    a) `12:51:40 LVL Friend Warrior 14`, `12:52:30 LVL Beta Ranger 2`: Friend stored at 14, not bound, Active unchanged until Beta binds the Run.
    b) `12:51:40 LVL Friend Warrior 2`: binds to Friend (residual risk); then `12:52:30 LVL Beta Ranger 2` binds nothing; `12:53:00 ASSIGN Beta`: Run belongs to Beta, Active Character Beta, Act Times unchanged.
    c) First level-2 line after 31 minutes of Run Time: not bound; Run stays `New Character`.
    d) `12:51:40 LVL Friend Warrior 2` while the current Area is `G2_1` (Act 2): not bound.
14. **Two unfinished Runs** (A of Alpha in Act 3, B of Beta in Act 1, Active Beta, at character select since 14:00:00)
    a) `14:00:30 SELECT Alpha`, `14:01:00 AREA G3_town 1`, `now 14:31:00`: A's Act 3 += 30:00; B unchanged.
    b) Without SELECT: `14:01:00 AREA G3_town 1`, `now 14:31:00`: no Split for B (3 > 1 + 1); B's Act 1 += 30:00 (misattributed, documented).
15. **Unbound Run replaced**: unbound Run P1 (no level-up), then a second confirmed start P2: P1 is discarded and never appears in the history.
16. **Run start clears manual pause**: `PAUSE`, then a confirmed start: the new Run runs from the candidate's time.
17. **Split guard**: Current Run highest Act 1; `AREA G3_town 1`: no Split, Act 1 keeps running; then `AREA G2_1 5`: Split into Act 2.
18. **Ticks versus wall clock**: segment opened at (11:00:00, ticks 5 000 000); `PAUSE` at (10:30:00, ticks 6 800 000) (clock set back one hour): Act time += 30:00. Segment opened at (11:00:00, ticks 5 000 000); next input at (11:10:00, ticks 100): += 10:00 (wall fallback).
19. **Restart guard**: after a tailer restart, lines with wall and ticks ≤ `lastLineAt` are ignored by the timer; the first newer line and everything after it are applied.
20. **Determinism**: inputs of cases 1, 2, 9, 11 and 12, applied in one batch, one by one, and one by one with a JSON round trip of the state between inputs, give identical states.
21. **Rebuild**: a file with the lines of cases 1 and 2 and a `state.json` without `timer` (but with an offset at the file's end) produce the same `runs` as case 2 after startup.

## Client Log

### New lines to parse

Shapes confirmed in the owner's Client Log (31 874 lines, 29 Client Sessions). Anonymised examples (names, hosts, addresses and seeds are invented):

```
2026/12/03 10:00:00 ***** LOG FILE OPENING *****
2026/12/03 10:00:05 5005000 4f3e4d2c [INFO Client 4242] Async connecting to login.example.net:20481
2026/12/03 10:00:05 5005031 4f3e4ba1 [INFO Client 4242] Connected to login.example.net in 31ms.
2026/12/03 10:00:29 5029000 2d8e64dd [DEBUG Client 4242] Got Instance Details from login server
2026/12/03 10:00:29 5029110 2caa235a [DEBUG Client 4242] Client-Safe Instance ID = 123456789
2026/12/03 10:00:30 5030000 2caa22f9 [DEBUG Client 4242] Generating level 1 area "G1_1" with seed 111
2026/12/03 10:00:30 5030060 7fbd1225 [INFO Client 4242] [SCENE] Set Source [(null)]
2026/12/03 10:00:30 5030060 7fbd1225 [INFO Client 4242] [SCENE] Set Source [The Riverbank]
2026/12/03 10:00:32 5032100 4cba6a94 [INFO Client 4242] [LOADING SCREEN] (The Riverbank) Duration = 1.9 seconds
2026/12/03 10:00:42 5042000 3ef23348 [INFO Client 4242] Wounded Man: By the First Ones! You're alive!
2026/12/03 10:01:30 5090000 3ef23348 [INFO Client 4242] : Newbie (Witch) is now level 2
2026/12/03 10:39:57 7397000 7fbd1225 [INFO Client 4242] [SCENE] Set Source [Act 1]
2026/12/03 10:45:10 7710000 528852df [INFO Client 4242] [WINDOW] Lost focus
2026/12/03 11:20:00 9800000 a1e41499 [INFO Client 4242] Closing game gracefully
```

Parser changes (`core/parser.rs`):

- `LOG FILE OPENING`: the line is `YYYY/MM/DD HH:MM:SS ***** LOG FILE OPENING *****` with no ticks, hash or `[... Client ...]` tag; match it separately (timestamp prefix, then exactly that text) → `ClientStarted`.
- `Async connecting to ` at the start of the message → `LoginConnecting` (host not stored).
- Message exactly `Closing game gracefully` → `GameClosing`.
- Message exactly `Wounded Man: By the First Ones! You're alive!` → `NewCharacterGreeting`.
- `AreaGenerated` gains the seed (`with seed (\d+)`, `u64`; absent or malformed seed means the line still yields the Area, with no seed, and cannot start a Run).
- **Fix**: `[SCENE] Set Source [Act <digits>]` marks the world map / waypoint UI, not an Area; it must not become the Area Name (today it would show `Act 1` in the badge while the world map is open). Ignore it like `(null)` and `(unknown)`. It is never used for Splits.
- Every match is anchored at the start of the message (after the `[LEVEL Client <pid>] ` prefix), never a substring search, so chat lines (`#Name: ...`, `@From Name: ...`, local chat `Name: ...`) cannot trigger any of these events. (A player cannot be named `Wounded Man`: names have no spaces.)
- New `parse_time_point(line)`: the wall time (as `parse_timestamp` today) plus the ticks field when the line has the full prefix shape; `None` ticks otherwise.
- Still ignored: `Connected to`, `Got Instance Details`, `Client-Safe Instance ID`, `[LOADING SCREEN]`, `[WINDOW] ...`, AFK lines, `: You have played for ...` (`/played` output, see backlog) and all chat.

The reader computes the time point of every line (cheap), keeps the previous line's time point, and feeds the reducer a `lastLineAt` update for the line before each `ClientStarted` and for the last line of each poll. `lastLineAt` changes alone do not mark the state dirty (it is saved with the next save; the offset stored with it keeps both consistent).

## Persistence

### `config.json` (now also written by the app)

Settings that are preferences live in `config.json`, the one file the user already knows; it stays hand-editable and is re-read while running (every 5 s, as `moveHotkey` today, plus immediately after the Settings window wrote it). This supersedes spec 0001's "the app never creates it": the Settings window creates it on its first change.

```json
{
  "clientLogPath": "E:\\Games\\Path of Exile 2\\logs\\Client.txt",
  "moveHotkey": "Ctrl+Shift",
  "modules": {
    "xpPenalty": { "enabled": true },
    "actTimer": {
      "enabled": true,
      "pauseHotkey": "Ctrl+Shift+P",
      "resetHotkey": "Ctrl+Shift+R",
      "finishHotkey": "Ctrl+Shift+F"
    }
  }
}
```

| Key | Meaning | Default |
|---|---|---|
| `modules.xpPenalty.enabled` | Show the XP Penalty row. | `true` |
| `modules.actTimer.enabled` | Show the Act Timer row, its tray items and enable its hotkeys. | `true` |
| `modules.actTimer.pauseHotkey` | Pause/resume on press. | `"Ctrl+Shift+P"` |
| `modules.actTimer.resetHotkey` | Reset Run (or Start Run) when held 1 s. | `"Ctrl+Shift+R"` |
| `modules.actTimer.finishHotkey` | Finish Run when held 1 s. | `"Ctrl+Shift+F"` |

- Hotkey format: a `+`-joined list of one or more modifiers (`Ctrl`, `Shift`, `Alt`) and exactly one key (`A`–`Z`, `0`–`9`, `F1`–`F24`), case-insensitive, whitespace around parts ignored, e.g. `"ctrl + alt + f9"`. An empty string disables the hotkey. Any other value means the default (logged, and the other keys are kept), as for `moveHotkey`. If two actions end up with the same hotkey, the first in the order pause, reset, finish keeps it and the others are disabled. The Settings window refuses invalid and duplicate values instead of saving them.
- Every key is lenient on its own: a wrong type or value means that key's default, never an empty config.
- **Writing** (Settings window only): read `config.json` fresh as a JSON value (missing file = `{}`; a UTF-8 BOM is tolerated), change only the keys being set, keep all other keys and their order (enable `serde_json`'s `preserve_order` feature), write pretty-printed with 2-space indentation atomically (temp file + rename, like `state.json`), then reload the config. If the existing file is malformed JSON, do not write: the Settings window shows `config.json is not valid JSON. Fix or delete it to change settings here.` and disables the Module switches and hotkey fields.
- `clientLogPath` and `moveHotkey` are not editable in Settings (backlog); they remain hand-edited.

### `state.json`

Unchanged keys stay as in spec 0001; the Active Character and Character Level override stay here (they are state, not preferences). New:

- `overlayPositions` (replaces spec 0001's `overlayPosition`): the top-left corner of each Module window in physical screen pixels, keyed by Module. A Module that was never moved (and not migrated) has no entry and uses its default. Each entry is lenient on its own (a malformed entry means that Module's default; a malformed block means all defaults, never an empty state). `overlayPosition` is still read once for the migration (Window behaviour) and never written again.

```json
{
  "state": { "...": "..." },
  "log": { "...": "..." },
  "overlayPositions": {
    "xpPenalty": { "x": 1337, "y": 1970 },
    "actTimer": { "x": 1337, "y": 2024 }
  }
}
```

- `log.openedAt`: wall time of the Client Log's first line (`LOG FILE OPENING`), e.g. `"2026-12-03T10:00:00"`. `resume_offset` reads from 0 when the file's first line differs (the file was replaced), in addition to spec 0001's rules. Missing in an old `state.json` means "unknown, trust the offset" (spec 0001 behaviour).
- `state.timer`:

```json
"timer": {
  "schemaVersion": 1,
  "presence": "inGame",
  "manualPause": false,
  "openSince": { "wall": "2026-12-03T11:20:00", "ticks": 9800000 },
  "lastLineAt": { "wall": "2026-12-03T11:29:58", "ticks": 10398000 },
  "seenSeeds": [111, 777],
  "candidate": null,
  "unboundRunId": null,
  "selectedSinceUnbound": false,
  "waitingFor": null,
  "restartGuard": false,
  "runs": [
    {
      "id": "2026-12-03T10:00:30#111",
      "character": "Newbie",
      "class": "Witch",
      "startedAt": "2026-12-03T10:00:30",
      "highestAct": 2,
      "acts": [ { "act": 1, "ms": 3570000 }, { "act": 2, "ms": 600000 } ],
      "finished": null
    }
  ],
  "userEvents": [
    { "kind": "pause", "at": { "wall": "2026-12-03T11:10:00", "ticks": 9200000 }, "logOffset": 812345 },
    { "kind": "resume", "at": { "wall": "2026-12-03T11:20:00", "ticks": 9800000 }, "logOffset": 813002 }
  ]
}
```

- `presence`: `closed`, `lobby` or `inGame`. `openSince`: start of the open running interval, `null` while Game Time does not run. Its Act is the Current Run's `highestAct`.
- `candidate`: `{ "at": <time point>, "seed": 777 }` or `null`. `waitingFor`: the Character name a Reset/Start Run waits for, or `null`.
- `runs[].acts`: accumulated Act Times in milliseconds, excluding the open interval, in Act order. `finished`: `null` or `{ "at": "<wall>", "acts": [ ... ] }` (the frozen snapshot). `character` and `class` are `null` while unbound.
- `userEvents[].kind`: `pause`, `resume`, `reset` (`runId`, or `null` plus `character` for Start Run), `finish`, `undoFinish` (`runId`), `selectCharacter` (`name`), `assignRun` (`runId`, `name`), `deleteRun` (`runId`).
- Saved by the existing single writer (`live::save`): timer changes mark the state dirty like other state changes (at most about once per second), and every user action saves right away.
- A malformed `timer` block means "absent" (rebuild), never an empty `state.json`.

`state.json` still holds only derived data (ADR 0002): Area IDs, seeds, times, Character names and classes; no log lines or chat.

## View model contract

The Rust side builds one `OverlayViewModel { xp_penalty: Option<XpPenaltyRow>, act_timer: Option<ActTimerRow> }` (`null` = Module off), where `XpPenaltyRow` is spec 0001's `ViewModel` renamed, unchanged in content. *Changed with the per-Module windows:* each Module window receives **only its own Module's part** (`OverlayViewModel::row(module)`), never the whole object:

- `view-model` event, sent only to that Module's window when its part changed: the bare row object (`xpPenalty` or `actTimer` content below), or `null`.
- `get_overlay_window` command (replaces `get_view_model`; the window is identified by its label, there are no arguments): the page calls it once, after its event listeners are registered, and gets everything its events carry. Values from events that arrive afterwards win over it, so a freshly created window never shows a stale state.

```json
{ "module": "actTimer", "row": { "status": "running", "pauseReason": null, "act": 2, "actMs": 2832000, "runMs": 6402000 }, "visible": true, "edit": false, "hold": null }
```

- `overlay-visible` and `edit-mode` (bool) go to every Module window; `hotkey-hold` (`"reset"`, `"finish"`, `null`) only to the Act Timer window. The page listens on its own window (`getCurrentWebviewWindow().listen`): a global `event.listen` would also hear the events sent to the other Module's window.
- Capability `capabilities/overlay.json` for the windows `xp-penalty` and `act-timer` grants only `core:event:allow-listen`, `core:event:allow-unlisten`, `core:window:allow-start-dragging` and `allow-get-overlay-window` (no `core:default`).

The whole object, as built (the `view_model_json_shape` test; `each_module_window_gets_only_its_row` checks that each window's payload is exactly its part):

```json
{
  "xpPenalty": {
    "areaName": "Cemetery of the Eternals",
    "areaLevel": 7,
    "characterLevel": 6,
    "safeZone": { "min": 4, "max": 10 },
    "xpMultiplier": 1.0,
    "recommendedLevel": 5.0,
    "belowRecommended": false,
    "isTown": false,
    "state": "green",
    "message": null
  },
  "actTimer": {
    "status": "running",
    "pauseReason": null,
    "act": 2,
    "actMs": 2832000,
    "runMs": 6402000
  }
}
```

`actTimer` fields:
- `status`: `noRun`, `ready`, `running`, `paused`, `finished`.
- `pauseReason`: only with `paused`: `manual` (takes precedence), `gameClosed` (presence `closed`, or the process check found no game process), `notInGame` (presence `lobby`); otherwise `null`.
- `act`: the Current Run's highest Act (for `finished`, the snapshot's last Act); `null` for `noRun` and `ready`.
- `actMs`, `runMs`: values at the moment the view model was built, in milliseconds; `0` for `noRun` and `ready`.

Rules:
- While `status` is `running`, the UI adds the time since it received the view model (`performance.now()` difference) to both values and re-renders once per second. Otherwise it shows the values as they are.
- The reader pushes a new view model when anything except the running time changed: compare the time values excluding the open interval (or compare with the open interval frozen at its start), so a running timer does not cause a push every poll. Pushes happen on presence, status, Act, Run, Module or process-check changes.
- Hold feedback is a separate event, `hotkey-hold`, emitted by the hotkey loop directly to the Act Timer window with payload `"reset"`, `"finish"` or `null` (like `edit-mode`), so it reacts without waiting for the reader.
- Windows: the Rust side creates and destroys the Module windows when the enabled Modules change (Window behaviour); every window has the fixed one-badge size.

## Settings window contract

Window label `settings`, page `src/settings.html` with `settings.js` and `settings.css`; capability file `src-tauri/capabilities/settings.json` (replaces `set-level.json`) granting only the commands below. The page loads `get_settings` once and listens for `settings-model` events, which the Rust side emits to the `settings` window whenever the data changed (same change rule as the view model). Running times tick in the UI as in the Overlay.

```json
{
  "clientLogFound": true,
  "configError": null,
  "characters": [ { "name": "Newbie", "class": "Witch", "level": 12 } ],
  "activeCharacter": "Newbie",
  "xpPenalty": { "enabled": true },
  "actTimer": {
    "enabled": true,
    "hotkeys": { "pause": "Ctrl+Shift+P", "reset": "Ctrl+Shift+R", "finish": "Ctrl+Shift+F" },
    "row": { "status": "running", "pauseReason": null, "act": 2, "actMs": 2832000, "runMs": 6402000 },
    "currentRun": {
      "runId": "2026-12-03T10:00:30#111",
      "character": "Newbie",
      "class": "Witch",
      "acts": [ { "act": 1, "ms": 3570000 }, { "act": 2, "ms": 2832000 } ]
    },
    "actions": {
      "pause": true, "resume": false,
      "reset": true, "startRun": false,
      "finish": true, "undoFinish": false
    },
    "history": [
      {
        "runId": "2026-12-03T10:00:30#111",
        "character": "Newbie",
        "class": "Witch",
        "startedAt": "2026-12-03T10:00:30",
        "finishedAt": null,
        "status": "current",
        "acts": [ { "act": 1, "ms": 3570000 }, { "act": 2, "ms": 2832000 } ],
        "runMs": 6402000
      }
    ]
  }
}
```

- `characters`: most recently seen first. `hotkeys` values are the effective ones (`""` when disabled). `currentRun` is `null` without one; `character`/`class` are `null` while unbound. `currentRun.acts` and the history's current entry use the finish snapshot when finished; when running, the last Act's value ticks in the UI. `actions` says which buttons are enabled (the Manual actions table). `history[].status`: `current`, `unfinished`, `finished`.

Commands (all return an error string on failure; the UI shows it next to the control):

| Command | Arguments |
|---|---|
| `get_settings` | none |
| `set_module_enabled` | `module`: `"xpPenalty"` or `"actTimer"`, `enabled`: bool |
| `set_hotkey` | `action`: `"pause"`, `"reset"` or `"finish"`, `value`: string |
| `select_character` | `name` |
| `save_level` | `level` (1–100; same as spec 0001, but does not close the window) |
| `timer_action` | `action`: `"pause"`, `"resume"`, `"reset"`, `"startRun"`, `"finish"`, `"undoFinish"`; `runId` optional (finish from the history) |
| `assign_run` | `runId`, `name` |
| `delete_run` | `runId` |
| `delete_unfinished_runs` | none (records one `deleteRun` per Run) |
| `close_settings` | none |

The page also runs standalone in a browser with mocks (`settings.html`, `?mock=<name>`): at least `default`, `no-active-character`, `config-error`, `timer-off`, `unbound-run`, `finished-run`, `long-history` (30 Runs).

## Architecture guidance

- **Rust core** (pure, unit-tested, no Tauri or Win32):
  - `parser.rs`: new events and `parse_time_point` (above).
  - `core/timer.rs` (new): `TimePoint`, `elapsed`, `act_of(area_id)`, the timer state, the reducer rules of this spec, the display computation for a given "now" and process-present flag, and the user-event application. `State` gains `timer: TimerState`; `state::reduce_at` takes the event's `TimePoint` and dispatches to the timer, which needs the Active Character and current Area and may set the Active Character (binding). User events are applied with a pure `apply_user_event(State, UserEvent) -> State` (the `UserEvent` carries its `logOffset`). The live reader feeds lines through `reduce_batch`, which takes `(LogEvent, Option<TimePoint>)` pairs.
  - `core/hotkey.rs`: add an action hotkey type (modifiers + one key, parse, default, `to_vk`) beside `MoveHotkey`.
  - `core/config.rs` or `persist.rs`: the Module config with lenient parsing, and the "set keys in a JSON value" function for writing, tested without the file system.
  - `view_model.rs`: `OverlayViewModel`, `ActTimerRow`, and the Settings model builder.
- **Live pipeline** (`live.rs`): the reader loop waits on an action channel with a 250 ms timeout instead of sleeping; on an action it first polls the Client Log, then applies the action stamped with the time point taken when the user acted, records it with the tailer's line offset, saves, and publishes. Tray, hotkeys and Settings commands send `selectCharacter`, `assignRun`, timer actions and deletions through this channel; `save_level` and Module/hotkey settings act directly as today. The rebuild pass runs in the reader thread before normal tailing. `Shared` gains the process-check flag and the effective config.
- **Platform glue** (`platform.rs`): `GetTickCount64`, local wall time (`GetLocalTime`), `game_process_running()` (Toolhelp snapshot of process names), `foreground_is_game()` (without the "or self" part), key state for letters, digits and F-keys. Add the needed `windows-sys` features (`Win32_System_SystemInformation`, `Win32_System_Diagnostics_ToolHelp`).
- **Module windows** (`overlay.rs`): window labels, creation from the `overlay` template entry of `tauri.conf.json` (`create: false`, `focusable: false`), the `get_overlay_window` command, the per-Module move tracker, and the 50 ms loop: it creates and destroys Module windows as Modules are switched on and off, handles visibility and the move hotkey for all windows, evaluates action hotkeys (press and hold timing) and emits `hotkey-hold`. Housekeeping (`main.rs`) saves settled window positions, polls the game process every 2 s and reloads the config (Module switches and hotkeys included). Position persistence and migration are pure functions in `persist.rs` (`ModulePositions`, `default_position`, `migrated`).
- **Web UI**: one page (`index.html` + `main.js`) for both Module windows; the window learns its Module from `get_overlay_window` and renders that Module's badge only (data via `textContent` only, as today), ticks the timer, and shows hold feedback. The mock gallery (`src/index.html` without `?mock`) shows every state as the Module windows it would have: a 560 × 42 px frame per enabled Module, stacked at their default distance; `index.html?mock=<name>` shows one state with both windows. Required timer mocks: no Run, ready, running, running ≥ 10 h (`12:03:44`), running ≥ 100 h, paused manual, paused not in game, paused game closed, finished, hold reset, hold finish, Act Timer off (XP row only), XP Penalty off (timer row alone at the top), both off (empty frame), and both rows with a long Area Name. Existing XP mocks keep working in the new shape.
- Use glossary terms in identifiers: `Run`, `Split`, `act_time`, `run_time`, `Module`, `current_run`; avoid `session` for Runs, `lap`, `segment` in names visible to the user.

## Acceptance criteria

1. All reducer test cases above pass as unit tests; the parser has tests for every example line, including `Set Source [Act 1]` (ignored), chat lines quoting `Closing game gracefully`, `Async connecting to` and the NPC sentence (ignored), and `LOG FILE OPENING` (no ticks).
2. Hotkey parsing has tests for valid values, case and whitespace, missing modifier, two keys, unknown key, empty string (disabled), and duplicates.
3. Config writing has tests: unknown keys and key order are preserved, a missing file is created, a malformed file is not overwritten.
4. With the owner's real Client Log, a fresh start (no `timer` in `state.json`) detects 32 Run starts and keeps 30 Runs (2 unbound starts are replaced by the next start, as specified) in under 1 second, and every Run with a level-2 line in Act 1 is bound to a Character.
5. Starting a new Character in PoE2: the Act Timer row shows Act 1 running within 1 second after the NPC line, and the Active Character switches to the new Character within 1 second after its first level-up.
6. Entering Act 2 for the first time Splits within 1 second; travelling back to Act 1 does not.
7. Logging out to character select pauses the row (grey); entering the game resumes it. Closing the game and starting it again continues the Run.
8. Killing the game process pauses the row within 3 seconds (Settings shows it, or with `EF_ALWAYS_SHOW=1`), and after restarting the game the Run Time equals the value shown while paused.
9. Quitting the Overlay for 10 minutes of play and starting it again shows the same Act and Run Time as an Overlay that ran throughout (±1 s).
10. Ctrl+Shift+P toggles pause while PoE2 is in front and does nothing in other applications or in Settings; the key still reaches the game. Ctrl+Shift+R and Ctrl+Shift+F act only after being held 1 second, show the hold feedback, and do nothing if released earlier.
11. Tray: Settings…, Pause/Resume, Reset Run ▸ Confirm reset / Start Run, Finish Run / Undo Finish work and are hidden while the Act Timer is off; Set level… is gone.
12. Settings: switching a Module off removes its window immediately and leaves the other window where it is; switching it on again brings it back at its saved position without taking focus; both off shows nothing (and the app keeps running). The switches and hotkeys survive a restart and appear in `config.json`, which keeps any hand-written keys. Active Character and Character Level work as the old tray and Set level did.
13. History lists finished and unfinished Runs with Act Times; Delete and Delete unfinished Runs remove them permanently, also across a restart.
14. The browser gallery (`src/index.html`) and `settings.html?mock=...` show every required mock state without Tauri.
15. README updated: Modules, Settings, the Act Timer, its hotkeys and config keys, the "select your Character before playing" rule, and that the app now writes `config.json`.
16. Resource use stays within spec 0001's limits while the timer ticks (the second Module window adds one WebView2 renderer, about 25 to 40 MB private memory in total; measured in Implementation notes).
17. Each Module window: extended styles include `WS_EX_NOACTIVATE`, `WS_EX_TOOLWINDOW`, `WS_EX_TOPMOST`, `WS_EX_TRANSPARENT` and `WS_EX_LAYERED` (also after the move hotkey was held), it is never the foreground window, and it is not in the taskbar or Alt+Tab.
18. Holding Ctrl+Shift shows the edit outline on every visible Module window; each can be dragged alone; moving one changes only its entry in `overlayPositions`; a restart restores both.
19. First start after the update with an old `state.json` (`overlayPosition` only): the XP Penalty window is exactly at the old position, the Act Timer window directly below it (where its row was); `state.json` then holds `overlayPositions` and no `overlayPosition`.
20. Unit tests cover the position migration, the per-Module defaults, the lenient `overlayPositions` parsing and its round trip, the per-Module view model payloads and the move tracker.

## Suggested order

1. **Spike**: confirm that the Client Log's `<ticks>` equals `GetTickCount64()` (compare a freshly written line with the call, within about 1 s); decide the tick fallback accordingly. Confirm `Async connecting to` appears only at client start and when returning to character select (the owner's log has 54 for 29 sessions).
2. Parser changes and `parse_time_point`, with tests (including the `Act N` fix).
3. `core/timer.rs`: reducer, Current Run, binding, Splits, user events, display computation; all test cases.
4. Persistence: `timer` block, `log.openedAt`, rebuild pass, config Module keys and config writing.
5. View model and UI rows with the mock gallery; window resizing.
6. Platform glue: process check, tick and time functions, action hotkeys with hold.
7. Settings window (replacing Set level) and the new tray menu.
8. README.

## Out of scope (backlog)

- Personal-best comparison in the badge (per-Act delta against the best finished Run).
- Calibration against `/played` (`: You have played for N hours, N minutes, and N seconds.`).
- Switching the Active Character automatically when a level-up names a Character that owns an unfinished Run (party members never own Runs on this machine, so this would fix most "wrong Character" cases).
- A hint in the row when entering an Act more than one ahead of the Current Run ("wrong Character?").
- Automatic finish on the first endgame Area, and Act/interlude handling, once those Area IDs are observed.
- Editing Act Times by hand; merging or splitting Runs.
- Using Character Level 1 in the XP Penalty row while the Current Run is unbound.
- A fallback start for a new `G1_1` seed without the NPC line when a level-2 line of an unknown Character follows.
- Per-Area times (zone splits), export (CSV), LiveSplit integration.
- Editing `clientLogPath` and `moveHotkey` in Settings; recording hotkeys by pressing them; hotkeys without modifiers.
- Telling PoE1 and PoE2 processes apart in the process check.
- Snapping Module windows to each other, or a "reset positions" action (today: delete `overlayPositions` from `state.json`).

## Implementation notes

Results of the step 1 spike (owner's machine, 2026-12-04):

- The log's `<ticks>` are `GetTickCount64()`: wall time minus ticks gives the same boot time (to the 1 s wall resolution) for every Client Session since the last boot, and it matches a live `GetTickCount64()` call and the OS boot time. The ticks include time spent in sleep. (.NET's `Environment.TickCount64` excludes sleep and does not match; do not use it for checks.) No fallback is needed.
- `Async connecting to`: 54 lines in 29 Client Sessions; 27 right after client start (the 2 sessions without one never logged in), 27 mid-session after being in game, each followed by a pause before the next area line or by `Closing game gracefully`, with no disconnect line before any of them. Consistent with character select; no fallback needed.

Decisions taken during implementation (marked *Decided* in place where they change rule text):

1. Waiting Reset/Start Run starts only while the waiting Character is the Active Character, and does not clear a manual pause.
2. Start Run is unavailable while the Current Run is unbound or a wait for the Character already exists.
3. `assignRun` drops a wait for the assigned Character.
4. A waiting start on an area line without a seed gets id `<wall>#0`.
5. Unavailable user events are neither applied nor recorded.
6. Rebuild: placement of user events, the offset-0 case and `openSince` normalisation (see Replay).
7. `restartGuard` is part of the persisted timer state.
8. Rebuild count on the owner's log: 32 starts, 30 Runs (acceptance criterion 4 corrected). The rebuild took 163 ms in an unoptimised debug build (31 868 lines).
9. Hold feedback bar: appears at 150 ms at 15 % and fills to 100 % at 1000 ms.
10. Settings window: 480 × 760, minimum height 360; the History is its own panel at the bottom.
11. The tray's Reset Run submenu shows no hotkey (the hotkey is a hold, the item a two-step click); Pause/Resume and Finish show theirs.
12. The Overlay stays visible while the Settings window (own app) is in front, as in spec 0001; the action hotkeys are not active then.
13. A history Finish is also allowed for unfinished, non-current Runs that are unbound.
14. `reduce_batch`'s "most recent level-up becomes Active" rule is skipped when a binding happened in the batch (as specified); selecting a Character is now only a user event (`state::set_active_character` is gone).

Per-Module windows (owner request after the first implementation, 2026-12-05):

15. One window per Module replaces the single stacked window (Window behaviour). Window height 42 logical px (6 + 30 + 6) instead of 48, so that at the default 36 px pitch the badges sit exactly where the rows were and neighbouring windows overlap only in transparent margins.
16. Switched-off Modules are closed, not hidden (reasons in Window behaviour). The app no longer exits when its last window closes; only Quit ends it.
17. Each window receives only its own Module's part of the view model; `get_view_model` became `get_overlay_window`, which also returns `visible`, `edit` and `hold`, because a window created at runtime would otherwise miss the events sent before its page loaded. Events listen on the own window (`getCurrentWebviewWindow().listen`); a global `listen` received the other window's `view-model` too (found in testing: the XP badge rendered the timer row).
18. Overlay capability reduced from `core:default` to the four permissions listed in View model contract; renamed `default.json` → `overlay.json`.
19. **Fix**: the window library (tao) rewrites `GWL_EXSTYLE` from its own flags whenever one changes, e.g. on every click-through toggle, which silently removed `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` after the first Ctrl+Shift (the single-window build running before this change showed extended style `0xC0138`, neither bit set). Now the windows are created `focusable: false` (tao then keeps `WS_EX_NOACTIVATE` itself) and the 50 ms loop re-applies both bits when missing (`platform::ensure_non_activating`, with the HWND cached at creation because `hwnd()` is a main-thread round trip that cost about 0.5 % CPU at 20 Hz).
20. Migration: the Act Timer offset uses the scale of the monitor showing the old position (1.0 if it is off every monitor); the migrated positions are persisted with the next save, so the Act Timer never follows later XP Penalty moves.
21. Measured on the owner's machine (debug build, game not in front, both Modules on, 90 s): process tree 0.75 % of one core and 193 MB private (single-window build: 0.68 % and 165 MB); the second window adds one renderer process of about 22 MB, the rest is WebView2's shared processes growing slightly. Act Timer windows' default and migrated positions verified with Win32 window rects (XP exactly at the old position, Act Timer +54 physical px at 150 %).
