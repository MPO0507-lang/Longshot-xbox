# Scene (`flame.scene/3`)

A short cutscene in one of the campaign's maps or one of the game's own (`map`), played once when a flag rises there (the campaign's own, or one of the game's story flags, only read): the camera is
taken from the game shot by shot (an eye and a point it looks at, cut or glided to), an NPC of the map plays one of its
body's animation states as a shot starts, and Link is held still until the last shot is over. Bolder getting up in the
Goron Chamber once the boulder pinning him is blown apart (`data/scenes/bolder-freed`).

A scene may also be **one of the game's own events**, played by its name ([below](#the-games-own-cutscenes)), and a
scene's file may change the game's own cutscenes, only where it says so: skip one by name (`skips`, opt-in), or end one
early at one of its events while a flag is set (`ends`).

The examples are Flame of Hope's scenes (Bolder the miner, the Goron Chamber, the Flame Altar; the `data/scenes/...`
paths are that campaign's repository's): a campaign of your own writes its scenes in `data/scenes/<id>/scene.json`,
in its own maps, with its own flags and NPCs.

```json
{
  "format": "flame.scene/3",
  "id": "bolder-freed",
  "map": "goron-chamber",
  "starts": ":BoulderBlown",
  "seen": ":BolderFreedSeen",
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
| `format` | `"flame.scene/3"` | required | The structure and its version (a version 1 or 2 file reads the same) |
| `id` | id, at most 32 | required | Its id |
| `map` | a campaign map's id (lower case), or a map of the game's by its name (a capital first: `KakarikoVillage`) | required | The map it plays in. In a map of the campaign's (it asks for the maps mod) every place below is the map's own metres, placed where that mod laid the map; in a map of the game's own they are the game's own places, as written |
| `starts` | a flag | required | It starts once this flag is set while Link is in the map (or as he comes in, if it was set elsewhere). The campaign's own (`:BoulderBlown`), or one of the game's by its name, without the `:` (a point of the game's story reached: the game's flag is only read, nothing of the game's is written) |
| `seen` | a campaign flag (`:id`) | required | Set once its last shot is over: it never plays again. Not `starts`; one scene a flag. A quest's step or a trigger may need it |
| `after` | seconds, 0 to 10 | 0 | How long after the flag is seen set it starts (a blast over, an NPC respawned in its new spot) |
| `shots` | 1 to 16 shots, at most 30 seconds together | one of `shots`, `cinematic`, `event` | Played in turn (below) |
| `cinematic` | a `.json` of the scene's folder | one of `shots`, `cinematic`, `event` | Its cinematic, made in Blender and exported (`flame.cinematic/2`: `game/mods/campaign-cinematics/README.md`): the camera's flight, props, fire and sparks, sounds and the timeline's events (Link's body, an NPC's: the campaign's, or one of the game's own by its actor's name), in place of shots. The file must be there (a scene naming one its folder lacks is refused when the data is read). Flame of Hope's Flame Altar kindled (`data/scenes/altar-kindled`: its `make.py` builds `scene.blend` and exports it) |
| `origin` | `{ "at": [x, y, z], "face": degrees }` | with `cinematic` | Where the cinematic's origin is in the map (its own metres) and which way its front faces (0: +z): one cinematic plays at any place it fits |
| `event` | a game event's name, or `{ "name": ..., "starter": "<npc id>" }` | one of `shots`, `cinematic`, `event` | One of the game's own events played as the scene ([below](#the-games-own-cutscenes)) |
| `skips` | 1 to 8 game event names | none | **Opt-in, read the warning below.** The game's cutscenes this file skips while the campaign is played |
| `ends` | 1 to 4 `{ "flow", "before", "while" }` | none | The game's cutscenes this file ends early, each at one of its events while a flag is set ([below](#the-games-own-cutscenes)) |
| `skippable` | true or false | true | Not with `event` (a game event is skipped the game's way). Whether the player may skip it with the game's skip prompt. Skipped, it ends as it would have: its flags set (a shot's `sets`, a cinematic's timeline events still to come), Link put where it leaves him, `seen` set. `false` for a scene the player must see |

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
| `sets` | a campaign flag (`:id`) | none | Set as the shot starts (not the scene's `starts` or `seen`): what a placement's `presence` follows shows or goes mid-scene (the altar's flame lit as Link's blade strikes, `:AltarLit`) |
| `to` | `[x, y, z]` | none | With `npc` and `play`: where that NPC goes over the shot, in the map's own metres (as its `go`): moved there in a straight line from where it stands as the shot starts (or as its actor is made, a few frames into the shot: it sets off from there, never put part of the way), turned along the way, at the pace that brings it there as the shot ends (`play: "Run"`, the Goron's own run, held through the shot: Bolder running out of his chamber, `data/scenes/bolder-leaves`). Its day should have it elsewhere once the scene is seen, or it is back at its place |

## The game's own cutscenes

What a file states changes the game's cutscenes, and nothing else: a scene with none of `event`, `skips` and `ends`
changes nothing of the game's.

**A game event played as a scene** (`event`): `{ "event": "<its name>" }`, or `{ "event": { "name": ..., "starter":
"<an NPC's id>" } }`. Once `starts` is set while Link is in the map, after `after`, the scenes mod asks the game to
start that event by its name (Longshot's `game.playEvent`: an EventSetting row's name, the game's own or one a mod's
content added), its starter that NPC's actor where Link is (else Link). The event is the game's from there: its camera,
its words, its own skip. `seen` is set once the game takes it; not taken (its starter not there, the game not starting
it), it is asked again while `starts` is set, said once in the log. Read the event names from your own game (Longshot's
`mod data`, or the game's log of the events it plays).

**A cutscene skipped by name** (`skips`): `"skips": ["<event name>", ...]`, each skipped while the campaign is played
(Longshot's `rules.skips`), the file being the opt-in: each is logged as the mod starts (`scenes: <id> skips the
game's event <name> (its file's skips)`), and the game's log says each time it is asked for.

> **Warning.** A skipped event takes its own branch for a skip: what the player's skip would set, where it would leave
> Link. An event with no such branch may leave the game waiting for a timeline that never starts (a frozen game).
> **Skip only events a run has shown to skip cleanly**, and only in your campaign's saves: the flags it sets are the
> game's story's. A scene that should play in its place starts on the flag the game sets once the event is over
> (`starts`, a game flag by its name).

**A cutscene ended early under a flag** (`ends`): `{ "flow": "<the game's flow>", "before": "<one of its events, or
@<entry point>>", "while": "<a flag>" }`. The game's flow (`Event/EventFlow/<flow>.bfevfl`) goes no further than
`before` while `while` is set: a check before that event (Longshot's flow patch `branch`) goes on to an end of its own
(a one-frame wait, nothing after it). While the flag is clear the cutscene is the game's own. `while` is one of the
game's flags by its name, or a campaign flag (`:id`): the flow reads only the game's flags, so the scenes mod's own
content flag stands for it (`End<scene id><n>`, kept equal to the campaign's flag while in play). What the flow would
have done after `before` (its flags, Link's place) is not done: set what must follow in your scene or quest. Read a
flow's events with Longshot's `mod data`.

The scenes mod holds `state.write` (the event and the skips), `content.patch` and `content.add` (the ends' flows and
flags) for these.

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
| The game's cutscenes: a game `event` played (`game.playEvent`, seen once taken, asked again while not); `skips` (`rules.skips`, each logged); `ends` (a flow patch a flow, `src/content.ts`; a campaign flag stood for by the mod's content flag, kept equal 4 times a second in play) | Done: `game/mods/campaign-scenes/src/main.ts`, `runtime.ts`, `content.ts`; tested in the fake game (`game/mods/campaign-scenes/test/game.test.ts`, `test/fixture-game`): the outputs hold the stated flow patch alone, the skip and the event asked, the stand-in flag set and cleared. Not run in the game yet |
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
- Words in a scene of shots: a scene has no lines; the NPC's talk after it says them (Bolder's thanks), or a scene of
  that talk's `event` (its row, the NPC its `starter`).
- A game event as one shot among ours (before or after our shots): a scene is one or the other; two scenes, the second
  starting on the first's `seen`, do it.
- A game cutscene ended early and ours played at once in its place: our scene starts on its own `starts` at the next
  look (a quarter of a second).
- Link walked somewhere over a shot (he is put at `link.at`, not walked there), a fade, the game's letterbox bars. A
  scene's own sounds, fire and props are a cinematic's (`cinematic`), not a shot's.
- A state the graph only reaches through a transition (the child Goron's `Ball_To_Stand` is a node, not a state): a cut
  stands for it.

## Versions

- **3** (2026-12-10): `event` (one of the game's events played as the scene), `skips` (the game's cutscenes skipped by
  name, opt-in) and `ends` (one ended early under a flag). A version 2 file reads as it is.

- **2** (2026-12-10): `starts` may be one of the game's own flags (only read); flags are written as every structure
  writes them, the campaign's with their `:` (`":BoulderBlown"`), the game's by their names. `seen` and a shot's `sets`
  stay the campaign's. A version 1 file reads as it was, migrated: its ids are the campaign's flags of those ids. With
  no flags mod in the game nothing keeps a scene seen, so none starts by itself (one on a game flag would play again
  and again).
- **1** (2026-12-03): the first. Added 2026-12-05 (optional, so still 1): a shot's `link` and `sets`; a scene's
  `cinematic` and `origin` (its shots then left out).
