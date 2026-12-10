# Item (`flame.item/1`)

An item of the campaign and its **upgrade path**. It is built on one of the game's items (`from`: what it does, which
pause-menu slot it goes in) and climbs **tiers**: each tier is an item of its own in the game, with its name, icon,
stats, look, animations and effects. An upgrade gives the next tier in place of the one before.

The examples here are Flame of Hope's own items (the Ember Blade and its three tiers, the Frost Slingshot, the Tux
Mask, the Sun Pearl, the Goron Ember, the Star Iron): another campaign writes its own in `data/items/<id>/item.json`,
with the same fields. The names that start with a capital (`Weapon_Sword_Kokiri`, `Item_DekuNut`) are the game's own;
those in lower case with `-` are the campaign's ids. Every path in an `item.json` is written from the item's own
folder (`icons/tier-1.png` is `data/items/ember-blade/icons/tier-1.png`), and every file it names must be there: the
start refuses the item otherwise, with the file's name.

```json
{
  "format": "flame.item/1",
  "id": "ember-blade",
  "kind": "weapon",
  "from": "Weapon_Sword_Kokiri",
  "tiers": [
    { "id": "ember-blade-1", "name": { "en": "Ember Blade", "fr": "Lame de braise" }, "icon": "icons/tier-1.png",
      "stats": { "damage": 1.25 } },
    { "id": "ember-blade-2", "name": "Flame Blade", "stats": { "damage": 1.75 },
      "upgrade": { "cost": { "rupees": 100, "items": { "Item_DekuNut": 5 } } } }
  ]
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"item/1"`, a prefix before it or not | required | The structure and its version: bare, with the toolbox's word (`"flame.item/1"`, as in these pages) or with your campaign's own prefix ([the format's prefix](../../../campaign-lib/docs/data.md#the-formats-prefix)) |
| `id` | id | required | The item's id (its tiers have their own) |
| `kind` | `weapon`, `shield`, `tool`, `material`, `key` | required | What it is, for the systems that treat kinds apart |
| `from` | game name | required | The game's item it is built on |
| `slot` | `shared`, `none`, `own` | `shared` | `shared`: in `from`'s pause-menu slot (the menu shows the tier Link has); `none`: no slot; `own`: a place of its own in the item selector (L1, `content.item.independentSlot`), chosen there and used with ZL or ZR as `use` says (Flame of Hope's Sun Pearl took the slot of a game item instead, Zelda's Letter's: a tier's `takes`) |
| `use` | `game`, `own` | `game` | With `slot: "own"`, how ZL or ZR uses it once chosen: `game`, the game's own use of `from` (a trade item: the game holds it up and plays the show of the character before Link that wants its type, its dialog's `when.shown`, or "This doesn't seem useful here..."; the Sun Pearl's, as Zelda's Letter, which it takes over: a tier's `takes`); `own`, the campaign's show (`game/mods/campaign-items/src/show.ts`: held up in a glow, the NPCs near reacting, their `reacts`) |
| `shown` | path | none | With `use: "own"`: a sound of its folder played as Link shows it |
| `mesh` | `.glb`/`.gltf` path | | The look of every tier with none of its own (a Blender export) |
| `mount` | `{ yaw, pitch, roll, offset }` | all 0 | How a tier's mesh sits on the game's item it is drawn over: turned (degrees, the game's yaw, pitch and roll) and moved (`offset`, metres in the item's own axes); with `bone`, on that bone |
| `sheathed` | `{ mount, hand, within }` | none (`mount` serves every place) | The item's other place on Link, its sheath on his back: there the tier's mesh sits by this `mount` instead. The item is in his hand while the point `mount` puts the mesh's origin at (its grip) is within `within` metres (0.01 to 1) of his `hand` bone (one of Link's bones: `weapon` for his right hand's), sheathed when farther; drawn while his pose is not known. Not with `bone`. The Ember Blade: both places `{ "pitch": -90 }` with no offset (fitted in the game: its `x-mount` says how) |
| `bone` | one of Link's bones (`head`, `neck`, `spine`, `hips`, `handR`, ...: Longshot's names for them) | none | For what Link wears (a mask: a head armor), whose actor stands at his feet: the mesh goes on this bone of his, placed each frame from his pose (`game/mods/campaign-items/src/mount.ts` `onBone`). The head's axes: x up, y ahead (the Tux Mask's mount turns the mesh's up and face onto them: yaw -90, pitch 90) |
| `tiers` | list of 1 to 8 tiers | required | The upgrade path, first to last |
| `amiibo` | list of 1 to 64 figures | none | The figures that give the first tier when the player holds one to the reader (below) |

### A tier

| Field | Type | | What |
|---|---|---|---|
| `id` | id | required | The tier's id; in the game, its item's (`ember-blade-2` → `EmberBlade2`) |
| `game` | game name | | The game's own item this tier is (`Item_Sword_Biggoron`): none is made, the game's is given and taken, with its own name, texts and icon (`description`, `getMessage`, `icon` are then refused) |
| `takes` | game name | | The game's own item this tier **takes over** (`Item_ZeldaLetter`): the game's item is given and taken, with its enum, its slot, its use (ZR) and its get demo. Only what the tier states is changed while the campaign is played: `name` (the game's label `<actor>_Name`, and the get box's `_GetMessage` too when no `getMessage` is stated, so the box says the new name), `description` (`_Caption`, `_GetCaption`), `getMessage` (`_GetMessage`), `icon` (the icon file of the actor's name), `model` (its look). A field left out keeps the game's: a tier that states only a `model` changes the look and nothing else (no `name` is needed then). One tier takes over a game item: a second one taking the same is refused at the start, by name. No `mesh`, `actor`, `animations`, `effects` or `shot`: the game draws it; the item's `slot` is not `own` and it has no `mesh` |
| `model` | `{ gltf, from, wears?, skin? }` | | Its look made one of the game's models, a taken item's or a new one's, never with `mesh` (the game draws it lying, in hand, held up and in the menu; nothing is drawn over it). `game/mods/campaign-items/tools/game_model.py` writes it from the tier's make.py, in Zelda's Letter's plain material, its middle on the letter's bone. Longshot's `model({ gltf, from })`: the Blender export `gltf` drawn in the material of the game model `from` (an actor's name, or `<project>.<fmdb>`; `wears`, the texture whose shape it takes when `from` has several), with `skin`'s PNGs for that material's textures (by texture name) |
| `guide` | `{ name, text }` | | With `takes`: its equip card (the card the game shows as the item is put on a button): the game's action guide entry `name` (the game's own guide name for the item, `ZeldaLetter`; `LayoutMsg/ActionGuide_00.msbt`), its title the tier's `name` (the game's title when the tier states none) and its line `text` |
| `name` | text | required (unless `game` or `takes`) | Its name in the pause menu and the get box (with `takes` and no `name`: the game's) |
| `description` | text | | The pause menu's description |
| `getMessage` | text | the name (with `takes`: the stated `name`, else the game's line) | The get box's line: broken into the message box's lines (46 characters each) at word boundaries, refused if it takes more than its 3 lines |
| `icon` | `.png` path, or `{ file, shadow }` | the copied item's | Its icon in the pause menu, and the shadow the menu draws under it (else the icon's own shape). As the game's: 683 pixels a side, the shadow 411, the item on the diagonal filling the square (the Ember Blade's: `make_icons.py`) |
| `mesh` | `.glb`/`.gltf` path | the item's `mesh` | Its look |
| `actor` | game name | | The game's item this tier is drawn over when the game holds its own (a ranged tier kept beside the game's slingshot: `Weapon_Range_SlingShot`): the tier's `mesh` replaces that item's look while Link has this tier |
| `shot` | shot | none | A ranged tier's shots (below) |
| `animations` | `{ clip: .glb path }` | none | Its clips, by the name the game plays (`Swing`), each from a Blender export |
| `effects` | `{ moment: effect }` | none | What it shows at `idle`, `use`, `hit`, `upgrade`, and its spin attack's halo at `spin` |
| `stats` | `{ damage, defence, speed, range }` | none (the game's) | Factors of what the game's item does: 1 is the game's |
| `upgrade` | `{ cost: { rupees, items }, requires }` | free | What reaching this tier takes from the one before: rupees, items by name and count (the game's by its name, `Item_DekuNut`, or a tier of the campaign's by its id, `rare-metal`: any item's tier, also one that is or takes over a game item; a lower-case name that is no tier is refused at the start), and flags that must be set (the campaign's own as `:FlameBladeForged`, declared by the campaign; the game's by name). Not on the first tier: the story gives it |

Tier ids are unique across all the campaign's items, and so are their names in the game: `x-1` and `x1` are both `X1`
there, and refused.

An **effect** is `{ "kind": "glow" | "trail" | "burst", "color": "#rrggbb", "size": 1 }` (at `idle`: `"glow"` or
`"aura"`; at `spin`: `"halo"`, below), and may name a `mesh` (a glb of the item's folder) that its flames are made of.
What the systems draw of them now:

- **`idle`, kind `"aura"`** (`mesh` required: one tongue of fire): tongues licking up both edges of the blade wherever
  it is, each following the game's sword as the tier's own mesh does: each climbs from the guard to the tip in 0.55 s,
  born small, biggest halfway, burnt out at the top, then born again, standing upright as fire does and flickering;
  one burns at the tip. They sit on the blade by the mount its look is drawn by (in his hand or sheathed, as fitted),
  the blade taken as 0.5 m long from 0.06 m over the grip. `size` their scale, `color` their tint. The Sunfire Blade's are `flame.glb` (four crossed
  sheets of a flame texture, blended, its normals up so the game's light from above lights it fully).
- **`use`, kind `"trail"` with a `mesh`** (one sheet of fire, the blade's length, laid along +x): each swing leaves a
  swept trail of fire, as the fairy sword's is: sheets laid along the blade's path, seven between one frame's blade
  and the next, each spanning the blade with its face across the swing, while the sword button is held in play and
  0.3 s after and only while the blade moves; each fades out in 0.2 s. The Ember Blade's are `swoosh-1..3.glb`,
  orange, red, then white-gold.
- `glow`, `burst` and a trail without a mesh: read, not drawn yet.

**The spin halo** (`spin`) is `{ "kind": "halo", "color": "#rrggbb", "size": 2, "image": "flame.png" }`: a ring of flames
round Link for the spin attack. While the sword button is held the flames gather close around him and brighten; held
0.9 s (the charge) and let go, they burst out to `size` metres, turning as he spins, with a ring on the ground, and
burn out in 0.6 s. With a `mesh` its flames are that model's (the Ember Blade's `flame.glb`, `flame-red.glb` and `flame-gold.glb`:
3D tongues of fire that waver and turn along the ring), read at the start; until it is read, and without one, `image`: a white PNG of the
item's folder, tinted by `color` (`make_flame.py`); without either the flames are squares of the colour. A higher tier's halo is its own colour and goes
farther: the Ember Blade's go 2, 3 and 4.5 m, orange, red, then white-gold. The debug page's Items tab plays each
tier's (Halo <tier>) and says the halo's state. The game tells a mod nothing of the spin attack itself, so the halo
follows its input, the sword button (Longshot's pad's `y`: `game/mods/campaign-items/src/halo.ts` `SWORD`; the player's own
bindings are not read), in play only (held in the pause menu or a movie it gathers nothing): a spin by the stick,
with no charge, shows none (REVISIT.md).

A **shot** (the Frost Slingshot's) is `{ "actor": "Shootable_DekuSeed", "ammo": "Item_DekuSeed", "strikes": ["Enemy_"],
"mesh": "pellet.glb", "damage": 2, "freeze": 4, "ice": { "rig": "ice/rig.json", "scale": 1 } }`:

| Field | Type | | What |
|---|---|---|---|
| `actor` | game name | required | The game's projectile, as it names its actor |
| `ammo` | game name | none | The game's item a shot spends: a shot is loosed when it goes down (without it, every projectile made is counted loosed) |
| `strikes` | 1 to 8 type starts | `["Enemy_"]` | What a shot can strike: the actors whose type starts so (a campaign enemy's copy keeps its `from`'s start) |
| `mesh` | `.glb` path | none | Drawn over the projectile, the game's own hidden |
| `damage` | 0 to 80 quarter hearts | 0 | Dealt to what a shot touches, besides the game's own hit (`actors.damage`, from Link: also where the game's hit does nothing, as on armour) |
| `freeze` | 0 to 30 seconds | 0 | What a shot touches is held still that long (`actors.freeze`); a shot on one held already holds it the full time again; one the `damage` fells is left to the game |
| `ice` | `{ rig, scale }` | none (needs `freeze`) | The ice it is held in: a rig of the item's (`game/campaign-lib/tools/export_rig.py`), clips `form` as it is held, `idle` while it is, `death` (the shatter) as it is let go, its size times the actor's |

A shot has **no charge of its own**: the game's ice arrows have none either (measured 2026-12-08, from the ZR press
with Link standing: an ice arrow leaves after 1.77 s, a normal arrow after 1.78 s, the draw; held longer, each leaves
0.25 s after the release), so a frost shot keeps the slingshot's own draw (a seed ~1.9 s).

What a shot touched (`game/mods/campaign-items/src/shots.ts`): the game makes the seed when Link aims, keeps it at his hand in the
lists through its flight, and names Link (not the seed) as the source of its hit, and tells no hit where it does no
damage; so when a loosed seed breaks, what it touched is the first body along the camera's line of sight (a body
2.2 m tall times its scale, 0.9 m either side of the line, within 40 m).

### Figures (amiibo)

`amiibo` lists the figures that give the item: when the player holds one to the reader (a tag from their NFC folder in
the game's Insert menu, or a figure scanned on a Switch 2 Pro Controller), in play, the item's first tier is given,
once a playthrough (a second figure, or the same again, gives nothing more; it arrives in the pouch without the get
box: "Not yet", below). A figure is
`{ "character": "046b", "name": "Tex" }`: its character, the first 4 hex digits of the figure's id as the amiibo lists
write it (`046b000101970502`: every figure and card of Tex), and a name for people (the log says it). A character
gives one item.

```json
"amiibo": [{ "character": "045f", "name": "Aurora" }, { "character": "1f02", "name": "King Dedede" }]
```

Flame of Hope's Tux Mask (`data/items/tux-mask`) is given by any penguin's figure: the Animal Crossing penguins and King Dedede.
It is built on the game's own amiibo mask (`Armor_Child_Mask_Amiibo0`, the Fairy-Kid Mask a Link figure gives), as the
game gives a mask for a figure.
Nothing of the figure's owner or its saved data is read (Longshot's `items.amiibo`), and nothing is written to it.

## What the systems do with it today

| Part | Status |
|---|---|
| Each tier an item of the game (name, texts, icon, slot) | Done: `game/mods/campaign-items/src/declare.ts` (the content module, `src/content.ts`), tested in the fake game; played in Flame of Hope (the Ember Blade in the sword's slot) |
| Upgrades (cost, requires) | Done: `game/mods/campaign-items/src/runtime.ts` (the tier before taken, the cost paid, the next given; where the game takes nothing now, a cutscene or a load, nothing is paid; what was taken is given back should the game not take the next tier), tried from the mod's debug page (`game/mods/campaign-items/src/debug.tsx`: Give / Take each tier, Upgrade); tested in the fake game. A campaign's story upgrades in its own words (a quest's step takes the cost and gives the tier, with `game/campaign-lib/src/items/purse.ts`): the debug page's Upgrade is for trying a path |
| Stats | Read and shown on the debug page; **not applied yet** (no tier deals more damage for its `stats`): applied once the stats system holds its permission (the rules API) |
| Spin halo | Done: `game/mods/campaign-items/src/halo.ts` (flame billboards, `gfx.world`, the sword button by `input.read`), tested in the fake game; played in Flame of Hope |
| Mesh | Done: `game/mods/campaign-items/src/look.ts`. The game still holds and moves its item (hits, sounds, the sheath); its model is shrunk to nothing (its ModelInfo's scale, `content.ts`) and the tier's mesh drawn every frame at its place and turn, set on it by `mount` (`game/mods/campaign-items/src/mount.ts`): in Link's hand, and in its sheath by `sheathed` when the item has one (the place told by the grip's distance to his hand bone, `placeOf`; the place's change logged, `items: <tier> drawn|sheathed`). A look's mount can be fitted by eye while the game runs: the items submod's export `fitMount(id, "drawn" | "sheathed", mount | null)` (a dev eval), until the game restarts. Lit as `gfx.world.model` draws (one light from above), not by the game's lights. Each mesh is made in Blender by the item's `make.py` (the Ember Blade's: `data/items/ember-blade/make.py`, its three tiers) |
| Shots | Done: `game/mods/campaign-items/src/shots.ts` (the pellet drawn over the seed; damage, freeze and the ice rig on what the line of sight touches), `touched` tested; played in the game (a Stalfos frozen, thawed with the shatter; a Moblin felled). The Frost Slingshot's meshes, ice rig and icon from `data/items/frost-slingshot/make.py` and `make_icons.py` |
| Animations, other effects | Read and checked; not drawn yet |
| Figures (amiibo) | Done: `game/mods/campaign-items/src/amiibo.ts` (Longshot's `items.amiibo`: the first tier given, keyed to the item), tested in the fake game (`game.amiibo`); played: the user's two King Dedede tags (Kirby's, then Smash's: "known"), held from the control bridge (`mod nfc`), the Tux Mask in the Equipment page's head slot and worn on Link's head (`bone`), staying on through a run |

## Modelled from the game

`game/mods/campaign-items/test/model/item/` writes some of the game's own items in this structure (the campaign's rule: a structure
is validated by saying the game's events), read and judged by the items system in `game/mods/campaign-items/test/model.test.ts`:

| Model | What it says |
|---|---|
| `biggoron-sword.json` | The Giant's Knife, then the Biggoron's Sword for the Claim Check |
| `scales.json` (the campaign's own `test/model/item/`) | The Silver Scale, then the Golden Scale |
| `fairy-kid-mask.json`, `princess-mask.json` | The game's own amiibo masks: a Link figure gives the Fairy-Kid Mask, a Zelda one the Princess Mask (read from the masks' texts, not checked figure by figure) |

**Not yet** (what the game does that this structure cannot say):

- A tier that **breaks** into another after some use (the Giant's Knife into `Item_Sword_BrokenGiant`).
- A **wait** before the next tier is ready (Biggoron forges for three days).
- An upgrade that needs a **record** the game keeps in a value (the fishing pond's weight), not a switch.
- A mod's tier **in a row of the pause menu's Items grid** (the slingshot's): the grid shows none (blank when it is
  held alone, the game's item when both are), and the HUD keeps the game's icon; Equipment rows (the swords) do show
  it. So a ranged tier is held beside the game's item and drawn over it (`actor`). A Longshot framework gap.
- A shot's hit **as the game tells it**: the game names Link, not the projectile, so what a shot touched is found
  along the line of sight, not from the hit.
- Where the first tier comes from (bought, won, found): the shop's, the minigame's and the quest's structures say
  that.
- A worn look in the **pause menu's picture of Link**: the mesh is drawn in the world only, so the Equipment page
  shows the game's mask the item is built on (the Tux Mask: the Fairy-Kid Mask's face). A Longshot framework gap.
- A figure's gift **with the game's get box**: the Tux Mask arrives in the pouch without one (played: a head armor
  granted from a figure).
- A figure that gives **again, once a day** (the game's amiibo give adventure items so: "You cannot use this amiibo
  anymore today"): a figure here gives once a playthrough.

## Versions

- **1** (2026-11-30): the first. Same day, added: `requires` takes the campaign's own flags (`:Name`); a tier's
  `game` (the game's own item), with `name` then optional.
  2026-12-04: a tier's `actor` and `shot` (the Frost Slingshot).
  2026-12-08: a tier's `takes`, `model` and `guide` (the Sun Pearl as a game item taken over: Zelda's Letter).
  2026-12-09 (the code review; no field changed): refused at the start, in words: an upgrade's cost that names no
  tier and no game item, two tiers of one name in the game, a `model` on a tier that is the game's own item (`game`),
  a missing show's sound, shot's mesh or ice rig, a file that is not JSON.
  2026-12-10: a taken tier (`takes`) changes only what it states: `name` optional with it, `_Name` and `_GetMessage`
  written only when stated (they were always written, the get message falling back to the name); two tiers taking
  over one game item refused.
  2026-12-10, later (the user's rule): a taken tier that states a `name` and no `getMessage` writes the name into the
  get box too (`_GetMessage`), as a new item's does: the box never says the old name of a renamed item.
