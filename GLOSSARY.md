# Exiles Friend

A lightweight in-game overlay for Path of Exile 2 (PoE1 is out of scope). It surfaces information derived from the game's client log while you play; its Modules tell you whether your Character suffers an XP Penalty in the current Area and how much Game Time each Act of a Run took.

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

**Act**:
A numbered chapter of the PoE2 campaign; every campaign Area belongs to one Act (Areas of Act 2 have Area IDs starting with `G2_`). Hideouts and special Areas belong to no Act.
_Avoid_: Chapter, part, stage

**Client Session**:
One lifetime of the game client as recorded in the Client Log, from launching the game until it exits or crashes.
_Avoid_: Game session, login, run (for this)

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

### Campaign timing

**Game Time**:
Time during which the game client is open and the Character is in game, including towns, loading screens and alt-tab; character select, a closed game and user pauses do not count.
_Avoid_: Playtime, IGT, real time

**Run**:
One Character's timed playthrough of the campaign, from its first entry into Act 1 until the user finishes it. A new Run begins only with a new Character.
_Avoid_: Speedrun, attempt, playthrough, session

**Current Run**:
The Run that Game Time is credited to at the moment; normally the Active Character's latest Run.
_Avoid_: Active Run, open Run

**Split**:
The moment a Run first enters the next Act, which ends the previous Act's Act Time. Returning to an earlier Act is not a Split.
_Avoid_: Checkpoint, lap, segment

**Act Time**:
The Game Time a Run spent from its Split into an Act until its Split into the next Act, or until the Run was finished.
_Avoid_: Act duration, lap time, split time

**Run Time**:
The total Game Time of a Run: the sum of its Act Times.
_Avoid_: Total time, playtime, IGT

### Trading

**Item**:
A single piece of equipment or other object in the game that can be hovered, copied and traded.
_Avoid_: Gear (for all Items), drop, loot

**Item Text**:
The description of an Item that the game puts on the clipboard with its own copy key, starting with `Item Class:`.
_Avoid_: Clipboard text, item data, tooltip

**Trade Site**:
GGG's official trade website for PoE2 (pathofexile.com/trade2), where players list Items for sale.
_Avoid_: Trade API, market, the exchange (that is its bulk currency part)

**Price Source**:
A site prices are read from: the Trade Site for equipment, poe.ninja for Currency-like Items.
_Avoid_: price API, backend

**League**:
A separate game economy on the Trade Site (e.g. a challenge league or Standard); prices are only comparable within one League.
_Avoid_: Season, server, realm

**Listing**:
One Item offered for sale on the Trade Site, with its price and seller.
_Avoid_: Offer, result, entry

**Price Check**:
The Module that, on its hotkey, reads the hovered Item's Item Text and shows the cheapest Listings of similar Items; also one such look-up.
_Avoid_: Price lookup, appraisal, trade check

**Currency-like Item**:
A stackable Item without Modifiers that is traded for other currency: orbs, bones, essences, runes, fragments. The Price Check shows its price instead of Listings.
_Avoid_: stackable, bulk item, currency (alone, when a rune or a bone is meant)

**Price Group**:
The Currency-like Items of one league mechanic or kind, shown together with their prices (the Abyssal Bones).
_Avoid_: Exchange Group, category

**Panel Slot**:
The place directly beside one of the game's side panels (inventory or stash) where the Price Check window opens, as tall as the game.
_Avoid_: dock, sidebar

**Search Row**:
One searchable property of the checked Item in the Price Check window (a modifier, a total, a defence, a DPS value), which the user ticks and bounds to shape the search.
_Avoid_: Filter (the Trade Site's own term for more), stat line, criterion

### Crafting

**Modifier**:
A property an Item carries beyond its base type, shown as one or more lines of its Item Text, e.g. "+36 to maximum Life".
_Avoid_: Mod (in prose), affix (for every Modifier), stat

**Prefix**, **Suffix**:
The two sides the explicit Modifiers of a Magic or Rare Item belong to; each side has a limited number of slots.
_Avoid_: Affix type, left/right side

**Tier**:
The strength step of a Modifier within its Modifier Family; T1 is the best.
_Avoid_: Rank, level (a Modifier's level is another number), grade

**Modifier Family**:
The Modifiers that are Tiers of one another; an Item can carry only one Modifier of a family.
_Avoid_: Mod group, family (alone, where a Method Family could be meant)

**Crafting**:
The Module that shows which Craft Methods work on a copied Item and simulates Craft Steps on it; in the game, changing an Item with Craft Methods. The Module never does the latter.
_Avoid_: Advanced Crafting (LazyPoe2's name), craft simulator, mod check

**Craft Method**:
One way the game offers to change an Item, named by what it uses: an orb, an essence, a bone, a rune, a bench recipe.
_Avoid_: Currency (not every method is one), recipe, action

**Method Family**:
A group of Craft Methods under one heading of the Crafting window, e.g. Basic orbs, Essences, Runeforging.
_Avoid_: Category, tab, family (alone)

**Omen**:
A consumable of the game that changes what the next use of certain Craft Methods does; in a Craft Session it is switched on for one Craft Step.
_Avoid_: Modifier (of a method), option, buff

**Material**:
An object a Craft Step uses up: the Craft Method's own item, its Omens, a recipe's ingredients.
_Avoid_: Cost (that would be a price), currency, ingredient

**Simulated Item**:
The copy of an Item, inside the Crafting window only, as the Craft Steps so far leave it.
_Avoid_: Preview, result, crafted item

**Craft Step**:
One use of a Craft Method on the Simulated Item, with the result the user stated for it.
_Avoid_: Action, roll, attempt

**Craft Session**:
An Item as copied together with its Craft Steps, kept in memory per Item Text.
_Avoid_: Craft (as a noun for this), plan, saved craft

**Assumption**:
A fact a Craft Method depends on that the Item Text does not state and the user enters, e.g. how many sockets are empty.
_Avoid_: Setting, option, guess

### Sieges

**Siege**:
A battle of the league mechanic Conquerors of Wraeclast: the player's Line-up against an Enemy Army, fought by the game itself once both stand.
_Avoid_: Battle (in prose about the Module), fight, war

**Unit**:
One kind of troop, with its faction, role (melee or ranged), Power, Life, damage and traits.
_Avoid_: Troop type, monster, mob

**Stack**:
A number of one Unit standing in one slot. The player can split a Stack over several slots.
_Avoid_: Group (the Overlay's term), squad, pile

**Enemy Army**:
The up to eight Stacks of the enemy in a Siege, in two rows of four.
_Avoid_: Opponent, defenders

**Troops**:
Every Stack the player owns: the army plus the reserve.
_Avoid_: Roster (the code's word), inventory

**Line-up**:
The Stacks the player fields in a Siege: row I (front) and row II (back), four slots each, one of row II taken by a siege weapon in some Sieges.
_Avoid_: Formation, grid (the code's word), deck

**Recommendation**:
The Line-up the Siege Planner suggests from the Troops against an Enemy Army, with each Unit's counter rating.
_Avoid_: Solution, best army

**Siege Planner**:
The Module that, on its hotkey, takes one picture of the game window, reads the Enemy Army or the Troops from it and shows the Recommendation.
_Avoid_: Army planner, battle helper

### Tool

**Overlay**:
The always-on-top, click-through badges Exiles Friend draws over the game: one window per enabled Module, or one Group window when the Modules are grouped.
_Avoid_: HUD, widget, app window

**Module**:
A self-contained part of the Overlay with its own settings that the user can switch on and off. Most Modules have a badge (in its own window, placed independently, unless grouped), e.g. XP Penalty or Act Timer; the Price Check, Crafting and the Siege Planner have a window that opens on demand instead.
_Avoid_: Plugin, widget, feature, panel

**Group**:
All enabled Modules' badges shown together in one Overlay window, arranged by the Layout and placed and moved as a whole.
_Avoid_: Stack, bundle, combined window

**Layout**:
How the Group arranges its badges: whether grouping is on, the direction (stacked or side by side), the order of the Modules and the alignment edge.
_Avoid_: Arrangement settings, view, template

**Settings**:
The window, opened from the tray, where the user switches Modules on and off, chooses the Layout and changes the Modules' settings.
_Avoid_: Options, preferences, config window (`config.json` is the file some settings are stored in)

**Client Log**:
The text log the PoE2 client writes while running (`Client.txt`), the overlay's sole source of game information.
_Avoid_: Log file, game log, Client.txt (in prose)
