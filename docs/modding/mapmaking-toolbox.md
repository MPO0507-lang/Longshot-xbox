# The Mapmaking toolbox

The Mapmaking toolbox is a set of system mods with which a [campaign](campaigns.md) is made of **data alone**: maps,
items, characters and their days, talks, quests, shops, minigames, battles, scenes, a beginning and an ending. A
campaign that uses it has no code: it names the toolbox's mods in its manifest and holds a `data/` folder that they
read. It is for map makers and story writers who work in Blender and in JSON files, not in TypeScript.

It was made with, and is played by, Flame of Hope: an original campaign (a village, a mine, a forge, nine villagers,
four quests, a dive minigame, two enemies), whose systems these mods were before they moved into Longshot. Its names
appear in the mods' docs as the examples.

This page is the map: what each piece is, how they fit, and where to read on. Each mod's own folder has its README,
its data's API page, its JSON Schema and, for most, a tutorial.

## A campaign made of data

```toml
# mod.toml: the whole campaign's manifest
id = "you/your-story"
name = "Your Story"
version = "0.1.0"
saves = "separate"                      # it plays in saves of its own
dependencies = [                        # the toolbox mods it uses, and no other code
  "system/campaign-core", "system/campaign-flags", "system/campaign-maps",
  "system/campaign-npcs", "system/campaign-dialogs", "system/campaign-start",
]

[campaign]
title = "Your Story"
```

```
your-story/
  mod.toml
  data/
    start/start.json                    where a new game begins
    maps/harbour/map.json, map.glb      a map made in Blender, exported
    npcs/ferryman/npc.json              a character and its day
    npcs/ferryman/dialog.json           what it says
    finale/ending/finale.json           the credits, rolled once a flag the campaign names is set
    campaign/campaign.json              optional: the campaign's settings (its formats' own prefix)
```

```json
{
  "format": "finale/3",
  "id": "ending",
  "when": ":FerryTaken",
  "credits": {
    "seen": ":CreditsSeen",
    "pages": [{ "title": "Your Story", "lines": [{ "en": "Thank you for playing" }] }]
  }
}
```

(`finale/ending/finale.json`: the credits roll once the campaign flag `:FerryTaken` is set, whoever sets it: a talk, a
quest's step, a scene. A name with no `:` is one of the game's own flags, only read. A finale needs
`system/campaign-finale` among the dependencies.)

Each toolbox mod is **anchored** at the played campaign's `data/` folder (`anchor = "data"` in its manifest): it reads
whichever campaign names it, ships no campaign's data, and with no campaign played it reads nothing and does nothing.
One folder is one asset: its JSON beside its files (models, sounds, icons, its Blender source). Every file names its
structure and version first, a broken file says where and why, and an older version is read through a migration
(`game/campaign-lib/docs/data.md`). The format is written one of three ways: bare (`"format": "item/1"`), with the
default word (`flame.item/1`, as Flame of Hope's files are), or with a prefix of the campaign's own (`myth.item/1`)
once its optional settings file gives one (`data/campaign/campaign.json`:
`{ "format": "campaign/1", "prefix": "myth" }`).

## The mods

| Mod (`system/campaign-<name>`) | What it adds | Its data | Reaches | Without them |
|---|---|---|---|---|
| `flags` | The campaign's own flags, kept with the playthrough; every other mod keeps its state through it | none (any `:name`) | none | it reaches none: it runs alone |
| `hud` | The one place the mods draw their lines over the game (a wave's count, a round's clock) | none | none | it reaches none: it runs alone |
| `maps` | Maps modelled in Blender and built in the game's textures by name; arrivals, exits, seams between maps, chests, struck rocks, eye switches, lights, music; edits of the game's own maps | `maps/<id>/map.json` + `map.glb`, `props/`, `mapedits/` | flags, items, pickups, shops | it makes and runs its maps alone. Without flags, nothing stays done (a chest gives again, an exit that opens on a flag stays shut); a scene that lays a pickup, a shelf or a campaign item without that mod is refused by name |
| `items` | Items with tiers, each its own model drawn over the game's actor (in hand, sheathed, in the item-get); upgrades; items given by an amiibo | `items/<id>/item.json` | flags | it plays its items alone. Without flags, an upgrade that waits for a campaign flag cannot be had, and the debug page says why |
| `pickups` | Things lying in a map until taken, given as an item of the game's or a campaign tier | `pickups/<id>/pickup.json` | flags, items | a pickup of one of the game's items lies and is taken. Without flags, a taken pickup lies there again after a load; without items, a pickup that gives a tier is refused by name as the game starts |
| `npcs` | Characters with a day: where each stands by the hour, the walks between its places, its pose, its sounds, its reactions to an item shown; or one of the game's own characters taken where it stands, only what its file states changed (its name, its whole day) | `npcs/<id>/npc.json` | flags, items, maps, minigames, start | it makes and keeps NPCs in the game's own maps. Without flags, every `while` reads unset; without start, they spawn at once; an NPC whose day is in a campaign map, who hides in a seek, or whose talk names a shop or a minigame is refused by name without that mod |
| `dialogs` | Talks through the game's own Talk prompt and message box: questions, item-gets in a talk, a keeper's sale, a prize told by a minigame's host; a talk of ours for one of the game's own characters | `npcs/<npc>/dialog.json` | flags, items, maps, minigames, npcs, quests, shops | it starts alone and gives the game's characters taken (`takes`) their talk; a new character's dialog is refused by name without npcs. A trigger on a quest's step without quests, on a round won without minigames, or on a tier without items, is refused by name; without flags, what was said is not kept |
| `quests` | Quests in the game's own quest log: steps done in a talk or by themselves, steps gone past, a carried object brought to someone | `quests/<id>/quest.json`, `carriables/` | flags, items, maps, npcs | it puts its quests in the game's quest log, with steps on the game's own flags, items and rupees. Without flags, no progress is kept and no step is done; a step with a campaign NPC without npcs, a tier without items, or a carriable without maps, is refused by name |
| `quest-log` | The game's quest log under the campaign's name | `quest-log/quest-log.json` | none | it reaches none: it runs alone |
| `shops` | A keeper selling in its talk; a shelf whose goods lie in the map; stock and conditions | `shops/<id>/shop.json` | flags, items | it starts and gives what is bought, but never sells by itself: a keeper's sale is a talk of the dialogs mod, a shelf is laid by the maps mod. Without flags, a stock never runs out; without items, a shop of the game's own items sells as ever and an offer of a tier is refused by name |
| `minigames` | Rounds with a host, a fee, a clock and prizes (a dive for thrown rupees); hide and seek | `minigames/<id>/minigame.json`, `seeks/` | flags, hud, items, maps | it plays rounds in the game's own maps or from where Link stands, with prizes of the game's items. Without flags, wins are not counted and the seeks are off; without the HUD, no line; a round in a campaign map without maps, or a tier for a prize without items, is refused by name |
| `battles` | Enemies modelled and rigged in Blender (by parts or by bones); encounters in arenas, in waves | `enemies/<id>/enemy.json` (+ rig or bones), `encounters/` | flags, hud, items, maps | it plays encounters in the game's own maps, with prizes of the game's items. Without flags, a win is not kept; without the HUD, no wave line; an arena in a campaign map without maps, or a tier for a prize without items, is refused by name |
| `scenes` | Shots played when a flag rises in a map: the camera, a character acting, art and sound, skippable | `scenes/<id>/scene.json` | cinematics (required), flags, items, maps, npcs | it needs cinematics (a scene is a cinematic played) and nothing else: scenes play in the game's own maps. Without flags, no scene plays; without npcs, a shot's NPC plays nothing; a scene in a campaign map without maps is refused by name |
| `cinematics` | The cinematic format and its player, exported from Blender | a cinematic file a scene or a finale names | none | it reaches none: it runs alone |
| `start` | Where and when a new game begins, and what of the game's opening is skipped | `start/start.json` | flags, maps | it hands the game the opening's skips. Without flags, the beginning plays again at each load; without maps, the game's own start is used and a start that names an arrival is refused by name |
| `finale` | The credits that roll once a flag the campaign names is set (its own, or one of the game's) | `finale/<id>/finale.json` | flags | the credits are read, checked and rolled from the debug page. Without flags, they never roll by themselves and nothing is kept |
| `core` | The systems' data checked against each other at the start; the debug page of the campaign's flags | none | every system, each optional | it reads and checks only the systems that are in the game, and its debug page lists only their flags |

**When one of flags, hud, cinematics or quest-log is the one missing**: with no `flags` mod every other mod runs and
keeps nothing: each flag reads unset, a set is refused and said once in the asking mod's log, so nothing is
remembered across a load. With no `hud` mod a battle's wave and a round's clock are not shown, the battle and the
round play. `cinematics` is named by the scenes alone, which do not load without it. `quest-log` is named by no one:
without it the game's quest log keeps its own name.

"Reaches" is a call into another toolbox mod while the game runs, or a thing of the other's that must exist in the
game. Each mod reads the others' data structures with its own copy of the shared readers, so reading never needs a
sibling. **Without them** is what the mod does when a campaign does not name the siblings it reaches
([Works alone](#works-alone)). Each mod's README has the whole table ("Works alone / with").

```
   A <-- B : B reaches A, and runs without it (optional).   A <== B : B does not load without A (required).

   flags <------ every mod but hud, cinematics and quest-log (each keeps its state here)
   hud <-------- battles, minigames
   items <------ pickups, shops, maps, npcs, quests, dialogs, scenes, battles, minigames
   maps <------- start, npcs, quests, dialogs, scenes, battles, minigames
   pickups <---- maps (it lays them in its maps)
   shops <------ maps (a shelf), dialogs (a keeper's sale)
   npcs <------- dialogs, quests, scenes
   quests <----- dialogs
   minigames <-- dialogs, npcs
   start <------ npcs
   cinematics <== scenes                  (the one required pair)
   core: every system optional; it reads and checks those in the game
   flags, hud, cinematics, quest-log reach no one
```

## Works alone

Every toolbox mod can be the only one a campaign names (the scenes with the cinematics). In plain words:

- **It starts and runs.** A missing sibling is never a fault: the mod loads, reads its data and plays what it can.
- **It says once what is off.** One line in its log for each feature that reaches a missing sibling
  (`hud is not here: the wave's line is off`).
- **Data that asks for the missing feature is refused by name**, as the game starts, never read with the thing
  dropped: `start/start.json at arrive: asks for an arrival in the campaign map "harbour": the maps mod
  (system/campaign-maps) is not in this game`. The line names the file, the field and the mod to add.
- **The game's own things keep working.** A pickup, a prize or a shop's offer of one of the game's items needs no
  items mod; an encounter, a round, an NPC or a scene in one of the game's own maps needs no maps mod. Only a
  campaign's own tier or map asks for its mod.
- **Alone is not always useful alone.** The shops give what is bought but sell only through a talk (dialogs) or a
  shelf (maps); a dialog is an NPC's, so the dialogs read none without the npcs; with no flags mod nothing is
  remembered across a load. The table's last column says which.

A mod asks whether a sibling is there with `hasMod(id)` before it reaches it, and each one's tests play it without
each sibling and truly alone (`test/siblings.test.ts` in each mod that reaches one; the core's `test/alone.test.ts`).

## What Longshot gives them (the base)

- **A campaign made of system mods is played whole in the fake game**: the system mods a tested mod names start in
  dependency order, anchored at the campaign, their content modules run; a test reaches each one's log, store and
  content report, can stand in for one (`game.fakeMod`) or say this build has none (`game.systemMod(name, { absent: true })`).
- **A played campaign's system mods count in its save profile**: their saved flags are taken. The save folder is
  named by the campaign alone: adding or dropping a toolbox mod does not move a player's saves.
- **`hasMod(id)`**: whether a mod loads in this run, asked before it runs (a content module asks too): how a mod
  switches off what needs a sibling that is not there. A manifest names such a sibling optional (`"? <id>"`).
- **The format's prefix**: a data file's format is read bare, with the default word (`flame.`) or with the prefix the
  played campaign's settings give; another campaign's prefix is refused, saying how to write it.
- **`game/campaign-lib`** (`@longshot/campaign-lib`): the data API's reader and each system's structures, names and
  helpers; `vendor.py` builds it and copies into each mod the files it reaches. A mod never loads another mod's code.

## The Blender side

Maps, props, items, enemies and cinematics are made in Blender and exported by the mods' own tools (each mod's
`tools/`: the maps' exporter and kits, the battles' rig and bone exporters, the cinematics' exporter). The **catalog**
(`game/campaign-tools/catalog`) shows the game's own models, materials and maps in Blender as an asset library, made
on the map maker's PC from their own game, so a map places the game's actors and uses its textures by name. Nothing of
the game is shipped or committed.

## Try all of it together

The branch `feat/campaign-modful` is the **full toolbox testbench**: the base and every mod. Build a runtime from it
and link a campaign in as a development mod (`LONGSHOT_DEV_MODS=<the campaign's folder>`); or test a campaign with no
game at all: `longshot-builder mod test <the campaign's folder>` plays it in the fake game with the system mods beside it.

## The pull requests

One theme, one pull request a piece, each on the base so it shows only its own folder:

- **Mapmaking toolbox: the base** (a campaign made of system mods; the shared package)
- **Mapmaking toolbox: Flags**, **HUD**, **Maps**, **Items**, **Pickups**, **NPCs**, **Dialogs**, **Quests**,
  **Quest Log**, **Shops**, **Minigames**, **Battles**, **Scenes**, **Cinematics**, **Start**, **Finale**, **Core**
  (one each, `game/mods/campaign-<name>`)
- **Mapmaking toolbox: the catalog** (Blender tools, `game/campaign-tools/catalog`)
- **Mapmaking toolbox: overview** (this page)

Each mod's pull request says what it is, what Flame of Hope does with it, its capabilities, its interactions with the
others, how it was validated alone and together, its code review and its documentation.
