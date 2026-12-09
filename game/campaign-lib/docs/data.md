# A campaign's data API

Everything Flame of Hope adds to the game is **data** (`data/`), run by **systems** (`src/`, code). **Each asset is
one folder**, `data/<structure>/<id>/`: its JSON (`<structure>.json`), every file it uses (models, sounds, icons, made in
Blender and image tools) and its own sources (a `.blend`, the script that makes it). Moving, copying or deleting an
asset is moving, copying or deleting its folder. Each kind of data is a **structure** with a written API, so the
data and the systems can evolve apart.

| Structure | Files | API | Schema | Reader |
|---|---|---|---|---|
| item | `data/items/<id>/item.json` | [item.md](../../items/docs/item.md) | [game/mods/campaign-items/schemas/item.schema.json](../../items/schemas/item.schema.json) | `game/campaign-lib/src/items/item.ts` |
| shop | `data/shops/<id>/shop.json` | [shop.md](../../shops/docs/shop.md) | [game/mods/campaign-shops/schemas/shop.schema.json](../../shops/schemas/shop.schema.json) | `game/campaign-lib/src/shops/shop.ts` |
| minigame | `data/minigames/<id>/minigame.json` | [minigame.md](../../minigames/docs/minigame.md) | [game/mods/campaign-minigames/schemas/minigame.schema.json](../../minigames/schemas/minigame.schema.json) | `game/campaign-lib/src/minigames/minigame.ts` |
| npc | `data/npcs/<id>/npc.json` | [npc.md](../../npcs/docs/npc.md) | [game/mods/campaign-npcs/schemas/npc.schema.json](../../npcs/schemas/npc.schema.json) | `game/campaign-lib/src/npcs/npc.ts` (the NPCs submod) |
| quest | `data/quests/<id>/quest.json` | [quest.md](../../quests/docs/quest.md) | [game/mods/campaign-quests/schemas/quest.schema.json](../../quests/schemas/quest.schema.json) | `game/campaign-lib/src/quests/quest.ts` |
| dialog | `data/npcs/<npc>/dialog.json` (beside its NPC) | [dialog.md](../../dialogs/docs/dialog.md) | [game/mods/campaign-dialogs/schemas/dialog.schema.json](../../dialogs/schemas/dialog.schema.json) | `game/campaign-lib/src/dialogs/dialog.ts` |
| enemy | `data/enemies/<id>/enemy.json` | [enemy.md](../../battles/docs/enemy.md) | [game/mods/campaign-battles/schemas/enemy.schema.json](../../battles/schemas/enemy.schema.json) | `game/campaign-lib/src/battles/enemy.ts` |
| encounter | `data/encounters/<id>/encounter.json` | [encounter.md](../../battles/docs/encounter.md) | [game/mods/campaign-battles/schemas/encounter.schema.json](../../battles/schemas/encounter.schema.json) | `game/campaign-lib/src/battles/encounter.ts` |
| seek | `data/seeks/<id>/seek.json` | [seek.md](../../minigames/docs/seek.md) | [game/mods/campaign-minigames/schemas/seek.schema.json](../../minigames/schemas/seek.schema.json) | `game/campaign-lib/src/minigames/seek.ts` (the minigames submod) |
| pickup | `data/pickups/<id>/pickup.json` | [pickup.md](../../pickups/docs/pickup.md) | [game/mods/campaign-pickups/schemas/pickup.schema.json](../../pickups/schemas/pickup.schema.json) | `game/campaign-lib/src/pickups/pickup.ts` |
| finale | `data/finale/<id>/finale.json` | [finale.md](../../finale/docs/finale.md) | [game/mods/campaign-finale/schemas/finale.schema.json](../../finale/schemas/finale.schema.json) | `game/campaign-lib/src/finale/finale.ts` |
| scene | `data/scenes/<id>/scene.json` | [scene.md](../../scenes/docs/scene.md) | [game/mods/campaign-scenes/schemas/scene.schema.json](../../scenes/schemas/scene.schema.json) | `game/campaign-lib/src/scenes/scene.ts` |
| start | `data/start/start.json` (one) | [start.md](../../start/docs/start.md) | [game/mods/campaign-start/schemas/start.schema.json](../../start/schemas/start.schema.json) | `game/campaign-lib/src/start/start.ts` |
| rig | `data/enemies/<id>/rig.json` (written by `game/campaign-lib/tools/export_rig.py`) | [rig.md](../../rigs/docs/rig.md) | [game/campaign-lib/schemas/rig.schema.json](../../rigs/schemas/rig.schema.json) | `game/campaign-lib/src/rigs/rig.ts` |
| map | `data/maps/<id>/map.json`, its scene `map.glb` (made in Blender: `game/mods/campaign-maps/tools/export_map.py`) | [map.md](../../maps/docs/map.md) | [game/mods/campaign-maps/schemas/map.schema.json](../../maps/schemas/map.schema.json) | `game/campaign-lib/src/maps/map.ts` |
| gimmicks | `data/maps/gimmicks.json` (one) | [map.md#gimmicks](../../maps/docs/map.md#gimmicks) | [game/mods/campaign-maps/schemas/gimmicks.schema.json](../../maps/schemas/gimmicks.schema.json) | `game/campaign-lib/src/maps/gimmicks.ts` |
| bones | `data/enemies/<id>/bones.json` (written by `game/mods/campaign-battles/tools/export_bones.py`) | [bones.md](../../battles/docs/bones.md) | [game/mods/campaign-battles/schemas/bones.schema.json](../../battles/schemas/bones.schema.json) | `game/campaign-lib/src/battles/bones.ts` |

Flags: a structure names the campaign's own flags as `:name` (letters, digits, `.`, `_`, `-`, up to 64) and the game's by their names. The campaign's are kept
with the playthrough (`src/state/flags.ts`: the mod's save data, key `flags`); a flag never set reads 0. The
debug page lists every one the data names, with a switch.

## The rules every structure follows

- **A file names its structure and version first**: `"format": "flame.<structure>/<version>"`.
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
