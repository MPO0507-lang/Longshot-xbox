# Maps (`flame.map/1`)

A map of the campaign's own: a place the game loads as one of its maps, made in **Blender** and pushed with the
campaign like any asset. One folder a map: `data/maps/<id>/`. The maps submod (`game/mods/campaign-maps`,
`system/campaign-maps`) makes and runs them: a map's name in the game is that submod's,
`M<word>_<GameId>`, the word the FNV-1a of the submod's id (`ember-mine` → `M<word>_EmberMine`; a group of joined
maps, its first map's), worked out by `mapGameName` in `game/campaign-lib/src/maps/names.ts`: never written by
hand, the log names each map made.

**For another campaign.** This page is the format and the tools; nothing in the submod's code names a map, a flag or
an actor of Flame of Hope. The maps named here (Emberfall, the Ember Mine, the Cinder Hall, the Goron Chamber, the
kids' hideout), their flags (`MineFire`, `WebBurnt`, `TreeStruck`...) and their people are **Flame of Hope's, given
as examples** of each part in use: your campaign has its own ids and flags. What a campaign brings: `data/maps/<id>/`
for each map (below), and only if it uses them `data/maps/gimmicks.json` ([Gimmicks](#gimmicks): the recipes are the
game's own actors', copy Flame of Hope's for the same actors), `data/props/` ([props](props.md)), `data/mapedits/`
([mapedit](mapedit.md)), `data/pickups/` and `data/shops/` (the pickups and the shelf shops laid in a map: the
pickups and shops submods' data), and `data/start/start.json` (its `arrive`: the map a new game begins in). A
structure the campaign does not have is none of it. The submod names the flags, items, pickups and shops submods in
its `dependencies`: they come with it. The lights `DAY`, `CAVE` and `NIGHT` and the sounds named below are Flame of
Hope's own tools (`tools/lights.py`, `tools/make_map_sounds.py` at its root, not this submod's): pass `sun` your own
keys, bring your own `.ogg` files.

| File | What |
|---|---|
| `map.blend` | the source: edit it in Blender |
| `map.glb` | the map file: glTF 2.0 binary, exported by Blender's own glTF exporter (`game/mods/campaign-maps/tools/export_map.py` sets it up) |
| `map.json` | what is not in the scene: name, music, ambient, the maps it joins |
| `make.py` | the script that made the first version (optional) |

## The scene (`map.glb`)

Export: File > Export > glTF 2.0, **glTF Binary**, Include > **Custom Properties**, Transform > **+Y Up**, Apply
Modifiers. Or `export(<folder>)` of `game/mods/campaign-maps/tools/export_map.py`, which checks the scene first. Metres.

Each object is one thing, by its custom properties (Object Properties > Custom Properties):

| Property | The object is | Shape |
|---|---|---|
| `actor = "Obj_Pot_A_01"` | one of the game's actors placed there, by name only (no game mesh is ever in the file): upright, facing along the empty's arrow (as an arrival); the empty's scale its size (x across, y up, z along the arrow); with `static = 1`, in the map's static placements (scenery: a water plane); with `params` (a custom property holding a dictionary: `game/mods/campaign-maps/tools/map_kit.py`'s `empty(params=...)`), its placement's parameters as the game's maps write them (a chest's `Drop__DropActor`, a Gold Skulltula's way of appearing), a float written `{ "value": 45.0, "type": "float" }`; with `rotate` (three angles in degrees about the game's X, Y, Z: `empty(rotate=...)`), that whole rotation in place of the arrow's heading (a Gold Skulltula hangs upside down in a tree's crown: `[180, yaw, 180]`); with `place_name`, its placement's name (`AvoidTarget`); with `links`, the other actors' objects it links to by name (a Reference each); with `flag = 1` (or a reset type), its saved done flag, as the game's Gold Skulltulas and chests have (needs `save.flags`); a chest's (`Obj_TBox_*`) is kept by the campaign too, as the game does not set it in a mod's map yet (a stopgap: `game/mods/campaign-maps/src/chests.ts`): once opened (the game's opening animation seen), the campaign's flag `Opened<8 hex>` of it is set and the map places an opened copy of the game's chest there instead (both by Presence), so it shows opened and gives nothing again; with `presence = "TreeStruck"` (one of the campaign's flags, `!` before it for "while unset"), there only while that flag says so (the game's Presence: the Gold Skulltula in Emberfall's tree comes once the tree is struck, and is there again after a load: game/mods/campaign-maps/src/struck.ts keeps the game's flag as the playthrough has it); with `struck = "TreeStruck"`, that flag set when the actor is struck, as the game shows it: something it drops appears at it (within 2.5 m along the ground: the tree's stick). What it drops: `drops =
["Obj_DekuStick"]` (the game's actors by name, up to 8), else its own `params` `Drop__DropActor` (Emberfall's tree);
a placement naming neither counts any actor appearing there (said once as a warning at the start), but the map's own placements as it loads (and a second after), Link's ammunition (the seed or arrow the game makes at his hand as he aims) and the actors the maps make themselves (a heavy rock's grip, a torch's fire, a fall's carrier); the game also makes an actor again as it wakes one frozen far from Link, so keep other placements and the characters' walks 2.5 m clear of a `struck` actor; with `gone = "WebBurnt"`, that flag set when the actor is gone for good while Link is near: the game removes it, and half a second later none of its kind is within 1.5 m of its place, Link still in that map within 30 m (the web over the Ember Mine's mouth burnt by a lit stick; an actor far away is frozen out of range and removed too, which is not gone); usually with `presence = "!WebBurnt"` so it stays gone after a load; with `heave = "Item_Gauntlet_Goron"` (one of the game's gauntlets), an actor too big for the game to lift that Link lifts all the same while he holds that gauntlet or a better one (`game/mods/campaign-maps/src/heave.ts`): the game's small rock (`Obj_LiftRock_A_01`), hidden, lies at its edge nearest him and gives the game's own Pick Up, lift and throw, the big one carried over his head and flying with it; a map may hold several, the grip lies by the one Link is nearest (the kids' rock, the game's small rock at 3.5 times its size over their 2 m hole; it shatters where it lands, the game's own pieces and rupee), usually with `gone` for its flag; with `on = "MineFire"` (letters and digits, at most 18), that flag set once the actor is on: a floor switch pressed, a torch lit (the game's own actor, a copy whose behaviour tree also sets the flag in its "on" branch: [gimmicks](#gimmicks)); several placements naming the same flag, once each of them is (the Goron Chamber's three torches); with `falls = "<flag>"`, `hangs = "<object>"` and `landed = "<flag>"` (all three), placed where it rests (the floor) and held up at the mark `hangs` names (another actor's empty, its object's name) until that flag is set, then falling under gravity to its place and `landed` set once down ([gimmicks](#gimmicks)): a chest stuck to a roof in a web, its open flag and its place after a load the game's own; with `own = "ChamberLitNE"` beside `on`, the placement's own flag (letters and digits, at most 18; left out, `<on>On<n>`), set once it is on and kept with the playthrough: a torch lit stays lit after a load (lit again as its map is entered, by the gimmicks' `lights`), and a lamp's `presence` names it to burn with that one torch; with `lit = "MineFire"` (one of the campaign's flags), one of the game's torches lit while that flag is set: unlit until then, lit by the gimmicks' `lights` as the flag is set while Link is in its map and each time the map is entered after (the mine's torch by its floor switch, the Flame Altar's brazier): one actor, lit or not, never a lit twin by `presence`; with `shot = "RoofWebShot"`, that flag set when a slingshot seed Link looses is aimed at it ([gimmicks](#gimmicks)): a web the shot clears, with `presence = "!RoofWebShot"`; with `size` (three numbers: its scale along the game's x, y up and z), that size in place of the empty's scale (an area's box, as the game's: `[0.85, 10.07, 0.85]`); with `rail` (points from the actor in the game's axes, x, y up, z, one after the other: `[0, 0, 0, 0, 17.2, 0]`), the rail it moves along, as the game's (a grotto's bean leaf rising to the field); with `eye = "MineEyeShot"` (one of the campaign's flags), the game's eye switch (`Obj_EyeSwitch_A_02`, usually `static = 1` as the game places its own) setting that flag when a shot hits it (`game/mods/campaign-maps/src/eyes.ts`: the game's eye still takes the hit and shuts, its animation an `On` state; read every few frames while Link is in the map and the flag is unset, its turning on is the hit; the shot is the one Link readied last, by the ammunition actor the game made for it, as the shot in flight is no actor of its own), `by` the one shot it takes: `"seed"` (the slingshot's, `Shootable_DekuSeed`), `"arrow"` (the bow's, `NormalArrow`: a fire arrow is one too) or `"fire"` (a fire arrow alone: the fire it carries, `Obj_Arrow_Fire`), any of them when left out; another shot is said in the log and sets nothing (the game's own eyes tell their room's logic module, which a campaign map has none of); with `lens`, there only through the Lens of Truth or only without it (the row `lens` below). The game's own lens actors show and hide themselves (no `lens` on them: refused): place them by name: its walls that are not there (`Obj_Well_GlassTruth_A_01`, gone under the lens, Link walks through them), its floors and chests seen only through it (`Obj_ShadowTemple_GlassTruth_A_13`, `Obj_TBox_GlassTruth_A_01`), its invisible characters and foes (`Npc_Invisible_*`, `Enemy_Keese_Truth`) are placed by name as any actor | an empty (or a stand-in box) |
| `pickup = "goron-bracelet"` | an item of the game's lying there, taken as a piece of heart is: a [pickup](../../campaign-pickups/docs/pickup.md) of `data/pickups` by id, upright, turned as the empty's arrow; there until the pickup's flag is set (its Presence) | an empty |
| `shelf = "goron-stall"`, `shelf = "goron-stall/0"` | a [shelf shop](../../campaign-shops/docs/shop.md#the-shelf-the-games-own-shop)'s keeper stands here (the shop's id), facing the counter along the empty's arrow; or offer 0's goods sit here on the shelf (`<shop>/<offer>`), turned as the arrow. The shop's data says who and what (`data/shops`, `way: "shelf"`); the maps place the game's shop from it, as the game's maps place theirs (`game/campaign-lib/src/maps/read.ts` `withShelves`): the keeper static, linked to its two anchors (`AnchorAction1` 0.25 m out, `DestinationAnchor` 2 m out, where Link stands to talk) and to each goods (`ForSale`); each goods static, its `ShopItemIndex` the offer's `slot`, linked to its tag (0.1 m behind it, 0.02 m lower); each there while its offer is offered (`OnShelf<Shop><k>`), an offer with a stock with the game's sold-out board there once it is sold out (`SoldOut<Shop><k>`). One keeper a shop and one goods an offer, in the shop's `map`: anything else is refused at the start | an empty |
| `start = "Gate"` | an arrival point: Link arrives here, facing the arrow | an empty (single arrow) |
| `exit = "<map>:<arrival>"` | a loading zone: walking in takes Link to that map's arrival, through the game's loading screen (a map the campaign does not have, or an arrival that map does not have, is refused at the start, naming both); with `open = "WebBurnt"` (one of the campaign's flags), only once that flag is set (the Ember Mine's mouth leads into the Goron Chamber once its web is burnt) | a box: its size the zone |
| `join = "<map>"` | the seam to a joined map: the two are one map of the game, side by side, this box laid on the other map's box back to this one (both needed); walked over, nothing loads. The seam is the attach point: the joined map is turned about the up axis so its box lies along this one (their turns), its ground on the far side, then moved so their middles meet; everything of it turns with it (look, pieces, rooms, solids, actors and their headings, exits, arrivals, lamps). Its width is the box's x (across the way through), the same in both boxes (0.5 m apart at most) | a box |
| `group = "Logic/Module/<name>/<name>_<id>.logic.module.ain"` | one of the game's logic modules run over some of the map's actors, as the game's maps run theirs (their AiGroups): `refs`, a dictionary of the names the module knows each by (`Area_6575`) to the actor's object (or `[object, path]`, its path in the group as the game's: `_5913/Area_6575`); a ref naming another `group` object holds that group (held by one only). the kids' hideout (the grotto under Emberfall's hole, a map of its own: `data/maps/kids-hideout`) is the game's this way: `Gimmick_GetOnMagicBeanLeaf_A_02_Move_65e4` over its way out (the bean leaf on its `rail`, its areas, the `HidingHole_Exit_01` request, the anchors on the leaf and at the shaft's top): the game's flow plays the leaf's rise; where the game's would then warp Link out beside the hole in the same map (after its fade out), the maps end it there, black, up the shaft (a flow patch of `GimmickFlow_Common`'s `HidingHole_Exit_01` before its warp, `Event90`, on the maps' flag `LeafLeaves`, set only in a map whose leaf rises into an exit: `game/campaign-lib/src/maps/leaf.ts`), and a loading zone up the shaft takes Link to Emberfall beside the hole: no bare top is seen (a little ground at the top, with its own loading zone, stays as the fallback). Its way in is Emberfall's hole, a loading zone in its shaft (the game's own fall into a grotto, `Gimmick_Ocarina_Appearance_01_Common_2983` over `HidingHole_Entry_01`, warps within one map: a grotto of its own map is entered by a loading zone) | an empty |
| `walk = "<path>/<k>"` | a point of a way the map's characters walk, `k` its place along it from 0; `closed = 1` on one point when it goes round. An NPC's `path` or `by` names it ([npc](../../campaign-npcs/docs/npc.md#moves)): its way where the map's [navmesh](#navmesh) finds none. `walk_path(name, points, closed)` in `game/mods/campaign-maps/tools/map_kit.py` draws one | empties (single arrows), one a point |
| `wall = 1` | an invisible wall or floor (one of the map's solids) | a box |
| `presets = "HotStone"` | on a `wall`: the game's material presets of its surface, by name, commas between (as the game's own bodies name theirs, its physics settings' `MaterialPresetCollection`): `HotStone` is the game's lava floor (stone, its sub material Hot: Dodongo's Cavern's lava), which burns Link as the game's does; the game's `Material_Lava` does not burn him (`map_kit.lava(name, lo, hi)`: a wall under the lava drawn, its top the lava's surface: the Cinder Hall's channels, the Goron Chamber's crack, the forge's hearth). Left out: the ground's (stone). Every map also has a pit floor of its own, under all its solids (`game/mods/campaign-maps/src/content.ts` `abyssUnder`: 25 m under the lowest, 60 m past them each way, the game's `Material_Stone, Floor_Abyss`, out of the navmesh): falling off an edge or into a hole with no floor is falling out, as into the game's pits | a box |
| `water = 1` | a box of water: Link swims and dives in it, its top the surface, the game's own water (a `water` ray hits its top). Its look is the game's water plane (`Obj_WaterPlane_A_01`, open water), placed at its top to its size by the framework (content.map `waters`); `plane = "<the game's water plane>"` names another (`Land_ShallowWaterPlane_A_01`: a shallow pool's); the box itself is not drawn. Always there: `level` (a water there by a flag) is refused, not yet (below) | a box |
| `turf = "Default"` | the game's field grass (Hyrule Field's turf, its blades swaying and cut as there) over the object's rectangle: `Default`, `Fresh` or `FreshHalf` (the kinds Hyrule Field's scene has). Drawn with `game/mods/campaign-maps/tools/map_kit.py`'s `turf_area(name, at, size, turn, kind)`: a flat stand-in, green and see-through in Blender so the maker sees where the grass grows. Only its place, its width and depth and its turn about the up axis are exported, as the map's turf areas (content.map `turf`): the stand-in is never drawn nor solid, and nothing of the game's grass ships with the campaign (the game lays its own blades on the map's solids under the area, from 2 m above its height to 8 m below; none where there is no solid). Keep it off paths, floors and counters: the grass grows through whatever stands on the ground | a flat mesh (`turf_area`) |
| `navmesh = 1` | walkable ground of the map's [navmesh](#navmesh) where it has no solid (a slope its look draws, a bridge, a ledge's top): `nav_area(name, points)` in `game/mods/campaign-maps/tools/map_kit.py`, a face through the points, blue and see-through in Blender. Only its triangles are exported (a node `nav` of `map.glb`): never drawn nor solid, never in `look.glb` | a mesh (`nav_area`) |
| `navmesh = 0` | on a `wall` or a mesh of the look: left out of the map's [navmesh](#navmesh), still solid (the game's characters walk round it, not on it: a counter, the forge, a pool's edge). `nav_out(*objects)` in `map_kit.py` | a box, a mesh |
| none | the campaign's own look: its mesh and base colours | a mesh |
| `presence = "MineFire"`, `presence = "!MineFire"` | on a mesh of the look or a `wall` box (or a collection holding them): a [piece](#pieces), there only while that campaign flag is set (`!`: while it is not) | a mesh, a box, a collection |
| `lens = "shown"`, `lens = "hidden"` | on an actor, a mesh, a `wall`, a lamp or a collection: there only while Link wears the Lens of Truth (`shown`: a chest, a floor, a lamp only the lens shows) or only while he does not (`hidden`: a fake wall, with a `wall` box under it so Link walks through under the lens). It is the object's presence on the game's own flag `PlayerStatus.IsActiveGlassTruth` (the lens worn and burning magic, found in the game 2026-12-05): written `@Lens`/`!@Lens`, so not both `lens` and `presence` on one object |

`game/mods/campaign-maps/tools/export_map.py` refuses a scene with no arrival point, an object of two kinds, an exit not written
`map:arrival`, a placed actor that is a real mesh, or a `presence` that is not a flag or is on an arrival, a way out,
a seam or water.

**Collision of the game's actors.** A game actor keeps the body the game gives it: Longshot bakes each placed actor's
static body (a tree's trunk, a cliff, a house's walls) into the map's collision where its empty stands, and an actor
that moves (a box, a pot, a chest, a rock to break) makes its own. Each part keeps what the game makes it: a tree's
trunk stops Link, its crown only the camera (not a ledge he climbs), and the tree is the one he bumps into, so rolling
into `Obj_Tree_A_01` drops its leaves and the Gold Skulltula hidden in it (the broadleaves, `Land_Tree_*`, are
scenery: the game gives them no reaction). To see it before a run, in Blender with the map's
scene open: `import sys; sys.path.insert(0, "<Longshot>/game/mods/campaign-maps/tools"); import bodies; bodies.show()` draws what Link bumps
into of every placed actor as a red wireframe (collection "Game bodies (check)") and lists in the console the actors of none;
`bodies.clear()` takes them away. It asks your Longshot (`mod bodies`: the program in the `LONGSHOT` environment
variable, else `longshot` on the PATH) for your own game's shapes: they are never exported nor saved in the `.blend`.

**Where Link arrives.** An exit names its arrival (`emberfall:FromCinderHall`). A seam is walked over (the joined maps
are one map of the game); a `From<ThisMap>` arrival (`FromEmberMine` in Emberfall) is still where a travel to the map
from that one would arrive.
A scene is built around height 0 and put 100 m up in the game (`LIFT`, game/campaign-lib/src/maps/map.ts: the base rooms' height
bounds are 50 to 150 m).

**Solid.** Every mesh of the campaign's own look is solid as its bounds, unless it has the custom property `solid = 0`
(a track on the ground, a lava channel: walked over or through). The `wall` boxes and these bounds are the map's
`solids` (Longshot's `content.map`), written as its collision: the game's own invisible walls and floor pieces placed
in a map of a mod's own hold nothing (the game bakes their collision into its maps' files). A `solid = 0` mesh is the
look alone: `look.glb` has it, `map.glb` leaves it out (the runtime reads map.glb at its start, within a frame's budget).

**The game's textures, by name.** A material with the custom property `game_texture = "<name>"` wears that texture of
the game's (`Tex/<name>.bntx.zs`, as the player's game has it): the exporter writes it into `look.glb` as an image
`game:<name>`, which Longshot reads from the player's own game when the look is drawn. The campaign ships the name,
never the texture. `game/mods/campaign-maps/tools/build_kit.py` makes such materials (`game_material(name, texture, tile, tint)`, a tint
multiplying it: the town's textures are pale until tinted) and buildings whose faces are mapped in metres of the world
(boxes, beams, round towers and cones, gable roofs, arched doorways), each `solid = 0` with its own invisible `wall`
boxes for collision: Emberfall's forge is made so.

## Navmesh

Every map of the campaign has a navmesh, where the game's characters find their way: its NPCs' walks
([npc](../../campaign-npcs/docs/npc.md#moves): `nav.path` first, the drawn `walk` paths where it finds none), its foes' own
moves (a Stalfos placed in Emberfall walks and strafes as in Kakariko), `longshot/nav`. The game makes it itself as
the map loads (content.map `navmesh`, Longshot's docs/modding/content.md), from two sources:

- **its solids**, by default: every `wall` and every solid mesh of the look (their boxes: the tops walked, the sides
  in the way), and the game's actors placed in it (each as its box), but those marked `navmesh = 0` (`nav_out`):
  still solid, no navmesh on them;
- **its areas**: the `navmesh = 1` stand-ins (`nav_area`), walkable ground of their own where there is no solid to
  walk on.

Joined maps have one navmesh, their solids and areas moved to their places. Pieces by a flag and moving rooms are
not in it (their solids are the runtime's, not the map's). At most 8192 area triangles a map.

## Gimmicks

`data/maps/gimmicks.json` (`flame.gimmicks/1`, [schema](../schemas/gimmicks.schema.json)) says how the game's own
actors tell the campaign they are on, for placements with `on`, and what a slingshot shot is, for those with `shot`.

| Field | What |
|---|---|
| `on` | at most 32 recipes, one an actor: `actor` (the game's, by name), `tree` (its root behaviour tree, `AI/<name>.root.ainb`, in its own pack: `content.tree` copies only those), `node` (the node whose child is taken once the actor is on), `link` (that child's index among the node's children) and `child` (the node that child is) |
| `lights` | at most 16 rules, one a torch: `actor` (the game's torch, by name), `fire` (the game's fire actor made at its flame: `Obj_ChemicalCollision_For_CandleStick_A_01`, the collider the game's maps put by their burning torches), `lift` (how high over the torch's feet, metres, times the torch's size) and `seconds` (how long it stays) |
| `shot` | `seed` (the game's seed actor), `ammo` (the item its ammo is), `near` (how near Link's line of sight a target's middle is hit, metres), `far` (how far at most), `lift` (how high over its feet a target's middle is: 1.5, the game's wall web's) |
| `falls` | how a placement with `falls` is held up and let fall: `carrier` (one of the game's actors that is a moving body: the small rock `Obj_LiftRock_A_01`), `bone` (the carrier's bone the placement is bound to: `Root`) and `above` (metres the carrier is over the placement's feet) |

A placement asking for a gimmick the file has no rule for is refused at the start, naming it: `on` with no recipe for
its actor, `lit` with no `lights` rule for its actor. A placement with `falls` and no `falls` rule in the file stays on
its floor (said in the log).

**`on`** (`game/mods/campaign-maps/src/content.ts`, `src/gimmicks.ts`): each placement with `on` is a copy of its actor
(`content.actor`, its `AIInfo`'s `RootAIRef` its own tree) whose tree (`content.tree`) is the game's, the recipe's
child led through two new nodes: `Both`, a simultaneous running the game's child and `Tell`, the game's own
`OneShotSetNonStructGameDataBool` (as its trees set a flag) setting the placement's own flag (`<flag>On<n>`, n from 1
in the maps' order). The runtime keeps each placement's own flag with the playthrough once its tree sets it, and sets the placement's flag
once every placement naming it has its own. The game puts its torches out with their room: a map entered with a torch's
own flag kept has that torch lit again by its `lights` rule (its own game flag cleared first, so its tree tells once it
catches; the fire made again up to three times until it does). Lighting one torch lights only that one; no lit twin
comes in by `presence` when the group is done. The recipes the campaign has: the floor switch `Obj_StepSwitch_A_02` (node 67, its
`SelectorSwitchStepBootup`'s On branch) and the puzzle torch `Obj_CandleStick_A_02` (unlit until fire touches it: node
2, its `IsBurning`'s True). The node numbers are read from the player's own game (the campaign ships none of its
bytes); `test/model/gimmicks.json` is the model. **Preview**: Longshot says no game run has loaded a changed tree yet;
the fake game checks the tree's shape, not the game's running of it.

**`shot`** (`src/gimmicks.ts`): a seed Link looses (made when he aims, taken away when it breaks; loosed when his ammo
goes down while it is in the sling, as `game/mods/campaign-items/src/shots.ts` tells a shot) sets the flag of the nearest target in
his map he aimed at: the camera's line of sight within `near` of its middle (`lift` over its feet), ahead and within
`far`. A target's middle is `lift` along its own up axis (its `rotate` turns it: a web laid flat under a roof, `rotate
= [90, 0, 0]`, has its middle to the south of its feet). The game tells no hit where its seed does nothing (its webs take
only fire and bombs), so the aim is what counts.

**`falls`** (`src/gimmicks.ts`, the gimmicks file's `falls`): a placement with `falls` is placed where it rests, on
the floor (the game's chest: its open flag and its place after a load are the game's own, so it is never given twice).
While its `landed` flag is unset it is held up at its `hangs` mark: as its map loads (the loading screen held,
`game.holdMap`), the game's `carrier` (a moving body: the small rock `Obj_LiftRock_A_01`) is made `above` metres over
the mark, hidden, and the placement bound to its `bone` (`actors.attach`, mode `position`: the game's chest is a fixed
body, which `actors.setPosition` does not move, played 2026-12-08); the carrier is held there each frame. Once the flag
is set (the web under it shot, or burnt: `gone`), the carrier is moved down from the mark to the placement's place by
GRAVITY t² / 2 (9.8 m/s²), the placement with it; down, it is let go (`actors.detach`, where it stands from then on),
the carrier taken away and `landed` set, kept with the playthrough. A map left mid-fall: it hangs again at the next
visit and falls again (its flag set). A carrier the game does not make leaves the placement on the floor (the quest
never blocked). A fall is motion made in code, an exception to the campaign's Blender animations (REVISIT.md).

## `map.json`

| Field | What | Left out |
|---|---|---|
| `format` | `"flame.map/1"` | (required) |
| `id` | the folder's name | (required) |
| `name` | its name, as texts (`{ "en": ..., "fr": ... }`) | (required) |
| `scene` | the glb, from this folder | `"map.glb"` |
| `base` | the game map whose engine settings it takes (light, sky, sound scenery): its name only | `"SageRoom"` |
| `sky` | a game map whose sky, light and weather it has in place of the base's, by its parameters' name (`"DeathMountainTrail_Child"`): for a map in the open on a dungeon's base. Joined maps take their first map's | the base's |
| `clock` | `true`: the hour passes there as in the game's fields (Hyrule Field, Death Mountain Trail; a village's clock stands still), the sky (`sky`) going through day, dusk and night; `false`: time stands still there, as in a dungeon. Joined maps take their first map's | the base's The hour passes at the player's speed (the maps submod's setting *Time speed*, 0.5x to 4x of the game's 12-minute day: `src/clock.ts`). |
| `gameLook` | whether the game draws the map's look as its own models ([The look as the game's models](#the-look-as-the-games-models)): `true` (the default) or `false`, the opt-out: Longshot's world layer draws its `look.glb` instead (a map the game's models do not draw right yet). Read as the game starts | `true` |
| `light` | the light the map's own meshes (its look, its pieces) are lit by through the day: keys `{ hour, elevation, azimuth, color, strength, ambient, ambientStrength }` ([below](#light)) | Longshot's default: white from above |
| `music`, `ambient` | `.ogg`/`.wav` files of this folder | none |
| `joins` | maps joined to this one without a loading screen | none |

## Light

A map's look is the game's own models by default ([below](#the-look-as-the-games-models)): the game's sun, moon and
shadows light it, and its lamps are the game's point lights. What Longshot's world layer draws (a map that opts out
with `"gameLook": false`, its pieces by a flag, its rooms) is lit by the map's light (`gfx.world.setLight`) and its
lamps (`gfx.world.setLamps`), not by the game's lights. Both are made in the map's Blender scene and exported with it
(`game/mods/campaign-maps/tools/export_map.py` writes them into `map.glb` as nodes `sun` and `lamp`; `game/mods/campaign-maps/tools/map_kit.py`'s `sun` and `lamp`
make them from a make script):

| In Blender | What |
|---|---|
| a **Sun** (one a map) | the light through the day: each of its keyframes a key, at the hour of its frame (`frames_per_hour` frames an hour, a scene property, 10 when left out: frame 120 is noon), of its direction, Color and Strength (0 to 4: 0.55 a bright day); no keyframe, the same light at every hour (a cave lit by its torches) |
| the **World**'s Background | the light from everywhere, on every face, the shadowed ones too: its Color and Strength, keyed with the Sun's frames |
| a **Point light** | a lamp: its Color, its strength at 1 m (its Power over 4 pi: 30 W is 2.4), fading to nothing at its Custom Distance (or a custom property `range`, metres); with `presence = "MineFire"` (or `!`), lit only while that campaign flag says so (a torch lit by a switch); with `hours = "18-6"` (map_kit's `lamp(..., hours=(18, 6))`), lit only from the first hour to the second by the game's clock, across midnight when the first is later (a lantern lit at dusk, out in the morning). Longshot lights 8 at once: the 8 nearest Link of the maps he is in |

At an hour between two keys the light is mixed from both by the hour's share (round the clock: the last key runs into
the first; the azimuth turns the short way). The map Link is in gives the light, else the first of its joined maps that
has one; the hour is the game's (`timeOfDay`), so with `clock` the light follows the sky. In Flame of Hope (its own
keys, `tools/lights.py` at the campaign's root: `DAY`, `CAVE`, `NIGHT`; another campaign passes `sun` and `lamp` its
own): Emberfall and the Ember Mine follow the day (a warm dawn and dusk, a dim blue night: `DAY`); the Cinder Hall
and the Goron Chamber are lit by their fires at every hour (`CAVE`), and every map's hearths, braziers, torches and
lava are lamps. Emberfall's lanterns (the forge's, the gate's, the well's) burn at night only (`NIGHT`, 18 to 6):
pools of warm light on the dark ground. A new playthrough begins at 9 ([start](../../campaign-start/docs/start.md)'s `hour`),
its lanterns out.

The materials' maps: a material wearing a game texture whose name ends in `_Alb` wears the game's maps beside it too
(`_Nrm` its bumps, `_Rgh` its roughness, `_AO` its shade, `_Emc` its glow), those the player's game has; the custom
property `game_maps = 0` on the material wears none, `game_maps = "Nrm Rgh"` those only. A material of Blender's own
(Principled BSDF) exports its own maps: Normal Map, Roughness, Metallic, Emission.

`light` in map.json, the same keys written by hand, is used over the scene's Sun (a quick try without Blender):

| Key field | What | Left out |
|---|---|---|
| `hour` | its hour, 0 to 24 | 0 |
| `elevation` | the sun's (or the moon's) height over the horizon, degrees: 90 straight above, 0 at the horizon | 61 |
| `azimuth` | which way it stands, degrees, as an actor's yaw (0 toward +z, 90 toward +x) | 40 |
| `color`, `strength` | its colour (`#rrggbb`) and how much of it lights a face turned to it (0 to 4) | white, 0.55 |
| `ambient`, `ambientStrength` | the light from everywhere, on every face, the shadowed ones too | white, 0.45 |

Not yet: the game's own actors in a campaign map keep its base's light (SageRoom's dungeon palette, `sky` changing the
sky only); the meshes cast no shadow (their corners' shade can be baked: below).

**Baked light.** A mesh's colour attribute named `Bake` is written into `look.glb` (and its piece's file) as its vertex
colours, which Longshot multiplies into its colour: paint it in Blender, or bake it with `game/mods/campaign-maps/tools/map_kit.py`'s
`bake_ao()` (Cycles' ambient occlusion into each vertex, its long edges cut first so the shade has vertices to lie on,
softened by `strength`: the Cinder Hall's and the Goron Chamber's make scripts bake theirs).

## Pieces

A whole dungeon in one file: its gates, bars, bridges and walls that come and go are **pieces**, parts of the
scene there only while a campaign flag says so. Give a mesh of the look, or a `wall` box, the custom property
`presence = "<Flag>"` (there while the flag is set) or `presence = "!<Flag>"` (while it is not); or give it to a
collection (Collection Properties > Custom Properties): each mesh and wall in it, and in its sub-collections, is a
piece by it, unless one says its own. `game/mods/campaign-maps/tools/map_kit.py`'s `room(name, presence, *objects)` makes such a collection
(`put(col, *objects)` adds to it).

| Piece | What it does |
|---|---|
| a mesh of the look | drawn from its own file, not `look.glb`: the exporter writes the pieces of one presence into `piece-<Flag>.glb` (`piece-not-<Flag>.glb` for `!`), beside `map.glb`; the runtime draws each file with the map's look and shows or hides it as the flag changes (`game/mods/campaign-maps/src/runtime.ts`). Solid as its bounds unless `solid = 0`, as any mesh of the look |
| a `wall` box | not drawn; solid while it is there |
| solid | while it is there, Link is kept out of its bounds: walking into it, he is put back at its nearer side, along the ground (`game/mods/campaign-maps/src/pieces.ts`, `keptOut`); over it (his feet less than 0.4 m under its top) or under it (its bottom over his head) he is not. Not one of the map's `solids` |

The pieces' flags are the campaign's (declared as the maps' other flags: `mapFlags`); set by a gimmick (`on`, `shot`,
`eye`), a quest, a battle won. In the Ember Mine: a timber portcullis across the mine's mouth, in front of the web,
down (its bars and the wall behind them) until the floor switch sets `MineFire`, then raised over the lintel (two
rooms of pieces, `MineGateShut` and `MineGateRaised`, in `data/maps/ember-mine/make.py`).

**Why Link is kept out by the runtime.** A map's `solids` are written once, as its baked collision (content.map), and
a game actor's static body is baked there too, `presence` or not (a web burnt would stay a wall). So a piece's
collision cannot be the map's: until Longshot can write a solid that comes and goes (Not yet, below), the runtime
holds Link out of a solid piece. It holds him only: not the camera, a foe, a thrown pot or an arrow, and it is not a
floor (he does not stand on a piece that comes: a bridge is Not yet).

## Scatter

The game's actors strewn over the ground, grass above all, are a Blender **particle system**: Hair particles with
Render As Object, whose object is an empty with `actor` (the template: its custom properties, `actor` and any other,
are each placement's). The exporter makes each particle an actor placement where it stands, turned about up as it
is turned and sized as it is (Advanced hair, Rotation, its phase random spins them); the template is not placed, and
an emitter mesh with `scatter = 1` (a mesh only to scatter from) is neither drawn nor solid. Its count, its seed, a
density painted on the emitter: what Blender shows is what is placed. `game/mods/campaign-maps/tools/map_kit.py`'s
`scatter(name, actor, discs, count, seed=)` makes one. Emberfall's meadows: 66 tufts of the game's cuttable grass
(`Obj_Plant_Grass_A_01`) over twelve discs at the village's edges (`data/maps/emberfall/make.py`). Each is an actor of
the map: keep the count to what a map can hold (the game's maps place a few hundred).

## Rooms

A dungeon too big to hold at once, or one that changes: its parts are **rooms**, collections with the custom
property `room = "<Name>"` (letters and digits; Collection Properties > Custom Properties). A room's meshes are
drawn from their own file, `room-<Name>.glb` beside `map.glb` (not `look.glb`), loaded only while Link is within its
`near` and let go 10 m past it; and a room can be shown, hidden, moved and turned from code or by its own Blender
animations. `game/mods/campaign-maps/tools/map_kit.py`'s `live_room(name, *objects, near=, pivot=, moves=, when=)` makes one and
`room_anim(pivot, room, anim, keys)` its animations.

| On the collection | What it does | Left out |
|---|---|---|
| `room = "<Name>"` | the room, by its name (unique in the map) | not a room |
| `near = 30` | how near Link loads and draws it (metres from its bounds) | 40 |
| `pivot = "<object>"` | an empty in it: the point it turns about, whose actions are its animations | its bounds' middle, no animation |
| `moves = 1` | its meshes and walls follow it: Link is kept out of them where they are now, as a solid piece's (`game/mods/campaign-maps/src/pieces.ts`), and not while it is hidden | its meshes and walls are the map's collision, where they were modelled: it may still be moved and hidden for its look, not its collision |
| `when = {"<Flag>": "<Anim>"}` | the animation played when that campaign flag is set while Link is in the map; arriving with it set (before the first visit, or while he was in another map), the room is at the animation's end; arriving with it unset again (another playthrough loaded), back at its start | none |

**Animations.** The pivot's actions named `<Name>.<Anim>` (keyframes on its location and rotation; the room's objects
parented to it, so it moves them in Blender too). The exporter samples each 10 times a second as keys of the pivot's
move from its rest and its turn about it (yaw, pitch, roll, as an actor's), into the room's node in `map.glb`. A
mesh or wall is a room's by its collection; one can not be both a room's and a piece (`presence`).

**From code.** The maps submod's exports (another mod's calls):

```ts
import { load } from "longshot/mods";
const maps = (await load("system/campaign-maps")) as { room(map: string, name: string, ask: object): Promise<object>; rooms(): Promise<object[]> } | null;
await maps?.room("goron-chamber", "Bridge", { play: { anim: "Lower" } });
await maps?.room("deep-well", "Corridor", { play: { anim: "Twist", loop: true } });
await maps?.room("deep-well", "Corridor", { scrub: { anim: "Twist", at: 1.2 } });
await maps?.room("deep-well", "Vault", { shown: false });
await maps?.room("deep-well", "Lift", { pose: { move: [0, 4, 0], yaw: 90 } });
const all = await maps?.rooms();
```

`room(map, name, ask)`: `shown` (true or false), `pose` (`move` from its rest, metres in the scene's axes; `yaw`,
`pitch`, `roll` in degrees; stops an animation), `play` (`anim`, `at` seconds, `rate`, below 0 played back, `loop`;
`null` stops it where it is), `scrub` (`anim` at `at` seconds, not played); it answers what the room is now (shown,
loaded, pose, playing, its animations), and says in words a map, room or animation there is not. `rooms()` lists
them all. A room's pose is kept for the run (not saved: a pose that must last is a flag and a `when`).

A twisting corridor (a corridor turning about its length, its floor becoming a wall) is a moving room whose
animation is a roll, looped: the model test `game/mods/campaign-maps/test/model/map/twisting-corridor.json` (with a drawbridge
lowered by its flag), never the campaign's.

**Not yet.** Link is kept out of a moving room's boxes, not carried by them: he does not stand on a floor that turns
or lifts (the same as a piece: Longshot's moving bodies are Not yet). A box turns about the up axis with the room;
pitched or rolled, its middle moves and it stays upright. The game's actors placed in a room do not move with it.

## Props

A decoration or an object of the campaign's own (`data/props/<id>/`), placed by an empty `prop = "<id>"`: its format,
its make script and how a map places it are in [props.md](props.md).

## The game's models in Blender (the catalog)

The game's models, textures and whole maps shown in Blender from your own game while a map is made, never saved nor
exported: the catalog submod's (`game/campaign-tools/catalog`, [its docs](../../../campaign-tools/catalog/docs/catalog.md)). The maps never need it: the
exporter loads it on the side when it is there and takes what it shows away before every export.

## The look as the game's models

The exporter also cuts the look into pieces (`game/mods/campaign-maps/tools/export_map.py` `look_pieces`): its triangles grouped by material and
16 m cell, each group a `look/<material>-<k>.glb` (its origin the cell's centre at the group's lowest point, its UVs
moved by whole tiles), listed in `look/pieces.json` (`flame.look-pieces/1`: file, game albedo, tint, look set,
position; the tint is the Blender material's base colour as `#rrggbb`). Every map is drawn by the game so by default
(unless its `map.json` says `"gameLook": false`; on a Longshot without `content.model`, every map is the world
layer's): the content module
(`src/game-look.ts`) makes each piece a model of the campaign's on the player's PC,
`content.model({ gltf, from: "Land_LakeHrl_Rock_B.Land_LakeHrl_Rock_B_01", gameTextures })`, a Lake Hylia rock's one
rigid shape (the flagstone's kind: albedo, normal, roughness, bake defaults, one LOD) with the piece's mesh in it and
its `Land_LakeHrl_Rock_B_{Alb,Nrm,Rgh}` named the piece's set instead. Each is placed as a static actor of the map,
turned with it (its id `Look` and 8 hex digits of the map's id, then its number: `lookId`), and the world layer
leaves that map's look out (`drawnByGame`). The game draws it: its sun, moon,
shadows, fog and upscaler; no texture is shipped. Its solids stay the map's (the pieces have no body). The map's lamps
are the game's own point lights then (`map({ lights })`).

The game's material takes no tint (its vertex colour is not one, checked in the game), so a material whose tint
changes its texture's colour names a second game set of that colour for the game's look:
`game_material(name, texture, tile, rgb, look="<a game set>_Alb")` (build_kit), written as the piece's `look`. Emberfall's:
the plaster `CmnTex_Plaster_Kakariko_Wall_A`, the timber `CmnTex_Map_CityParts_Wood_Repeat_A_01`, the roof
`Wood_Kakariko_Roof_A`, the dark of the forge's openings and the well `CmnTex_Stone_Graveyard_Dark_A`. Lava pieces are
drawn in the Fire Temple's molten lava (`Land_FireTemple_26_Lava_A_01`, `CmnTex_Lava_Heat_A`: orange, glowing):
`look="CmnTex_Lava_Heat_A_Alb"`. To pick a set by colour, compare the game's albedos' colours with the material's
(its texture's colour times its tint) and look at them side by side; check in the game at noon and at night.

What the one shape cannot give: a metal or a glossy material (the iron and rails are drawn as stone), and a glow but
lava's. A set without its own roughness map keeps the rock's (the content log says which).

## Status

The submod's parts as Flame of Hope uses and has played them (its maps and dates: examples, and what is still to be
seen in the game).

| Part | State |
|---|---|
| The format, the exporter, Emberfall's first layout | Done |
| The maps made maps of the game (`game/mods/campaign-maps/src/content.ts`: `map()` of Longshot's content, each map's arrivals, actors and solids) | Done; tested in the fake game; in the game, a map of a mod's own is lit with its doorways and its solids hold Link; Emberfall in the game: a new game begins at its Gate, facing into the village, and its south wall stops Link |
| Exits (`game/mods/campaign-maps/src/runtime.ts`: Link in the box -> `world.travel` to the arrival named, facing its way) | Done; in the game, the forge door to the Cinder Hall and back; an exit `open` by a flag: the Ember Mine's mouth into the Goron Chamber once its web is burnt (2026-12-03) |
| Pickups (`pickup`: the item's copy placed, there until its flag is set: `game/campaign-lib/src/maps/read.ts` `withPickups`) | Done; tested; in the game, the Goron's Bracelet before Bolder |
| Shelves (`shelf`: the game's shopkeeper and goods placed from a shelf shop's data: `game/campaign-lib/src/maps/read.ts` `withShelves`) | Done; tested in the fake game (the placements made, their links and flags); Emberfall's Goron stall (`data/shops/goron-stall`) in the scene; in the game: next |
| Seams (`game/campaign-lib/src/maps/places.ts`: joined maps one map of the game, side by side) | Done: a group of joined maps is one `map()` (laid out from its first map: the new game's, else the first by id), each member turned and moved so its seam box lies on its neighbour's (the seam its attach point: tested in the fake game with a mine whose seam faces east); their arrivals (one name once in a group), actors and solids that map's; every look drawn at its place; which campaign map Link is in (its music, its exits) by where he stands; NPCs and arenas placed by it (`placed`). In the game (2026-12-01): Emberfall and the Ember Mine one map, the mine's cliff seen from the village path, Link walking over the seam with no load and no save, the music changing as he does |
| Gimmicks (`on`, `shot`: [above](#gimmicks)) | Done; tested in the fake game (the copies and their trees declared, the flags set once all are on, a shot aimed at a target). The Ember Mine's floor switch lights the torch by its web (`MineFire`). The Goron Chamber's four torches (one burning by the tunnel, three of the game's puzzle torch with `on = "ChamberLit"`, each swapped for the lit one once the three burn) bring its four bomb flowers (`presence = "ChamberLit"`). The Kids' Hideout (Emberfall's grotto): the Deku Shield's chest up under the roof in the game's wall web laid flat (`shot` and `gone` = `ShieldWebCleared`): a slingshot seed aimed at the web, or fire, clears it, and the chest falls to the floor (`falls`, `landed` = `ShieldChestDown`); the grotto's old chest a Heart Container (`Drop__DropActor = "Obj_Heart_Container"`: the game's own chest drops a Piece of Heart so in Hyrule Field; a run has to confirm its item-get). A game run has to confirm the game runs the changed trees |
| Music and ambient (`game/mods/campaign-maps/src/runtime.ts`) | Done: map.json's `music` and `ambient` loop while Link is in the map (longshot/audio, streamed), faded in and out at each change, a file shared by a joined map playing on; the files are the campaign's own, synthesised by `tools/make_map_sounds.py` (seamless loops, Ogg Vorbis). In the game: each map's two play, the mine's taking over at the seam. The game's own music is not lowered under them: `audio.duck` is a preview of Longshot's not in this build |
| The campaign's meshes drawn | Done through `gfx.world.model`: the exporter writes `look.glb` beside `map.glb` (the look's meshes alone), drawn at the map's origin while Link is in the map; in the game, Emberfall's ground, forge and well seen, in the game's own textures by name (2026-12-01: the forge of town plaster, castle limestone and Goron rock). Lit by the map's `light` through the day ([above](#light); tested in the fake game; seen in the game 2026-12-05: the clock runs, about a game hour every 30 s, and the meshes go from day to a near-black night, while the game's own actors stay lit as at noon, SageRoom's dungeon palette, and the sky stays a starry night even at noon; the lanterns with `hours` light the ground at night and are out by day (shots at 3:00, 6:50, 12:14 and 18:17). Day and night cannot be fully told apart until Longshot gives a campaign map the game's own time-of-day light, asked of the engine), not the game's, and drawn over by nothing of the game's own: the game's models are Longshot's to write (later) |
| Collision | Invisible walls and floors (`wall`) and the game's actors; the campaign's meshes have none yet |
| Pieces (`presence` on a mesh, a wall or a collection: [above](#pieces); `game/mods/campaign-maps/tools/export_map.py` `pieces`, `game/mods/campaign-maps/src/pieces.ts`) | Done; tested in the fake game (`game/mods/campaign-maps/test`: read, their own files, shown and hidden by the flag, Link kept out of the Ember Mine's shut portcullis and not of the raised one). Not yet played in the game |
| Eye switches (`eye`, `by`: `game/mods/campaign-maps/src/eyes.ts`) | Done; tested in the fake game (`game/mods/campaign-maps/test`: a seed through the Ember Mine's eye sets `MineEyeShot`, an arrow or a seed over it nothing; the shot's way, `by`, the eye's face along its arrow). In the Ember Mine: the eye high on the cliff east of the mine's mouth, facing the terrace (`by = "seed"`), and the game's chest of a red rupee before it there by `MineEyeShot`. Not played in the game yet: which actors the game makes for a fire arrow is still to be seen there (the log says each shot at an eye) |
| The Lens of Truth (`lens`: [above](#the-scene-mapglb)) | Done: an object's presence on the game's flag `PlayerStatus.IsActiveGlassTruth` (`@Lens`), found in the game 2026-12-05 by putting the lens on and off and watching the game's flags (with `PlayerStatus.IsActiveHeadArmor`). The game's own lens actors by name too (`Obj_TBox_GlassTruth_A_01`). Tested in the fake game (`game/mods/campaign-maps/test/model/map/lens-secrets.json`: a chest, a floor and a lamp shown, a fake wall hidden, its wall box gone). Not yet played: whether the game's Presence turns an actor on and off live as the lens goes on is still to be seen |
| Scatter ([above](#scatter): the exporter's `scatter`, map_kit's `scatter`) | Done: Emberfall's grass a particle system (66 tufts, seeded, turned at random about up). Not yet seen in the game |
| Rooms ([above](#rooms): `game/mods/campaign-maps/src/rooms.ts`, `game/campaign-lib/src/maps/rooms.ts`, the exporter's `rooms`) | Done; tested in the fake game (`game/mods/campaign-maps/test`: the twisting corridor and the drawbridge read, posed, their boxes following); the exporter run on a scratch corridor in Blender (its room file, its pivot, its animation's 21 keys). Not yet played in the game |
| Debug page (`game/mods/campaign-maps/src/debug.tsx`, the maps submod's debug page) | Done: each map with its teleports (Teleport: a start, `goTo`, the game's own map change) and its objects (each actor its layout places, by name and where; Go puts Link a step in front of it, `visit`, taking him to its map first); a teleport the game turns down is said, not a fault. Tested in the fake game (the rows, a teleport or Go not taken said; the fake game moves no Link) |

| Model | What it says |
|---|---|
| `game/mods/campaign-maps/test/model/map/eye-drops-the-ladder.json` | The Deku Tree's eye over its locked room: a seed in it, and the ladder comes down (the ladder there by the eye's flag) |
| `game/mods/campaign-maps/test/model/map/well-lens.json` | The well through the Lens of Truth: the game's wall that is not there, its floor and Keese seen only through it, and a plain chest shown only through it (`lens`) |
| `game/mods/campaign-maps/test/model/map/bars-lifted.json` | A dungeon room's doorway barred until its floor switch is pressed: the game's switch (`on`), the bars and the wall behind them pieces by its flag, the bars raised once it is |
| `game/mods/campaign-maps/test/model/map/water-lowered.json` | A temple room's water lowered by a flag: the game's high and low water planes, each by its Presence; the water Link swims in the low one's alone (not yet by a flag) |

**Not yet:**

- **A piece's collision of its own.** A solid piece is held by the runtime for Link alone (above). Needs Longshot:
  content.map's `solids` taking a `presence` (`{ flag, not }`, as its `actors` do), each such solid written not into
  the map's baked compound but as a body of its own that the game adds and takes away with it: an actor of the map's
  own (a box shape, its static body its own compound) placed with the game's `Presence`, as the game's placed actors
  come and go live with their flags. Then a piece is solid for everything (the camera, foes, things thrown) and a
  floor too (a bridge that comes), and the runtime's keeping out goes.
- Pieces loaded by room: every piece of a map is drawn while Link is in it (shown or hidden); a whole dungeon's rooms
  far from Link are not let go yet (a piece's file is read once, drawn hidden).

- **A water's level by a flag** (`level` on a `water` box: refused). The game raises and lowers its water by two water
  planes, each there by a flag (its Presence: the Forest Temple's well room), and its water Link swims in with them;
  here the planes can be placed so (`actor` with `presence`: their look follows the flag), but the water Link swims in
  is the map's collision, which Longshot writes once from content.map's `waters`, and a water there has no flag. Needs
  Longshot: content.map's `waters` taking a `presence` (`{ flag, not }`, as its `actors` do), the water's box and the
  plane the framework places for it there only while the flag says. So no map of the campaign has one yet.
- An eye's look after a load: the game's eye opens as its room's logic says, which a campaign map has none of; an eye
  whose flag is set shows as before (place what it opened by the flag: `presence`). A timed eye (the game's
  `Obj_EyeSwitch_A_05` and its `LimitTime`: its flag unset again after a while) is not said.
- Which shot is a fire arrow is the game's to say in a run (`Obj_Arrow_Fire` beside the arrow, or the arrow itself):
  until then, `by = "fire"` waits on that run.
- `lens` follows the game's flag for the lens burning magic: the lens worn with no magic left is off, as in the game.
