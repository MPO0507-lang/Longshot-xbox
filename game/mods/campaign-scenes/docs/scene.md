# Scene (`flame.scene/1`)

A short cutscene in one of the campaign's maps or one of the game's own (`map`), played once when a flag of the campaign's rises there: the camera is
taken from the game shot by shot (an eye and a point it looks at, cut or glided to), an NPC of the map plays one of its
body's animation states as a shot starts, and Link is held still until the last shot is over. Bolder getting up in the
Goron Chamber once the boulder pinning him is blown apart (`data/scenes/bolder-freed`).

The examples are Flame of Hope's scenes (Bolder the miner, the Goron Chamber, the Flame Altar; the `data/scenes/...`
paths are that campaign's repository's): a campaign of your own writes its scenes in `data/scenes/<id>/scene.json`,
in its own maps, with its own flags and NPCs.

```json
{
  "format": "flame.scene/1",
  "id": "bolder-freed",
  "map": "goron-chamber",
  "starts": "BoulderBlown",
  "seen": "BolderFreedSeen",
  "after": 0.3,
  "shots": [
    { "for": 1.4, "eye": [2.6, 1.4, 0.8], "look": [0, 0.6, -3.0], "glide": true, "npc": "miner", "play": "Ball_Wait" },
    { "for": 1.6, "eye": [1.8, 1.2, -0.4], "look": [0, 0.9, -3.0], "npc": "miner", "play": "Act_Watch" },
    { "for": 2.6, "eye": [0.9, 1.1, -1.2], "look": [0, 1.0, -3.0], "glide": true, "npc": "miner", "play": "Talk" }
  ]
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"flame.scene/1"` | required | The structure and its version |
| `id` | id, at most 32 | required | Its id |
| `map` | a campaign map's id (lower case), or a map of the game's by its name (a capital first: `KakarikoVillage`) | required | The map it plays in. In a map of the campaign's (it asks for the maps mod) every place below is the map's own metres, placed where that mod laid the map; in a map of the game's own they are the game's own places, as written |
| `starts` | a campaign flag's id | required | It starts once this flag is set while Link is in the map (or as he comes in, if it was set elsewhere) |
| `seen` | a campaign flag's id | required | Set once its last shot is over: it never plays again. Not `starts`; one scene a flag. A quest's step or a trigger may need it |
| `after` | seconds, 0 to 10 | 0 | How long after the flag is seen set it starts (a blast over, an NPC respawned in its new spot) |
| `shots` | 1 to 16 shots, at most 30 seconds together | `shots` or `cinematic` | Played in turn (below) |
| `cinematic` | a `.json` of the scene's folder | `shots` or `cinematic` | Its cinematic, made in Blender and exported (`flame.cinematic/1`: `game/mods/campaign-cinematics/README.md`): the camera's flight, props, fire and sparks, sounds and the timeline's events, in place of shots. The file must be there (a scene naming one its folder lacks is refused when the data is read). Flame of Hope's Flame Altar kindled (`data/scenes/altar-kindled`: its `make.py` builds `scene.blend` and exports it) |
| `origin` | `{ "at": [x, y, z], "face": degrees }` | with `cinematic` | Where the cinematic's origin is in the map (its own metres) and which way its front faces (0: +z): one cinematic plays at any place it fits |
| `skippable` | true or false | true | Whether the player may skip it with the game's skip prompt. Skipped, it ends as it would have: its flags set (a shot's `sets`, a cinematic's timeline events still to come), Link put where it leaves him, `seen` set. `false` for a scene the player must see |

### A shot

| Field | Type | | What |
|---|---|---|---|
| `for` | seconds, 0.1 to 10 | required | How long it is held |
| `eye` | `[x, y, z]` | the shot before's | Where the camera's eye is, in the map's own metres as an NPC's `go` (y up, Blender's (x, y) is (x, -z)). The first shot wants one |
| `look` | `[x, y, z]` | the shot before's | The point it looks at (not the eye). The first shot wants one |
| `glide` | true or false | false | Moved to its view over the shot from where the view was (the first shot: from the game's own camera, eased); false: a cut |
| `npc` | an NPC's id | none | An NPC of the map: with `play`, it plays that state on its body as the shot starts (once it is spawned, a few frames late at most), **held through the shot**: the game's own plays of its body (its waiting) are cancelled until a shot without its `play`, or the scene's end |
| `play` | an animation state's name | none | One of its graph's states (`Ball_Wait`, `Talk`): `actors.play` names; a clip's name (`Act_*`) or another node of the graph is not one. A name the look's graph does not have is logged, the shot goes on |
| `link` | object | none | Link in the shot, as it starts: `at` (`[x, y, z]`, the map's own metres) where he is put, `face` (degrees about y, 0 facing +z; with `at`) the way he turns, `play` one of his graph's states (`ChargeWait`: the blade raised behind him, as the spin attack charges; `CutS3`: a cut; a name Longshot does not read in Link's states is refused even when the game plays it, as CutS1 and CutS2 are, played 2026-12-05) played on his body and **held through the shot**: the game's own plays of his body are cancelled while it lasts (`actors.setAnimationRules`), and given back with the next shot that has no `play`, or the scene's end. A name his graph does not have is logged, the shot goes on. The Flame Altar's kindling (`data/scenes/altar-kindled`) |
| `sets` | a campaign flag's id | none | Set as the shot starts (not the scene's `starts` or `seen`): what a placement's `presence` follows shows or goes mid-scene (the altar's flame lit as Link's blade strikes, `AltarLit`) |
| `to` | `[x, y, z]` | none | With `npc` and `play`: where that NPC goes over the shot, in the map's own metres (as its `go`): moved there in a straight line from where it stands as the shot starts (or as its actor is made, a few frames into the shot: it sets off from there, never put part of the way), turned along the way, at the pace that brings it there as the shot ends (`play: "Run"`, the Goron's own run, held through the shot: Bolder running out of his chamber, `data/scenes/bolder-leaves`). Its day should have it elsewhere once the scene is seen, or it is back at its place |

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start (ids and seen flags each once, a cinematic's file there; with the campaign's NPCs and maps given, the map and each NPC the campaign's) | Done: `game/campaign-lib/src/scenes/scene.ts` (the scenes submod's shared code). The scenes submod reads them as it starts (a fault: its log, and it plays nothing); the NPCs and maps are checked by a campaign's own content module, where it has one (Flame of Hope's `src/content.ts`); tested |
| Played: the flag looked for 4 times a second in its map; after `after`, the camera the campaign's (`camera.override`, a first glide is its `blendSeconds`; later glides eased frame by frame), the controller cancelled (`input.pad.intercept`, `draft.cancel()`), each shot's NPC play (`actors.play` on the body slot); at the end both given back and `seen` set | Done: the scenes submod (`game/mods/campaign-scenes`: `src/runtime.ts`, `src/main.ts`; it reads the maps itself, and the campaign tells it the NPCs spawned where Link is, `npcsHere`); tested in the fake game (game/mods/campaign-scenes/test/scenes.test.ts, the campaign's quests.test.ts: camera overridden, A not read, both back, seen; npcs.test.ts: Bolder running out); in the game (2026-12-03), Bolder's scene after the bomb flower's blast |
| Stopped unseen by a map load, the menu or a load: it plays again the next time (a cinematic's sounds stopped with it); a scene that faults while it plays is not started again that session | Done: `game/mods/campaign-scenes/src/runtime.ts`; tested (game/mods/campaign-scenes/test) |
| A scene that cannot start (another mod holds the camera as it comes due: a minigame's throw) gives back what it took and is tried again while its flag is set | Done: `game/mods/campaign-scenes/src/runtime.ts`; tested (game/mods/campaign-scenes/test/runtime.test.ts) |
| Every shot begun in its turn, also one a long frame passes whole: its `sets` set, its `link` put | Done; tested (game/mods/campaign-scenes/test/runtime.test.ts) |
| Each scene's cinematic read as the mod starts, one a frame: a faulty one (or one whose timeline sets the scene's own `starts` or `seen`) is said in the log then, and its scene does not play | Done: `game/mods/campaign-scenes/src/main.ts`; tested (game/mods/campaign-scenes/test/runtime.test.ts) |
| Nothing started until the playthrough's flags are read (the first frames, after a load): a scene seen in this playthrough is never played over another's flags | Done: `game/mods/campaign-scenes/src/runtime.ts`; tested (game/mods/campaign-scenes/test/runtime.test.ts) |
| Skipped by the player: the game's own skip prompt over the scene as it starts (Longshot's `game.skipPrompt()`: its `UIEventSkipScreen` and the game's skip input), unless the scene says `"skippable": false`; on its `skipped`, what stays after the scene done (the same path as a run's hidden `skip`) and the camera and controller given back at once | Done: the scenes submod against the hook's interface (`game/campaign-lib/src/scenes/skip.ts`), tested over the fake game's prompt (X shows it, PLUS skips); a Longshot without `game.skipPrompt` plays scenes unskippable |

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/scene/the-well-drains.json` (in the Flame of Hope repository's root, with the campaign's own tests) | The windmill's song draining the village well: the camera out to the well, glided, then a cut back to the organ grinder (a made-up map) |

**Not yet:**

- A scene is let go, to play again, when Link is no longer in its map: a shot or a cinematic that puts him across the
  seam into a map joined to it stops it there. Keep him in the scene's own map.
- The scene's NPCs and its map are not checked by this mod (its reader takes them from whoever reads the NPCs and the
  maps): a shot naming an NPC that is not spawned plays without it.
- Words in a scene: a scene has no lines; the NPC's talk after it says them (Bolder's thanks). Longshot can start an
  event by its name (`game.playEvent`, an NPC's talk row among them), but no shot plays one yet.
- A game event played, skipped or branched as part of a scene (the game's own cutscenes): not a shot yet.
- A scene's `starts` and `seen` on a flag of the game's: campaign flags only.
- Link walked somewhere over a shot (he is put at `link.at`, not walked there), a fade, the game's letterbox bars. A
  scene's own sounds, fire and props are a cinematic's (`cinematic`), not a shot's.
- A state the graph only reaches through a transition (the child Goron's `Ball_To_Stand` is a node, not a state): a cut
  stands for it.

## Versions

- **1** (2026-12-03): the first. Added 2026-12-05 (optional, so still 1): a shot's `link` and `sets`; a scene's
  `cinematic` and `origin` (its shots then left out).
