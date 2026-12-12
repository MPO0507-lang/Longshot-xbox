# Campaigns: a story of its own

> **Preview, API 0.x.** The manifest field, the resolver's rule and the title menu's story action are built and tested
> without the game (the vectors, the fake game); a game run confirms the action, the menu entry and the restart.

A **campaign** is a modpack, a mod of mods, played in saves of its own. The player picks it at the title screen or in
the game's menu: the game's own story, or one of the campaigns installed. While it is played, only it and the mods it
names load. Most campaigns tell another story than the game's (their own enemies, items, placements, map connections
and flags), but nothing requires one to: what makes a mod a campaign is two lines of its `mod.toml`, and everything it
changes is done by the mods it brings, with the API's usual tools ([content](content.md), [actors](actors.md),
[behaviour](behaviour.md), [rules](rules.md), [storage](storage.md)).

**At its barest, a campaign is a separate save system**: a `mod.toml` with `[campaign]` and `saves = "separate"`, and no
code. The title screen offers it, and picking it plays the game in saves of its own, with the player's other mods held
off:

```toml
id = "mooki/new-playthrough"
name = "A new playthrough"
version = "0.1.0"
saves = "separate"

[campaign]
title = "A new playthrough"
```

A campaign that changes the game brings its mods, and may run code of its own:

```toml
id = "mooki/heros-journey"
name = "Hero's Journey"
version = "0.1.0"
api = "0.1"
runtime = "js"
content = "src/content.ts"
entry = "src/main.ts"
permissions = ["content.add", "storage"]
multiplayer = "all"
saves = "separate"                        # a campaign plays in saves of its own
dependencies = ["mooki/journey-enemies"]  # the mods it brings: they load with it

[campaign]
title = "Hero's Journey"
description = "Another story of Hyrule, with its own enemies and its own roads."
```

## What the player sees

- **At the title screen**, when at least one campaign is installed, the game's own list (Continue or New Game,
  Options) gets one more row from `system/campaigns`, through the [title screen module](#the-title-screen-module): the story
  played, by its name (**Original Story** for the game's own). Pressed, it becomes a choice, `< Flame of Hope >`:
  left and right change the story, A plays it, B (or moving off the row) leaves it as it was.
- **In the game's menu afterwards**, the command palette has the same **Choose your story** choice, for changing the
  story later without going back to the title.
- **A choice starts the game again.** What a campaign adds is made while the game starts, and the saves it plays in are
  chosen then, so another story is another start: the chosen campaign is switched on, every other campaign off, and the
  game restarts (the Mods tab's Restart now). Picking the story already played restarts nothing: it only undoes a
  campaign switch made in the Mods tab since the start. A restart that does not come within 10 seconds (the game
  refused it) gives the row back on the story played.
- **The row follows the Mods tab.** A campaign installed, switched or taken out in the Mods tab is in the row's choice
  at once; the story played stays the one this start plays until the game starts again.
- **Each story has its own saves.** Original plays in the player's own save slots. A campaign plays in its mod's own save
  folder (`saves = "separate"`, [a mod's own save folder](storage.md#a-mods-own-save-folder)), so the stories never mix.
- **No campaign installed, no story action.** With only the game's own story there is nothing to switch: no row at the
  title screen and no **Choose your story** in the Insert menu.
- **Another mod holding the title screen's entry** (any mod with `ui.titlemenu` that set one first,
  [the title screen](title-menu.md#one-mod-at-a-time-the-entry-and-the-look)) leaves no room for the story row: the log
  says so, and the Insert menu's command still switches the story.
- **The row's setting**: Options' **Story entry at the title screen** (`ask_at_title`, on). Off, the row is gone at once
  and the story is changed in the Mods tab or with the Insert menu's command.

## Only the campaign's own mods

While a campaign is played, **only the campaign and the mods it brings load**, beside Longshot's own system mods. The
mods it brings are its dependencies (required, `~`, `?` and `(?)`; not `!`), and theirs, followed to the end. Every other
mod of the player's is held with the reason `campaign` ("a campaign is played, and only the campaign's own mods load"),
and so is every folder of the emulators' layout (a bare `romfs/`): put a campaign's files in its own mod, or in one it
depends on. The player's switches are left as they are, so the player's own mods load again as soon as the original
story is picked. A mod held this way is not a failure: the Mods tab's notice as play begins ("1 mod did not load") does
not count it, and its row still says why it is off. This is the game's resolver's rule ([how the resolver decides](manifest.md#how-the-resolver-decides));
the launcher, which resolves mods on its own, does not know `[campaign]` yet, so it can show a list the game then holds
back.

With two campaigns on (the list edited by hand), the first in the list that can load is played and the other is held
the same way. A campaign that cannot load (a dependency of its missing, off or at a version it does not take) is not
played: the next campaign on is, else the original story with the player's mods.

**A development mod is not held** (`LONGSHOT_DEV_MODS`, `Longshot.exe mod run`, below): it loads beside the campaign
played, named in its dependencies or not, as Longshot's own system mods do.

## The rules of `[campaign]`

| Field | | |
|---|---|---|
| `title` | required | Its name in the title screen's story row and the Insert menu's story choice: 1 to 64 bytes, not only spaces. The row shows at most 60 characters (56 while a choice is being made, between arrows): a longer title is cut with `…`, and a control character shows as a space |
| `description` | optional | A line or two under it, at most 400 bytes |
| `titleScreen` | optional | Its own title screen while it is the story played, files of its folder, each optional: `logo` (a `.png`), `video` (a `.webm`), `music` (a `.ogg` or `.wav`); a relative path with no `..`. Shown by `system/campaigns` ([the title screen](title-menu.md#a-campaigns-title-screen)) |

A campaign needs `saves = "separate"`, and is a player's mod (not one of Longshot's own). A manifest that breaks a rule
is refused, naming the field `campaign`.

## A campaign as a modpack, or as a mod workspace

A campaign does not have to tell a story. Two uses need nothing more than what is above:

**A modpack**: a named set of mods with saves of its own, and no story data or code. Its `mod.toml` is `[campaign]`,
`saves = "separate"` and the mods it plays with in `dependencies`; picking it at the title screen plays the game with
exactly those mods, in their own saves, and picking the original story again gives the player's own mods and saves
back.

```toml
id = "mooki/hard-mode"
name = "Hard mode"
version = "1.0.0"
saves = "separate"
dependencies = ["mooki/double-damage", "mooki/no-hearts-drop", "mooki/hud-timer"]

[campaign]
title = "Hard mode"
description = "Double damage, no heart drops, a timer on screen."
```

What to know about it:

- The title screen's row and the Insert menu's command still speak of a story: **Original Story** and **Choose your
  story**.
- The player's other mods are held off while it is played, as for any campaign: list in `dependencies` every mod the
  pack plays with.
- Its save folder is named after every loaded mod with `saves = "separate"` or save flags
  ([a mod's own save folder](storage.md#a-mods-own-save-folder)): adding a mod of that kind to the pack, or taking one
  out, moves its saves to another folder (the old one is kept, not read).
- A pack's own copy of a mod (an inline submod, [below](#submods)) is the one played while the pack is; outside it, the
  player's installed copy of that id is the player's own mod.

**A mod workspace**: a campaign to develop mods in, away from the player's own mods and saves. The mods being worked
on run as development mods ([developing from the campaign folder](#developing-from-the-campaign-folder));
the Mods tab's **Debug** line of each opens the debug page it mounts ([a debug page](ui.md#a-debug-page)), as for any
mod; and its save folder is its own, so its saves are disposable: a new game each run
(`LONGSHOT_SET=system/skip-title:start=new`, no title screen) never touches the player's saves.

```toml
id = "me/workspace"
name = "Workspace"
version = "0.0.1"
saves = "separate"

[campaign]
title = "Workspace"
```

```sh
LONGSHOT_DEV_MODS=~/mods/lantern:~/mods/fishing Longshot.exe mod run ~/mods/lantern
```

What to know about it:

- **Development mods load next to the workspace without being in its dependencies**; every other mod of the player's
  is held off while it is played (reason `campaign`). A mod it should always play with, a library the mods being
  worked on use, goes in its `dependencies` as for any campaign.
- The workspace's saves are its own folder's: a save made there is not in the player's list, and the other way round.

## The same tools change the original story

Nothing in the API is for campaigns alone. A mod without `[campaign]`, played in the player's own saves, changes the
game's own story with the same declarations a campaign uses: a door that leads elsewhere (`change` of an exit's
`Next*` parameters), an enemy that behaves otherwise (`changeActor`, a [tree](behaviour.md#trees), a scripted
component), a placement moved or swapped. Only `[campaign]` and `saves = "separate"` make a story of its own.

## Where this is going

The campaign framework is the first part of a larger merge. Its goal is to bring
[Zirem's Longshot-ModAPI](https://git.magicbean.dev/Zirem/Longshot-ModAPI) and a second project into Longshot's Mod API,
on top of the title menu's story action, the `[campaign]` manifest field and the resolver's `campaign` rule above.
The pieces planned next are:

- a content kit of data tables (an actor and enemy library, items, map edits) that a campaign and a plain mod share;
- a runtime library for campaign flags, spawns that depend on conditions, and links from enemies and actions to flags
  (an npm package a campaign vendors into its mods, as [packages](packages.md) has it);
- the engine gaps those need.

How each piece of the projects being merged maps onto the API is written up as that work starts.

### What moves from Zirem's work

Zirem's project changes the game directly, outside the Mod API. Its systems move to the campaign format: each becomes
a submod of a campaign (below), and where it needs something the API does not give yet, the API gains it, so any
mod can use it. The systems known so far, in the order they move:

| System | As a submod | What it stands on in the API |
|---|---|---|
| **Enemy editor** | A window in play: an enemy kind's stats (life, damage, its enemy parameters) and, later, its behaviour. Edits are kept and applied at the next start | Typed patches (`patch()`) made from what an earlier session stored; [`changeActor`](content.md) for the behaviour |
| **Encounter editor** | A map's enemy spawns: added, removed or swapped for another enemy, each under its conditions (a campaign flag, Link's age, the time of day, the day) | `place` and `change` for what is kept; `actors.spawn` for a preview; [save flags](storage.md#save-flags) for the conditions |
| **New items** | The campaign's own items, given and placed like the game's | [`item`](content.md) and `place` |

What the editors make is exported as the campaign's own data files (`patches/` and placements), so a released campaign
plays without them. Their first port is the Flame of Hope campaign,
whose base is a barebone campaign: its own saves and nothing else.

### Submods

A campaign is a mod of mods: **submods** are the mods it plays with, each a whole mod (its own `mod.toml`, code and
tests). **What the framework does not give, a campaign makes as a submod**: its own look, its editors, its items.

A submod is one of two kinds, and a campaign may have both:

| Kind | Where it is | For |
|---|---|---|
| **Inline** | In the campaign's own folder, under `mods/<name>/`, and shipped in its package | What belongs to this campaign alone: its look, its story's scripts, its tables |
| **Installed** | A mod of the player's mods folder (or the builder's mod store), found by its id | What several campaigns share, or a mod that is also played on its own: an editor, a library, an item pack |

The rules keep a campaign's mods from bleeding into other play, while still letting mods be shared:

- **A campaign names each of its submods in `dependencies`.** Each is looked for first **inline**, in the campaign's
  own `mods/`: when it is there, that copy is the one used, even if a mod of the same id is installed. A dependency that
  is not inline must be **installed** in the player's main mods folder. One found in neither keeps the campaign off
  (`missing`), as any dependency does.
- **Inline submods are the campaign's alone.** No other mod can use them: not a mod of the player's, not another
  campaign, not another campaign's submods. A dependency on an inline submod's id is met only by an installed mod of
  that id, never by the copy inside a campaign. An inline submod never loads outside its campaign. Two campaigns may
  each hold a copy of one id: each plays its own.
- **An installed submod is a mod like any other.** Outside a campaign it loads when the player has it on, and any mod
  may depend on it. That is how campaigns share an editor or a library.
- While a campaign is played, it and its submods load (inline and installed), with Longshot's own system mods, and the
  rest of the player's mods are held off (`campaign`).

A campaign template is the starting point
for a new campaign; **keep it updated** as this layout, these manifest fields and the development flow change.

The Flame of Hope campaign, for example, is laid out this way:

```
mod.toml               the campaign: [campaign], saves = "separate", dependencies = its submods
systems/, data/        its systems' code and their data (one folder an asset)
mods/enemy-editor/     inline for now (planned); installed once a second campaign shares it
mods/encounter-editor/ (planned, as the enemy editor)
```

- `Longshot.exe mod check` and `mod test` take each inline submod's folder alone. A folder below a mod's root with a
  `mod.toml` of its own is not that mod's: its files are not the parent's to check. A campaign packs its inline
  submods (`mods/<name>/`) with it.
- **Built:** installed submods, the campaign's hold on the other mods, and inline submods. The loader finds each
  `mods/<name>/` with a `mod.toml` in a campaign's folder, or in its package (unpacked at the start into the game
  folder's `modcache/packages/`), its id any, its folder not held to `mods/<owner>/<name>/`. Each is a row of its own
  in the Mods tab, marked as the campaign's, on with it until the player switches it off, its permissions asked and
  kept as any mod's. It loads only while its campaign is played; otherwise it is not loaded, and says so. `mod pack`,
  the content hash and the store take a campaign's inline submods with it, each as its own files would ship (its
  tests left out). An installed mod with the id of an inline submod is the player's own mod outside the campaign (its
  row, its switch, loaded as any mod); while the campaign is played, the campaign's inline copy is the one that loads
  and the installed copy is left out (the log names it).

### Data in the campaign's folder

A submod can be a **library for campaigns**: what it shows is data the campaign owns, not data shipped in the library.
The library declares a folder inside the campaign with `anchor` in its `mod.toml` (by convention `data`):

```toml
id = "mooki/screen-loader"
anchor = "data"                        # the campaign's own folder, not this mod's
```

`longshot/files` then reads from `<campaign folder>/data`: `files.json("main-screen.json")` reads the campaign's
`data/main-screen.json`. The mod's assets are read there too: `gfx.model`, `audio.load`, a billboard's and a UI node's
image, and the files its content module's declarations name (an item's icon, a map's model). What stays in the mod's own
folder is its code: its modules, its strings (`i18n/`), its shaders and its hook sites (`sites.toml`). So a system
written as a library (items, NPCs, maps) reads every file of the campaign it is played with. The loader resolves the anchor to the campaign that depends on the mod (named in its
dependencies directly or through another submod) at the start; a mod that is played with no campaign has no anchored
files, and its reads fail (`ContextError`). JSON modules still come from the mod's own folder: an import is compiled
into the mod, not read at run time.

The library's **content module** reads the same folder (`files.textSync("items/lantern.json")` is the campaign's
`data/items/lantern.json`), so a library can make a campaign's items, actors and placements from the campaign's data.
Its kept plan follows that data too: change a file of the campaign's anchored folder and the module runs again at the
next start.

A mod with an anchor therefore works both ways: installed globally as a dependency of another mod, or bundled as an
inline submod; the campaign it is played with supplies its data either way. **Two campaigns can share one library
mod**: the loader resolves the anchor to the campaign being played, so each shows its own `data/main-screen.json`.
`Longshot.exe mod check` cannot check literal paths of anchored reads against the library's folder, so it leaves them
to the game and to the mod's tests. In `mod test`, the fake game's campaign is the tested mod when it is one, else a campaign added beside
it (`game.addMod`): an anchored mod reads that campaign's folder whether it is the tested mod or one added beside it,
and an added mod's content module runs at the start as the game runs every mod's (its report is `content` on what
`addMod` returns), so a campaign's tests play its submods' items and placements.

A library that **mounts UI** should wait until the game is actually up before it reads the anchored data: hold off while
`state().loading` is true or `state().mode` is `"loading"`, and start at the title or in play (watch with
`update.on`). A read made during startup would otherwise fault before the campaign's files are in place, and the game
would show a mod error over the startup screen. Mounting after the game is up keeps the campaign's screen out of the
startup path entirely.

### The title screen module

The story row and a campaign's own title screen come from `game.titleMenu` (`setEntry`, `showCampaign`), which any mod
can use for its own title-screen choice: [the title screen](title-menu.md). A campaign declares its logo, video and
music in its `mod.toml` (`[campaign.titleScreen]`), and they show while it is the story played.

### Developing from the campaign folder

You can work on a campaign and its submods without installing anything into your mods folder. Keep the layout above and
work from the campaign's root:

```sh
Longshot.exe mod check .                       # the campaign's manifest and its own files
Longshot.exe mod check --types mods/<name>     # each inline submod, checked on its own
Longshot.exe mod test mods/<name>              # its tests, on the fake game
```

A submod with an `anchor` reads its files from the campaign's folder. Its tests bring that folder in beside the mod
with `game.addMod("../..")` (from `<campaign>/mods/<name>/`), so `files.json("main-screen.json")` finds the campaign's
`data/main-screen.json`. The check cannot see that folder and leaves literal anchored reads alone.

To **play** the same way, link the campaign and its submods as development mods (`LONGSHOT_DEV_MODS`, colon-separated
on Linux, `;` on Windows) and start the game with mod run on the one you are changing:

```sh
LONGSHOT_DEV_MODS="$PWD:$PWD/mods/<name>" Longshot.exe mod run "$PWD/mods/<name>"
```

`mod run` reloads that submod as you save it; a change to a `mod.toml` waits for the next start. The game asks you to
turn each development mod on and to accept its code — only you can answer those questions. Its permissions are the
run's: each development mod is granted what its manifest lists, so its content module runs at every start (the
unsafe tier only as you grant it in the game). Add every submod you are
working on to `LONGSHOT_DEV_MODS`; a folder below the campaign's `mods/` is a mod of its own, not part of the campaign's
own files. A development mod loads beside the campaign played even when the campaign does not name it in its
dependencies. This is what lets one screen library be developed against two different campaigns: point the dev mods at
the other campaign's root instead.

### Planned: extending entities, and behaviour in time

A campaign will be able to **extend** an entity: an existing actor, the game's or a copy, gets state and behaviour of
the campaign's without being replaced. The first use is a story told in time:

- **A campaign clock.** A count of days over the game's own hours, with events when a day or an hour starts, and a
  loop that brings the story back to its first day. The campaign decides what survives a loop: each campaign flag is
  kept or reset (`keep`).
- **Characters with a life in time.** An extended actor lists **variants**, each under a condition `when`
  (`{ day, from, to, flag, notFlag }`): another routine on the second day, another behaviour after dark, another
  place once a flag is set. Each variant is made at the start as a copy of the actor (its components, rows, tree and
  scripts). The runtime switches the instance at a condition's boundary, or the actor's scripted component changes what
  it does.
- **Routines by day.** A [schedule](content.md#a-schedule) for each day of the character's.
- **State of its own.** Values each extended actor keeps across the playthrough (met, a mood, a count), saved with the
  campaign's save.

None of this is for campaigns alone: a mod over the original story extends the game's actors with the same tables.
What it needs of the engine is schedules that depend on the day or a flag, and an actor event that names its placement
(the time of day is set from a script now: `game.setTime`).

## Testing

`game.modsTab.put({ mods })` gives the fake game a list, each mod's `page.campaign` its `{ title, description }`;
`game.modsTab.edits()` is what a story choice asks of the loader (`switch <id> on|off`, then `restartToApply`), and
`game.titleMenu` is the title's list ([the title screen](title-menu.md#testing)). The story row's own tests are
`game/mods/campaigns/test/`; the resolver's cases are `game/crates/api/vectors/resolve.json`'s "campaign:" ones.
