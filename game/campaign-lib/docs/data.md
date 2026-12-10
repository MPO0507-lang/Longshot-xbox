# A campaign's data API

Everything a campaign adds to the game is **data** (its `data/` folder), run by **systems** (the system mods and
this shared package, code). The examples here are Flame of Hope's. **Each asset is
one folder**, `data/<structure>/<id>/`: its JSON (`<structure>.json`), every file it uses (models, sounds, icons, made in
Blender and image tools) and its own sources (a `.blend`, the script that makes it). Moving, copying or deleting an
asset is moving, copying or deleting its folder. Each kind of data is a **structure** with a written API, so the
data and the systems can evolve apart.

| Structure | Files | API | Schema | Reader |
|---|---|---|---|---|
| item | `data/items/<id>/item.json` | [item.md](../../mods/campaign-items/docs/item.md) | [game/mods/campaign-items/schemas/item.schema.json](../../mods/campaign-items/schemas/item.schema.json) | `game/campaign-lib/src/items/item.ts` |
| shop | `data/shops/<id>/shop.json` | [shop.md](../../mods/campaign-shops/docs/shop.md) | [game/mods/campaign-shops/schemas/shop.schema.json](../../mods/campaign-shops/schemas/shop.schema.json) | `game/campaign-lib/src/shops/shop.ts` |
| minigame | `data/minigames/<id>/minigame.json` | [minigame.md](../../mods/campaign-minigames/docs/minigame.md) | [game/mods/campaign-minigames/schemas/minigame.schema.json](../../mods/campaign-minigames/schemas/minigame.schema.json) | `game/campaign-lib/src/minigames/minigame.ts` |
| npc | `data/npcs/<id>/npc.json` | [npc.md](../../mods/campaign-npcs/docs/npc.md) | [game/mods/campaign-npcs/schemas/npc.schema.json](../../mods/campaign-npcs/schemas/npc.schema.json) | `game/campaign-lib/src/npcs/npc.ts` (the NPCs submod) |
| quest | `data/quests/<id>/quest.json` | [quest.md](../../mods/campaign-quests/docs/quest.md) | [game/mods/campaign-quests/schemas/quest.schema.json](../../mods/campaign-quests/schemas/quest.schema.json) | `game/campaign-lib/src/quests/quest.ts` |
| dialog | `data/npcs/<npc>/dialog.json` (beside its NPC) | [dialog.md](../../mods/campaign-dialogs/docs/dialog.md) | [game/mods/campaign-dialogs/schemas/dialog.schema.json](../../mods/campaign-dialogs/schemas/dialog.schema.json) | `game/campaign-lib/src/dialogs/dialog.ts` |
| enemy | `data/enemies/<id>/enemy.json` | [enemy.md](../../mods/campaign-battles/docs/enemy.md) | [game/mods/campaign-battles/schemas/enemy.schema.json](../../mods/campaign-battles/schemas/enemy.schema.json) | `game/campaign-lib/src/battles/enemy.ts` |
| encounter | `data/encounters/<id>/encounter.json` | [encounter.md](../../mods/campaign-battles/docs/encounter.md) | [game/mods/campaign-battles/schemas/encounter.schema.json](../../mods/campaign-battles/schemas/encounter.schema.json) | `game/campaign-lib/src/battles/encounter.ts` |
| seek | `data/seeks/<id>/seek.json` | [seek.md](../../mods/campaign-minigames/docs/seek.md) | [game/mods/campaign-minigames/schemas/seek.schema.json](../../mods/campaign-minigames/schemas/seek.schema.json) | `game/campaign-lib/src/minigames/seek.ts` (the minigames submod) |
| pickup | `data/pickups/<id>/pickup.json` | [pickup.md](../../mods/campaign-pickups/docs/pickup.md) | [game/mods/campaign-pickups/schemas/pickup.schema.json](../../mods/campaign-pickups/schemas/pickup.schema.json) | `game/campaign-lib/src/pickups/pickup.ts` |
| finale | `data/finale/<id>/finale.json` | [finale.md](../../mods/campaign-finale/docs/finale.md) | [game/mods/campaign-finale/schemas/finale.schema.json](../../mods/campaign-finale/schemas/finale.schema.json) | `game/campaign-lib/src/finale/finale.ts` |
| scene | `data/scenes/<id>/scene.json` | [scene.md](../../mods/campaign-scenes/docs/scene.md) | [game/mods/campaign-scenes/schemas/scene.schema.json](../../mods/campaign-scenes/schemas/scene.schema.json) | `game/campaign-lib/src/scenes/scene.ts` |
| start | `data/start/start.json` (one) | [start.md](../../mods/campaign-start/docs/start.md) | [game/mods/campaign-start/schemas/start.schema.json](../../mods/campaign-start/schemas/start.schema.json) | `game/campaign-lib/src/start/start.ts` |
| rig | `data/enemies/<id>/rig.json` (written by `game/campaign-lib/tools/export_rig.py`) | [rig.md](rig.md) | [game/campaign-lib/schemas/rig.schema.json](../schemas/rig.schema.json) | `game/campaign-lib/src/rigs/rig.ts` |
| map | `data/maps/<id>/map.json`, its scene `map.glb` (made in Blender: `game/mods/campaign-maps/tools/export_map.py`) | [map.md](../../mods/campaign-maps/docs/map.md) | [game/mods/campaign-maps/schemas/map.schema.json](../../mods/campaign-maps/schemas/map.schema.json) | `game/campaign-lib/src/maps/map.ts` |
| gimmicks | `data/maps/gimmicks.json` (one) | [map.md#gimmicks](../../mods/campaign-maps/docs/map.md#gimmicks) | [game/mods/campaign-maps/schemas/gimmicks.schema.json](../../mods/campaign-maps/schemas/gimmicks.schema.json) | `game/campaign-lib/src/maps/gimmicks.ts` |
| bones | `data/enemies/<id>/bones.json` (written by `game/mods/campaign-battles/tools/export_bones.py`) | [bones.md](../../mods/campaign-battles/docs/bones.md) | [game/mods/campaign-battles/schemas/bones.schema.json](../../mods/campaign-battles/schemas/bones.schema.json) | `game/campaign-lib/src/battles/bones.ts` |

A structure with no row here (a carriable, a prop, a map edit, a cinematic, the quest log's names) is in its own
system's docs.

Flags: a structure names the campaign's own flags as `:name` (a letter, then letters, digits, `.`, `_`, `-`, up to 64)
and the game's by their names. The campaign's are kept with the playthrough by the flags mod
([its README](../../mods/campaign-flags/README.md); each system reads and sets them through `src/flags/client.ts` of this
package); a flag never set reads 0. The campaign's debug page lists the ones its data names, with a switch.

## The rules every structure follows

- **A file names its structure and version first**: `"format": "<structure>/<version>"`, a prefix before it or not
  (`quest/4`, `flame.quest/4`, a campaign's own `myth.quest/4`: [The format's prefix](#the-formats-prefix)).
- **What reads the data**: the game, as it starts (each system's content module and entry), and a mod's tests
  (`mod test`, over a campaign beside it or a small one of the tests'). A mistake is said there, with the file, the
  place in it and why. `mod check` checks code and manifests: it does not read a campaign's data.
- **The reader is the reference.** The structure's reader (`game/campaign-lib/src/<system>/<structure>.ts`) reads a file into the structure's type, fills
  its defaults, and refuses a broken file with the file, the path inside it and why (`data/items/x.json at
  tiers[1].upgrade.cost.rupees: wants at most 9999`). The JSON Schema says the same for editors (VS Code checks a file
  that names it with `"$schema"`... or through `.vscode/settings.json`'s `json.schemas`).
- **Unknown fields are refused**, so a typo is caught where it is made. A field starting with `x-` is the author's
  own note, never read.
- **Evolving a structure**:
  - *Adding* an optional field (with a default that keeps old files meaning what they meant) keeps the version.
    Document it in the structure's page under its version with the date.
  - *Breaking* (renaming or removing a field, changing what a value means, making a field required) makes a new
    version `n + 1`. The reader keeps `migrate[n]`, which turns a version-n file into version n + 1, so every old file
    still reads; the page lists the change and the migration. Old files can be rewritten at leisure.
  - A file of a newer version than the systems know is refused with "update them": never half-read.
- **Ids**: the campaign's ids are lower-case words joined by `-` (`ember-blade-2`), unique among the structure's files;
  in the game they become their words capitalised and joined (`EmberBlade2`, at most 24 letters). The game's own names
  (`Weapon_Sword_Kokiri`) are written as the game writes them, and only as names: no file of the game is ever copied
  into this repository.
- **Texts** are one text for every language, or `{ "en": "...", "fr": "..." }` with English first, the language a
  missing one falls back to.
- **Paths** name the asset's own files, from its folder (`icons/tier-1.png` in `data/items/ember-blade/item.json`): no
  `..`, so an asset never reaches into another's folder. A file named and missing is an error at the start, said with
  the asset.

## The format's prefix

A file's `format` is its structure and version, and may have one word and a dot before them. The word says whose the
file is and nothing else: the reader reads the structure and the version.

| Written | Read |
|---|---|
| `"format": "quest/4"` | Everywhere: in any campaign, and by a mod used with no campaign |
| `"format": "flame.quest/4"` | Everywhere too. `flame` is the toolbox's own word: the exporters write it (a rig, a map's look pieces, a cinematic), the examples and Flame of Hope's files have it |
| `"format": "myth.quest/4"` | In the campaign whose settings give `myth` as its prefix. In another campaign it is refused, saying how to write it |

**A campaign sets its own prefix** in its settings, one optional file of its data folder,
`data/campaign/campaign.json` ([schema](../schemas/campaign.schema.json)):

```json
{ "format": "campaign/1", "prefix": "myth" }
```

`prefix` is a lower-case word (letters, digits, `-` between words, at most 24). The settings' own format is written
as any file's: `campaign/1`, `flame.campaign/1`, or with the prefix the file gives (`myth.campaign/1`). A campaign
with no settings file has no prefix of its own: its files are written bare or with `flame.` (Flame of Hope has none:
its files say `flame.<structure>/<version>` and read as they always did).

**A mod used with no campaign** has no data folder to read, so no file and no prefix; what it reads through its API
or a test (a structure handed to its reader) is taken bare or with `flame.`.

Where it is checked: each system mod reads the settings once, before its first data file. Its content module reads
them at the game's start; its entry reads them with its data (`loadData`), and a file an entry reads before that is
taken with any prefix (the content stage has checked the same files). A file keeps its prefix through a migration:
only the version moves. The JSON Schemas take a format with any one prefix (an editor does not know the campaign's);
the reader is the one that refuses another campaign's word.

The code: `src/data/format.ts` (the format's parts, the prefixes read; no game module) and `src/data/read.ts`
(`readFile`, `readSettings`). A reader that checks its format by hand (a cinematic, a map's look pieces) asks
`formatRefused(value, "<structure>", <version>)`.

## Living without a sibling

Every system mod is optional to the others: a mod names each sibling it reaches as an optional dependency
(`"? <id> >= <version>"` in its `mod.toml`) and asks `src/data/siblings.ts` before it reaches one. A sibling that is
not in the game switches off the features that reach it, and only those; the mod's README has the table (sibling,
the feature it adds, what happens without it).

| Call | What |
|---|---|
| `there(MODS.hud, "the wave's line")` | Whether the sibling is in this game (Longshot's `hasMod`: it answers before the sibling runs, in a content module too). When it is not: `false`, and one line in the mod's log, once a feature: `hud is not here: the wave's line is off` |
| `await reach<Hud>(MODS.hud, "the wave's line")` | The sibling's exports (Longshot's `load`), or `null` when it is not in the game (the same line, once) or does not run. In `src/data/reach.ts`, apart from the rest: it imports `longshot/mods`, which a content module may not, and `siblings.ts` is a content module's too |
| `wants(at, MODS.shops, "a keeper's sale")` | A data file asks, at `at`, for something of the sibling. With the sibling there: nothing. Without it the file is refused as any broken file is, naming the file, the field and the mod to add: `data/npcs/smith/npc.json at sells: asks for a keeper's sale: the shops mod (<its id>) is not in this game` |
| `inGame(id)`, `missing(id, what)` | The bare question with no line said, and `wants`' message for a reader that fails its own way |

The rule for data: a file that asks for a missing sibling's feature is refused by name, never read with the field
dropped; a file that does not ask reads as before. What needs no sibling keeps working: an item of the game's own
(`Item_DekuNut`) is given, sold and found with no items mod; only a campaign tier (`ember-blade-1`) asks for it.

The flags are optional too: with no flags mod every campaign flag (`:name`) reads unset and a set is refused, said
once in the log, so a mod runs and keeps nothing ([the flags' README](../../mods/campaign-flags/README.md)). The game's own
flags read as always.

On a Longshot from before `hasMod`, `there` cannot ask: every sibling is taken as there, as when each was required.

A test that reads data with no game started (a reader's own test) says which siblings it takes as there:
`assumeSiblings("all")`, or a list of ids (`assumeSiblings(null)` asks the game again).

In a test, a sibling is absent when the test does not add it (`game.addMod`); for a system mod of Longshot's own,
`game.systemMod("<name>", { absent: true })`: each mod's `test/absent.ts` does the one or the other (`absent(game,
"flags", "items")`, before the game's first frame). Each mod has one test a sibling absent, and one with every
sibling absent (`test/siblings.test.ts`). The helper itself is tested in `game/mods/campaign-flags/test/siblings.test.ts`.
