# Spec 0003: Module grouping

Status: implemented (decisions taken during implementation are marked *Decided* in place and listed under "Implementation notes" at the end)
Context: read [GLOSSARY.md](../../GLOSSARY.md), [ADR 0001](../adr/0001-tauri-for-the-overlay.md) and [spec 0002](0002-modules-settings-act-timer.md) first, especially its "Window behaviour" and "View model contract". This spec extends spec 0002 and changes its window rules only where it says so; with grouping off, everything stays exactly as in spec 0002.

## Goal

The owner wants the Modules' badges to be able to stay together: one setting in Settings groups them, and then they live in **one** Overlay window that is placed and dragged as a whole. How they are grouped (stacked or side by side, their order, their alignment) is chosen in a small live preview in Settings, always with a small gap between the badges. One window instead of one per Module also saves a WebView2 renderer process. More Modules will come, so everything is designed for N Modules.

## User-visible behaviour

### Settings: the Layout section

A new **Layout** section at the top of the Settings window (above XP Penalty), in the same panel style as the Module sections.

- Header: `Layout`, and on the right a switch **Group Modules** (default off). The section's accent is neutral while off and green while on, like a Module section.
- Off: one muted line, `Each Module has its own badge, placed on its own.` Nothing else.
- On:
  - Two small segmented controls: **Stacked | Side by side** (direction) and **Left | Right** (alignment).
  - A **preview**: a miniature of the group on a faint grid. Each enabled Module is a simplified badge (dark, rounded, accent edge, dot, the Module's name) at a nominal width (XP Penalty wider than Act Timer, as in game), scaled to fit, in the chosen direction, order and alignment, with a gap and a faint dashed outline around the group (as in edit mode). A right-aligned group sits at the right of the preview.
  - **Reordering**: drag a miniature badge; it takes the place under the pointer live and the new order is saved on release. Each miniature also has two small arrow buttons (`↑ ↓` stacked, `← →` side by side; `aria-label` e.g. `Move XP Penalty down`), disabled at the ends; the focus stays on the moved badge's arrow.
  - A muted hint under the preview: which Modules are off and left out (`Act Timer is off and left out.`), and `Drag a badge or use the arrows to change the order.` when there are at least two badges to order.
  - Every Module switched off: the preview says `No Module is on, so the group has no window.`
- Every change applies immediately (like the other switches): the preview at once, the Overlay as soon as `config.json` is written (well under a second).
- With a malformed `config.json` the switch, the segmented controls, dragging and the arrows are disabled (spec 0002 rule).
- *Decided:* the Settings window is 480 × 840 logical pixels (was 760), so the History keeps its height with the new section.

### The Group window

While grouping is on:

- All enabled Modules are shown in **one** Overlay window, the **Group**: label `group`, title `Exiles Friend: Overlay`. No Module window exists.
- The badges look exactly as in their own windows. They are arranged in the configured **order**: top to bottom (stacked) or left to right (side by side), with a fixed **gap of 6 logical pixels** between neighbours and the usual 6 px transparent margin around the group.
- **Alignment** (Left or Right) names the edge that stays in place:
  - Stacked: the badges (of different width) are aligned on that edge, and the window keeps that edge fixed when the widest badge changes width (a longer Area Name grows the group away from it).
  - Side by side: the badges are in one row anyway; the window keeps that edge fixed when the row's width changes. So a group at the right side of the screen, set to Right, grows to the left and never runs off the screen.
- A Module that is switched off is absent; the group closes up (no hole) and the window shrinks, keeping its top edge and its alignment edge. With no enabled Module there is no window at all; enabling one creates the Group window again at its saved position.
- **Window size**: the window always fits the group tightly (the group plus the 6 px margin, rounded up to whole physical pixels), for both directions and any number of badges. The page measures the group and reports its size; see "Window sizing".
- **Moving**: while the move hotkey is held, the Group window shows **one** edit outline around the whole group (dashed, 3 px outside it, rounded), not one per badge, stops being click-through, and is dragged as a whole. Its position is saved once the drag settled (~0.6 s), like a Module window's.
- **Overlay properties** are those of a Module window (spec 0002), unchanged: transparent, borderless, always on top, not in the taskbar or Alt+Tab, click-through, non-activating (`WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, created non-focusable, re-asserted by the 50 ms loop), never takes focus, visible only via CSS opacity while PoE2 or the app is in front (or while moving).
- The Act Timer's hold feedback (`Hold to reset` / `Hold to finish` with its bar) works in the group as in the Act Timer's own window. The badge's text changes width during a hold, so the group may resize while the hotkey is held; the alignment edge stays.
- Hotkeys and the tray are unchanged.

### Switching grouping on and off

- **On**: the Module windows are closed and the Group window is created **where the first enabled Module in the order currently is** (that Module window's saved top-left corner, or its default position if it was never moved), so the first badge stays where it was and nothing jumps far. This happens on every switch from off to on (the Group's old position is replaced), and also at startup when grouping is on but no Group position is stored (e.g. `config.json` edited by hand).
  - With Left alignment the first badge keeps its exact place. With Right alignment the group's left edge starts at the first Module window's left edge; from then on its right edge is kept (*Decided*: the first badge's right edge is unknown to the Rust side before the page measured; starting from the left edge keeps the jump below one badge width).
- **Off**: the Group window is closed and every enabled Module's window is created again at **its own saved position**. Module positions are never changed while grouped (dragging moves only the group), so the badges return exactly to where the user had placed them.
- Both transitions only create and destroy windows on the already verified non-activating path; neither takes focus from the game.
- Restarting with grouping on restores the Group window at its saved position and width.

## Rules and edge cases

| Case | Resolution |
|---|---|
| Grouping on, one Module enabled | A Group window with one badge (still one window; the Module's own position stays stored). |
| Grouping on, no Module enabled | No window. Enabling a Module creates the Group at the saved Group position. |
| Grouping on while every Module is off, then a Module is switched on | The group takes that Module's place (hand-over, since the switch to on happened without a window). |
| Module switched on/off while grouped | The group gains or loses the badge at its place in the order; the window refits, keeping top and alignment edge. |
| Order changed, direction or alignment changed | Applied to the open Group window at once (no window is recreated); the window refits and keeps its top and alignment edges. |
| `layout.order` with unknown ids (a Module of a later version), repeats, non-strings | Ignored; a repeated id counts at its first place. |
| `layout.order` missing Modules (e.g. a new Module) | Appended at the end, in their default order. |
| Group's saved position off every monitor (monitor removed) | Default position of the first enabled Module, as for a Module window (spec 0002 placement rule, `BADGE_ANCHOR` points into the first badge). |
| Group moved to a monitor with another scale | The window is refitted for the new scale (the page's CSS size is unchanged). |
| Right alignment and restart | The window is created with its saved width, so its right edge is where it was; the first fit keeps it there (no drift from restart to restart). |
| Width saved while Left-aligned, then Right chosen | The current window's right edge is kept from then on. |
| Settings changes `moveHotkey` (hand-edited) | Unchanged; applies to the group too. |
| Old `state.json` (spec 0002) | No `group` entry: grouping off behaves as before; switching on uses the hand-over rule. |

## Persistence

### `config.json`

A new top-level block `layout`, written by the Settings window (only the keys it changes) and hand-editable:

```json
{
  "modules": { "xpPenalty": { "enabled": true }, "actTimer": { "enabled": true } },
  "layout": {
    "grouped": true,
    "direction": "vertical",
    "align": "left",
    "order": ["xpPenalty", "actTimer"]
  }
}
```

| Key | Meaning | Default |
|---|---|---|
| `layout.grouped` | Show all enabled Modules in one Group window. | `false` |
| `layout.direction` | `"vertical"` (stacked, top to bottom) or `"horizontal"` (side by side, left to right). | `"vertical"` |
| `layout.align` | `"left"` or `"right"`: the edge the badges are aligned on (stacked) and that stays in place when the group's width changes (both directions). | `"left"` |
| `layout.order` | Module ids, first = top or left. Unknown ids and repeats are ignored; missing Modules are appended in their default order. | `["xpPenalty", "actTimer"]` |

- Lenient per key, like every other key: a missing key, a wrong type or an unknown value means that key's default (values are case-sensitive). A malformed `layout` block means the default layout and changes nothing else.
- Settings writes `order` complete and normalised (every known Module once). *Decided:* unknown ids are dropped when Settings writes the order (a later version re-adds its Modules at the end by the "missing Modules" rule).

### `state.json`

The Group window's position is stored next to the Module positions, in `overlayPositions`:

```json
"overlayPositions": {
  "xpPenalty": { "x": 1434, "y": 2018 },
  "actTimer": { "x": 1429, "y": 1959 },
  "group": { "x": 1434, "y": 2018, "width": 674 }
}
```

- `group`: the Group window's top-left corner and its width, in physical screen pixels. `width` is optional (`null`/missing = unknown: the first fit then keeps the left edge); it lets a right-aligned group keep its right edge across restarts. It is written when the group is created by the hand-over (without `width`), after every fit (corner and width) and after a settled drag (corner; the width stays).
- Lenient on its own: a malformed `group` entry means "no Group position" (the hand-over rule applies); a malformed or non-positive `width` means unknown. The Module entries are unaffected, and vice versa.
- `xpPenalty`/`actTimer` are never written while grouped (only the group moves), so switching grouping off restores them exactly.
- The migration of spec 0002 (`overlayPosition`) only looks at the Module entries and keeps a `group` entry.

## Window sizing

*Decided:* the page **measures** the group and reports its size; the Rust side computes the window rectangle. Computing badge widths in Rust is not possible (they depend on text rendering), and a fixed width would leave hundreds of invisible pixels side by side, which catch the mouse and show in edit mode.

1. The page lays the group out independently of the window's current size (`width: max-content`; badges at most 548 px, as in their own window, so long Area Names still ellipsize).
2. A `ResizeObserver` on the group reports its border box, rounded up to whole CSS pixels, with `report_group_size { width, height }` whenever it changes (content, order, direction, alignment, hold text, number of badges).
3. The 50 ms loop fits the window when the reported size, the window's scale (`GetDpiForWindow / 96`, read every pass; cheap) or the alignment changed: `fit_group` (pure, in `core/layout.rs`) gives width = ⌈(content width + 12) × scale⌉, height likewise; the top edge stays; the left edge stays, or with Right alignment the right edge (once the current width is meaningful: saved or fitted before). One `SetWindowPos` with `SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER` moves and resizes it in a single step (no frame with a wrong position, no activation). The fit tells the move tracker the new corner first, so the window's own `Moved` event is not mistaken for a drag, and stores corner and width in `overlayPositions.group`.
4. Before the first report the Group window is created at its saved width (or 560 logical px) and the height of N stacked badges (6 + 30 per badge + 6 per gap + 6) or of one row; the first report corrects it within one loop pass.

Measured on the owner's 4K monitor at 150 %: stacked, 674 × 113 physical (XP Penalty badge 437 logical wide plus margins; two 29 px badges and the 6 px gap); side by side, 996 × 62.

## Contracts

### Overlay windows

One clear rule for both kinds of window: **a window's `view-model` payload is its content**: a Module window's content is its row (unchanged from spec 0002), the Group window's content is the group.

- `get_overlay_window` (no arguments; the window is identified by its label) returns
  - for a Module window, unchanged: `{ "module": "actTimer", "row": {...}, "visible": true, "edit": false, "hold": null }`;
  - for the Group window: `{ "group": <group>, "visible": true, "edit": false, "hold": null }`. The page tells them apart by `group` being present.
- `<group>`, also the payload of the Group window's `view-model` event:

```json
{
  "direction": "vertical",
  "align": "left",
  "rows": [
    { "module": "xpPenalty", "row": { "areaName": "Cemetery of the Eternals", "...": "..." } },
    { "module": "actTimer", "row": { "status": "running", "pauseReason": null, "act": 2, "actMs": 2832000, "runMs": 6402000 } }
  ]
}
```

  `rows` holds only enabled Modules, in group order; each `row` is exactly what that Module's own window would receive. The reader sends it whenever any row, a Module switch or the layout changed (same change rule as spec 0002: running time alone does not push). While grouped no Module window events are sent; while ungrouped no group events.
- `overlay-visible` and `edit-mode` go to every existing Overlay window, the Group included; `hotkey-hold` goes to the Act Timer window and the Group window.
- `report_group_size { width, height }` (CSS pixels, without the margin): only accepted from the Group window; non-finite values are refused, absurd ones clamped (1 to 8000).
- Capability `capabilities/overlay.json` covers the windows `xp-penalty`, `act-timer` and `group` and grants `core:event:allow-listen`, `core:event:allow-unlisten`, `core:window:allow-start-dragging`, `allow-get-overlay-window` and `allow-report-group-size`.

### Settings window

- The Settings model gains `layout` (built from `config.json` and the Module switches):

```json
"layout": {
  "grouped": false,
  "direction": "vertical",
  "align": "left",
  "modules": [
    { "module": "xpPenalty", "name": "XP Penalty", "enabled": true },
    { "module": "actTimer", "name": "Act Timer", "enabled": false }
  ]
}
```

  `modules` lists every Module in group order with its display name and switch, so the page needs no Module list of its own.
- New command `set_layout { patch: { grouped?, direction?, align?, order? } }`: writes the given keys under `layout` in `config.json` (spec 0002 writing rules), then reloads the config. Unknown values (`direction`, `align`, an unknown Module id in `order`) and an empty patch are refused with a message; `order` is written normalised. The page updates its model optimistically and reverts with the error shown under the section header if the command fails.
- Settings mocks: `settings.html?mock=grouped`, `grouped-right`, `grouped-side-by-side`, `grouped-timer-off`, `grouped-none-on`, `grouped-config-error`; every existing mock shows the section switched off.

### Browser mocks of the Overlay

A mock may carry `_group: { direction, align, order }`; it then renders as the Group window (one frame exactly as large as the fitted window). Gallery entries: `group-stacked-left`, `group-stacked-right`, `group-timer-first`, `group-side-by-side`, `group-side-by-side-right`, `group-timer-off`, `group-xp-off`, `group-both-off`, `group-edit`, `group-edit-side-by-side`, `group-hold-reset`, `group-long-name`; `index.html?mock=<name>` shows one of them alone.

## Architecture

- `core/layout.rs` (new, pure): `LayoutConfig` (lenient parsing), `Direction`, `Align`, `normalize_order`, `LayoutPatch` (Settings validation), `WindowRect`, `initial_group_size`, `fit_group`, and the constants `GROUP_GAP`, `GROUP_MARGIN` (mirrored in `styles.css`).
- `core/config.rs`: `Config.layout`; `ModuleId::name()`.
- `core/view_model.rs`: `OverlayViewModel::group`, `GroupContent`, `GroupRow`, `GroupWindowModel`, `OverlayWindow` (the `get_overlay_window` answer), `LayoutSettings` in the Settings model.
- `persist.rs`: `ModulePositions` became `OverlayPositions` with `group: Option<GroupPosition>`; `Placement`, `module_placement`, `group_hand_over`, `set_group_corner`.
- `overlay.rs`: `WindowKey { Module(ModuleId), Group }` keys every window, the move tracker and the loop; `wanted_windows(config)` says which windows should exist; the loop creates and destroys windows to match, applies the hand-over on the off → on transition, and fits the Group window (`fit_group_window`). `report_group_size` command.
- `platform.rs`: `window_rect` (`GetWindowRect`), `window_scale` (`GetDpiForWindow`), `set_window_rect` (`SetWindowPos`, no activation); `windows-sys` feature `Win32_UI_HiDpi`.
- `live.rs`: `Shared.group_content` (the last reported size); the reader pushes the group content to the Group window while grouped (`Publisher::group`).
- `main.rs`: saving a settled Group drag; `settings.rs`: `set_layout`.
- Web UI: `main.js` `createGroup` (live badges per Module kept across updates, `ResizeObserver` reporting), `styles.css` `.group`, the group edit outline; `settings.*` the Layout section; `mocks.js`, `settings-mocks.js`.

## Acceptance criteria

1. Unit tests: layout parsing and defaults (each key lenient on its own, malformed block), order normalisation (unknown, repeated, missing ids), the Settings patch validation, the initial and fitted Group window size (scale rounding, left and right anchor, first-guess width, nonsense input), the Group position's JSON round trip and leniency, the position hand-over (on: first enabled Module's saved or default position; while grouped only the group moves; off: Module positions untouched), the wanted windows per configuration, the group view-model payload (order, Modules off, empty) and both `get_overlay_window` shapes, the Settings model's `layout`.
2. Grouping off: the app behaves exactly as in spec 0002 (two windows at their saved positions, same styles).
3. Switching `layout.grouped` on (Settings or `config.json`) leaves exactly one Overlay window, at the first enabled Module's position, with `WS_EX_NOACTIVATE`, `WS_EX_TOOLWINDOW`, `WS_EX_TOPMOST`, `WS_EX_TRANSPARENT` and `WS_EX_LAYERED`, never the foreground window, sized tightly for stacked and side by side.
4. Order, direction and alignment changes take effect in the open Group window; a right-aligned group keeps its right edge.
5. Switching a Module off shrinks the group; switching all off removes the window.
6. Switching grouping off restores every Module window exactly at its own position.
7. A restart with grouping on restores the Group window's position (and, right-aligned, its right edge).
8. Holding the move hotkey shows one outline around the group; the group drags as a whole; its position survives a restart.
9. The Group window uses one WebView2 renderer instead of one per Module (measured below).
10. The gallery and the Settings mocks show every state listed above without console errors.

## Out of scope (backlog)

- A spacing control (the gap is fixed at 6 px; trivially a `layout.gap` key later if wanted).
- Anchoring at the bottom edge (a group placed at the bottom of the screen that grows upwards when a Module is switched on).
- Taking the initial order from the Modules' current screen positions when grouping is first switched on (the owner's Act Timer badge sits above the XP Penalty badge, while the default order puts XP Penalty first).
- Several groups, or grouping only some Modules.
- Snapping, a "reset positions" action (spec 0002 backlog).

## Implementation notes

Decisions taken during implementation:

1. Alignment applies to both directions as "the edge that stays in place"; for side by side it is not an alignment of the badges (they share one row) but the growth direction. One setting with one meaning is easier to explain than two.
2. The window is sized by measuring in the page and fitting in Rust (Window sizing), not by a computed size.
3. The Group position stores the width as well as the corner, so right-aligned groups do not drift between restarts; the hand-over stores no width, so the first fit keeps the left edge.
4. The hand-over happens on every switch from off to on (the orchestrator's rule), not only the first time; the Group's previous position is replaced.
5. Order changes and other layout changes do not recreate the Group window; only grouping on/off and "no Module enabled" create or destroy it.
6. While grouped the reader sends the whole group on every change (one window hears everything); the per-Module diffing stays for ungrouped windows.
7. Settings: the preview shows only enabled Modules (it is a faithful miniature); switched-off Modules keep their place in the order and are named in the hint. The Settings window became 840 px tall.
8. The badge `div` itself now carries `data-tauri-drag-region` (before, only its text spans and the window background did), so a badge, grouped or not, can be dragged by its padding too. Looks unchanged.
9. Measured on the owner's machine (debug build, game in front, both Modules on): ungrouped 9 processes, 191 to 194 MB private; grouped 8 processes, 166 to 170 MB (after a fresh start and after switching at runtime alike), so the group saves one renderer process of about 25 MB. Window rectangles were verified with Win32 queries for every transition; the foreground window stayed the game throughout.
