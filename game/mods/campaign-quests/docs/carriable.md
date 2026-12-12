# Carriable (`flame.carriable/1`)

A thing of the campaign's that Link carries in his hands, never in his pouch, the way the game's cuccos are carried:
the game's own cucco (`Animal_Cucco`) is spawned where it lies, hidden, and the carriable's mesh is drawn on it. So the
game's Pick Up, lifting it over his head, carrying it, gliding down from a ledge with it, putting it down and throwing it
are the cucco's own. A [quest](quest.md)'s step hands it to Link (`hands`) and another step needs it brought (`needs.brought`):
he sets it down by that step's NPC, who takes it. (None of Flame of Hope's quests, the campaign these mods were made
for, uses one yet: its Sun Pearl is an item Link shows, as the game's cucco is shown to Talon,
[item.md](../../campaign-items/docs/item.md). The example's map and NPC are that campaign's: write your own.) A quest that does:

```json
{
  "format": "flame.carriable/1",
  "id": "lost-cucco",
  "name": { "en": "Lost Cucco" },
  "mesh": "cucco.glb",
  "scale": 1,
  "offset": [0, 0.2, 0],
  "home": { "map": "emberfall", "at": [3, 0, 12] },
  "within": 2.5
}
```

and the quest's steps:

```json
{ "id": "the-search", "npc": "herbalist", "needs": { "flags": [":AskedAboutCucco"] }, "hands": ["lost-cucco"] },
{ "id": "home-again", "npc": "herbalist", "needs": { "brought": ["lost-cucco"] } }
```

One folder a carriable: `data/carriables/<id>/carriable.json`, its mesh and the mesh's sources beside it (its make
script, its `.blend`).

## Fields

| Field | Type | Default | What it is |
|---|---|---|---|
| `format` | `"flame.carriable/1"` | required | |
| `id` | id | required | Named by the steps' `hands` and `needs.brought`, and by an NPC's [`reacts`](../../campaign-npcs/docs/npc.md) (`to`) |
| `name` | localized | required | |
| `mesh` | a `.glb` of its folder | required | Its look, drawn on the game's actor: placed and turned with it as the frame is drawn (gfx `follow`) |
| `scale` | 0.05 to 20 | 1 | The look's size on the actor |
| `offset` | `[x, y, z]`, metres | `[0, 0, 0]` | Where the look sits on the actor's origin (its axes) |
| `by` | a game actor's name | `Animal_Cucco` | The game's liftable actor it is carried as |
| `home` | `{ map, at }` | required | Where it lies until Link carries it: a campaign map's id (lower case, words joined by one `-`: `test-village`; another is refused as the file is read) and a point in its own metres. It lies there again after a load, or once it is lost |
| `within` | 0.5 to 20 metres | 2.5 | How near the NPC it is put down to be brought (along the ground) |
| `lost` | 1 to 1000 metres | 15 | How far below where it left his hands it may fall (a pit, a pool's depths) before it is lost: home again. Carried down, in his hands, it is not falling |
| `wakes` | 0.5 to 20 metres | 3 | How near Link its actor is let go while it lies: held still farther (a cucco would wander off), let go nearer, as a held actor's liftable does not answer the game's Pick Up |

## What the system does

`game/mods/campaign-quests/src/carry.ts`, the quests mod's (its permissions for it, `actors.read`, `actors.spawn`, `actors.write` and
`gfx.world`: the README's "Permissions"):

- It is **out** once the step that `hands` it is done (no such step: from the start) and until it is brought.
- Out, while Link is in its home's map (a group of joined maps is one map of the game, placed as the maps submod laid
  them: Flame of Hope's town and mine are walked between), the game's cucco is spawned for it: **at Link's feet**,
  before him the way he faces, when its step is done with him there, else **at its home** (after any load: a save
  loaded with it out, a door). An actor the game does not make is asked for again after 2 seconds, at its home, 3
  times a visit of the map. It is hidden each frame (the game shows it again) and **held still** while it lies away from Link
  (`actors.freeze`: a cucco would wander off), let go within `wakes` of him, and while he lifts and carries it.
- Put down, or thrown and landed, it lies where it is while Link stays. A load (a door to another map of the game, a save
  loaded) takes it with the map: it lies at its home again at his next visit. The same once it fell `lost` metres below
  where it left his hands (thrown or still falling; never while he carries it, down a ledge or a stair), or the game
  took its cucco away; in another map of the game, it is taken with the one he left.
- **Brought**: lifted by Link since it was made, then lying within `within` metres of the NPC of the step that needs
  it, while that step is next (put down by them, or thrown to land by them). One handed to him by that very NPC, or
  whose home is beside it, is not brought where it lies: he carries it first. Then its flag `:brought.<id>` is set (what the step reads; Reset on the quests'
  debug page clears it), the event `system/campaign-quests:brought` tells where (`{ item, tier, at }`, as the
  items submod's `shown`: the NPCs near react as to an item shown, [npc.md](../../campaign-npcs/docs/npc.md) `reacts`), and its
  cucco and look are taken away: Link has it no more. The step itself is done in the NPC's talk, as any step.
  A flag that is not kept (no flags mod in the game) leaves it lying where it is, not yet brought: nothing is told and
  its actor stays, until the flag is kept.
- **Gone past**: when the step that needs it brought is done without it (the step's `past` flags: the story went past
  it), it is taken as brought: its flag is set with the step, and it is out no more.

## Seen in the game (2026-12-05, the dev game, a carriable then made for the Sun Pearl)

- The hidden `Animal_Cucco` shows the game's **Pick Up** while it lies; Pick Up lifts it only while it is not held
  (`actors.freeze` stops its liftable from answering): hence `wakes`.
- Lifted, Link holds it over his head with the game's prompts (**Throw**, **Set Down**) and the cucco's own feathers
  fly; the look rides on it (its origin at the cucco's feet: `offset` puts the mesh's foot there). Set down, it lies
  where he put it.
- Moved by a mod (`setPosition`) while carried, Link lets it fall (`lift` `fell`).

## Modelled from the game

| Model | What it says |
|---|---|
| `game/mods/campaign-quests/test/model/carriable/kakariko-cucco.json` | One of the cucco keeper's cuccos in Kakariko, carried back to her pen: the game's own cucco carried (`by`), its home the pen's yard, brought when set down by her (the game counts it put in the fence: `MiniGame_CatchCucco_PutsInFence`) |

Tests: `game/mods/campaign-quests/test/carry.test.ts` (the reader, a carriable's route through its quest's steps: out, bringable, at
Link's feet, brought only once its flag is kept), the model above (`game/mods/campaign-quests/test/model.test.ts`).

Its runtime over the fake game is the mod's own, over its fixture campaign's carriable (`test/runtime.test.ts`: at
its home, carried down, lost and home again, asked for again, after a load). Brought to its NPC is tested as its rule
(`broughtTo`): the NPC's copy in the map is the NPCs mod's, which the mod alone does not have.

## Not yet

- A carriable's `home.map` is not checked against the campaign's maps when the data is read (the quests' reader does
  not read the maps): a map that is not there is one Link is never in, and the carriable never lies anywhere.

- Brought by being put in a place, not by an NPC (the game's pen): a carriable is brought to a step's NPC only.
- Carried through a door into another map of the game: the game keeps a held cucco through a door
  (`QueryPlayerIsKeepLiftableDoorMove`), but a load takes the carriable home here.
- The game's cucco's own life while it lies (it wanders, flaps, takes offence when struck): it is held still instead.
- Handed into Link's hands: the game has a way (`OneShotLiftableRequestFallToLifter`) that no Mod API call reaches yet:
  it lies at his feet instead.

## Versions

- **1** (2026-12-05): the first.
