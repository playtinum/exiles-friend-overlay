# Exiles Friend

A lightweight in-game overlay for Path of Exile 2 (PoE1 is out of scope). It surfaces information derived from the game's client log while you play; the first feature tells you whether your Character suffers an XP Penalty in the current Area.

## Language

### Game world

**Area**:
A single instanced zone the Character is in, e.g. "Cemetery of the Eternals". Identified by its Area ID, shown by its Area Name.
_Avoid_: Zone, map, scene, level (for the place itself)

**Area ID**:
The game's stable internal identifier of an Area, e.g. `G1_7`.
_Avoid_: Area code, zone key

**Area Name**:
The human-readable display name of an Area as the game shows it.
_Avoid_: Zone name, scene name

**Area Level**:
The monster level of an Area; the level that XP Penalty is measured against.
_Avoid_: Zone level, monster level, map tier

### Character

**Character**:
A single PoE2 character, identified by its name and class.
_Avoid_: Player, account, toon

**Active Character**:
The Character the user is currently playing and whose level the overlay evaluates.
_Avoid_: Current player, main

**Character Level**:
The experience level (1–100) of a Character.
_Avoid_: Player level, char level

### Experience

**XP Penalty**:
The reduction of experience a Character receives from monsters whose level lies outside its Safe Zone.
_Avoid_: EXP penalty, level penalty, XP loss

**Penalty Threshold**:
How many levels the Area Level may differ from the Character Level before an XP Penalty applies: 3, plus 1 per 16 Character Levels.
_Avoid_: Safe range (for the number), tolerance

**Safe Zone**:
The range of Character Levels that receive full experience in a given Area, bounded by the Penalty Threshold on both sides of the Area Level.
_Avoid_: Penalty-free range, sweet spot

**Effective Difference**:
How many levels the Character Level lies outside the Safe Zone; zero inside it.
_Avoid_: Level gap, delta

**XP Multiplier**:
The fraction of a monster's base experience the Character actually receives, 100 % inside the Safe Zone.
_Avoid_: XP rate, efficiency, penalty percent

**Recommended Level**:
The Character Level a curated leveling guide advises having when entering a specific campaign Area, accounting for the Areas that follow; it may sit above the Safe Zone's lower bound. Not every Area has one.
_Avoid_: Best level, target level, ideal level

### Tool

**Overlay**:
The always-on-top, click-through window Exiles Friend draws over the game.
_Avoid_: HUD, widget, app window

**Client Log**:
The text log the PoE2 client writes while running (`Client.txt`), the overlay's sole source of game information.
_Avoid_: Log file, game log, Client.txt (in prose)
