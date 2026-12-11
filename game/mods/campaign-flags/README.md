# Mapmaking toolbox: Flags

`system/campaign-flags`, one of Longshot's Mapmaking toolbox system mods: the campaign's own flags (`:SmithDone`, a quest's
progress, an offer's purchases: Flame of Hope's, as examples), kept with the playthrough, shared by every system of
the campaign.

It reads no data: it has no `anchor`, no content module and no file of a campaign's, so it works the same in any
campaign. A flag is named by the data and the code that use it (`:` and an id), nothing declares one ahead, and a flag
never set is 0.

**New here?** [docs/tutorial.md](docs/tutorial.md): a campaign flag set by a talk, read by another talk and an NPC's day, watched and flipped on the debug page, kept by a save.

A mod's `storage.save` is its own, so the systems, each its own submod, cannot share one store: this one keeps the
flags in its `storage.save` (key `"flags"`, by id) and the game's save keeps them with the playthrough (a load brings
them back, a reload drops what came after the last save).

| | |
|---|---|
| `all()` | the playthrough's flags, `":id"` to a whole number (`{}` when none is set, as on the title screen) |
| `set(name, value)` | one flag set, kept at the next save; `false` when the game's data refused it (its quota); throws for a name or a value it does not keep. It does not refuse on the title screen: **call the client's `setFlag` (below), not this export, unless you check the game's mode yourself** |
| event `changed` | `{ name, value }`: a flag set (by any system), heard as `"system/campaign-flags:changed"`; not said when the flag already had that value |
| event `reset` | `{ flags }`: the playthrough changed (a load, going back to the last save, a new game, the title screen): every flag it has |

What it keeps (`src/store.ts`):

- **A name** is `:` then a letter, then letters, digits, `_`, `-` and `.`, 64 at most after the `:`. A name made from
  ids (`:said.<dialog>.<trigger>`, `:quest.<id>`) counts whole: keep ids short enough.
- **A value** is a whole number of 32 bits (a switch is 0 or 1, a count any number). No text, no fraction.
- **Any mod may call it**: the flags are the campaign's, not one mod's. Nothing says who set a flag.
- **`set` does not know the title screen** (the mod holds `storage` alone, and the game's data for a save is there,
  empty, on the title screen too): a flag set there is kept in that data, and may still be there in the playthrough
  begun next (in the fake game it is, once a map is entered).
  So a mod sets a flag through the shared client's `setFlag` (below), which refuses on the title screen, and not
  through this export, unless it checks the game's mode itself (`game.state().mode !== "title"`) before each call.
- **Limits of the game's, not checked here**: at most 256 flags changed in one frame (each is one event of this mod's),
  and every flag of a playthrough together under 256 KB (the `reset` event carries them all): some thousands of flags.

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## From a system: the shared client

A system reads flags in its frame, and a call to another mod is asynchronous, so each system keeps a copy of its own:
the shared package's client (`game/campaign-lib/src/flags/client.ts`, vendored into each mod that imports it) is
that copy, filled from `all` and `reset`, kept current by `changed`, written at once by `setFlag` and then sent here.

```ts
import { flagsReady, getFlag, setFlag } from "@longshot/campaign-lib/flags/client";

if (flagsReady() && getFlag(":met-the-smith") === 0) setFlag(":met-the-smith", 1);
getFlag("PlayerStatus.Life"); // no ":": one of the game's own flags, by its name (read only)
```

- `flagsReady()` is false for the mod's first frames, and from a load until this mod has said the loaded playthrough's
  flags (a frame). Meanwhile `setFlag` writes nothing and answers false. A system that counts over a flag (a step
  done, a purchase) waits for it.
- `setFlag` answers false on the title screen too (no playthrough), and throws for a name or a value this mod does
  not keep, as it is set.
- A mod that uses it names `system/campaign-flags` in its `dependencies` as an optional one
  (`"? system/campaign-flags >= 0.1.0"`) and holds `state.read` (the game's flags, the title screen) and
  `storage` (a load is heard the moment it happens). `mod check` warns that `storage` seems unused: it does not
  follow the vendored client.
- **Without this mod in the game** (not installed, or switched off) a system runs and keeps nothing: the client is
  ready at once, every campaign flag reads unset (0), `setFlag` answers false, and the system's log says so once
  (`flags is not here: keeping the campaign's flags (each reads unset, none is set) is off`, then
  `flags: ":<name>" is not set, nor any flag after it` at the first set). Nothing waits for the flags and nothing
  refuses to start; `flagsKept()` is false, for a system that wants to say what it does not keep. The game's own
  flags read as always. What each system then loses is in [Who uses it](#who-uses-it).
- **With this mod in the game and stopped** (by a fault): the client is not ready, no write is taken, and the log
  says so once (`flags: ... does not answer`): what waits for the flags waits.

### The game's own flags: read, watched, written (opt-in)

The game's story is kept in its own flags (a cutscene seen, a door opened, a challenge's step), by their names in
Longshot's name list (no `:`). The client reads them as it reads the campaign's (`getFlag("Event.Something")`), and:

- `watchFlag(name, (value) => ...)`: a change of one flag, either kind, told with its value (the game's through
  Longshot's `game.flagChanged`, once a frame: the first read tells nothing). `off()` stops it.
- `setGameFlag(name, value)`: one of the game's flags written (a switch 0 or 1, a counter, an enum's value hash), kept
  by the game's save **of the campaign's playthrough**. False outside play (try again) and when the game refuses it (a
  name it does not have, a flag on its deny list, a value outside its range: said once in the log). The mod holds
  `state.write`. `setAnyFlag(name, value)` picks `setFlag` or `setGameFlag` by the name.

**Writing the game's story is opt-in, per data file.** A structure that writes a game flag (a quest step's `sets`)
names it in the file's `writesGameFlags`; one it does not name is refused at the start. What to know before you write
one:

- **It can skip or replay the game's events.** A cutscene's "seen" flag set skips it, cleared plays it again; a door's
  or a chest's flag opens it or shuts it; a challenge's step moved on can leave the game's own quest half-done. Set
  only the flags whose meaning you have checked in the game.
- **It stays in the campaign's saves.** A campaign's submods run only in its own playthroughs (`saves = "separate"`):
  the player's own story, outside the campaign, never sees the write.
- **Nothing clears it for you**: a quest reset from its debug page clears the campaign's flags it set, never the
  game's.

A mod that calls the exports itself (another campaign's, with no shared package) checks the game's mode first, as
the client does: `set` takes a flag on the title screen too.

```ts
import { state } from "longshot/game";
import { event, load } from "longshot/mods";

const flags = await load("system/campaign-flags"); // null when it is not running
if (flags && state().mode !== "title") await flags.set(":met-the-smith", 1);
event<{ name: string; value: number }>("system/campaign-flags:changed").on(({ name, value }) => { /* ... */ });
```

## Who uses it

It reaches no other mod: it works alone, and no system needs it to start. Every system of the toolbox that keeps or
reads something of the playthrough reaches it, through the client; without it each runs, reads every campaign flag
unset and keeps nothing:

| System | What it keeps or reads here | Without the flags mod |
|---|---|---|
| start | `:start.begun`: the playthrough was taken to its beginning | the beginning is not marked done: it plays again at each load |
| npcs | an action's `while`, `:start.begun`, a reaction's `set` | every `while` reads its flag unset; a reaction sets nothing |
| dialogs | a trigger's `when.flags`, `does.set` and `clear`, its count (`uses`), a prize owed | every flag reads unset: first words are said again, nothing a talk does is kept |
| quests | a quest's progress (`:quest.<id>`), a step's `sets` and needed flags, a carriable brought | progress is not kept: the quest log shows the first step |
| shops | an offer's purchases (its stock), an offer's `requires` | a purchase is not counted (a stock never runs out); an offer that requires a campaign flag is never on the shelf |
| minigames | a game's wins, a prize owed, a seek's found NPCs, `requires` | wins, prizes owed and found NPCs are not kept |
| battles | an encounter won, its `requires` and `sets` | "won" is not kept: an encounter plays again |
| pickups | a pickup taken, its `appears` | a pickup taken lies there again after a load; one that appears on a campaign flag never does |
| maps | a chest opened, an eye's and a struck or gone gimmick's flag, an exit's `open`, a room's watched flags | none stays done; a placement by a campaign flag reads it unset |
| scenes | a scene's `starts` and `seen`, a shot's `sets` | a scene that starts on a campaign flag never plays |
| finale | the flag the credits wait for, the credits seen | the credits roll only from the debug page |
| items | an upgrade's `requires` | an upgrade that requires a campaign flag cannot be had |
| the campaign's core | the debug page's Flags tab | the tab reads every flag as 0, and its buttons set none |

(Each system's own README says the same in its "Works alone / with" table, and is the reference for that system.)

The game's flags are read by their names (`game.flags`), not here (a system writes one only as its file says,
[above](#the-games-own-flags-read-watched-written-opt-in)). A portable piece: what Longshot's campaigns.md
plans as the campaigns library's campaign flags.

## Tests

`Longshot.exe mod test game/mods/campaign-flags` runs its tests: the store's rules (`test/flags.test.ts`), and the flags as a
system has them, through the client and through the exports (`test/client.test.ts`, with `test/user`, a small mod
beside it): set and read back, said to the others, kept by a save, dropped by going back to it, another slot's, the
title screen, a name the store refuses, the flags mod stopped. With no flags mod at all (a system that runs and keeps
nothing): the HUD mod's `test/siblings.test.ts`, with the same `test/user` (the flags mod cannot be absent from its
own tests). This mod's `test/siblings.test.ts` tests the siblings' helper every system asks, and a system with no HUD. The campaign's own tests run it beside the
campaign (`test/flags.ts`: `withFlags`).
