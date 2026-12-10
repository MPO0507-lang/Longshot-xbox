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

- **A file names its structure and version first**: `"format": "flame.<structure>/<version>"`.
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
