# Mapmaking toolbox: Scenes

`system/campaign-scenes`: the campaign's scenes (short cutscenes), an inline submod anchored at the campaign's
`data/` (it plays `data/scenes/<id>/scene.json`, format `flame.scene/3`: game/mods/campaign-scenes/docs/scene.md).

**For another campaign.** The mod holds no scene: it plays the ones of the campaign it is played with
(`data/scenes/<id>/`, each scene's cinematic and its files beside it; with no such folder, or no campaign at all, it
starts, reads nothing and does nothing). The names in these pages (Bolder, the Goron Chamber, the Flame Altar, the
flags `BoulderBlown` and `AltarLit`) are Flame of Hope's, given as examples: yours take their place. What it needs
beside it, and what it does without: "Works alone / with", below. A mistake in the data is said at
the game's start, with its file and the place in it (the mod's log: its start fails and it plays nothing); `mod check`
does not read a campaign's data.

| | |
|---|---|
| entry (`src/main.ts`, `src/runtime.ts`) | a scene whose `starts` flag (the campaign's, or one of the game's, only read) is set while Link is in its map, and not yet `seen`, starts after its `after` seconds: the camera the scene's shot by shot (`camera.override`, cut or glided), the controller held (`pad.intercept`), a shot's NPC playing a state of its body and going to its `to`; at its end both are given back and its `seen` flag set. A map load, the menu or a load stops it unseen (a cinematic's sounds with it): it plays again the next time. Nothing starts until the playthrough's flags are read |
| the game's own cutscenes (`src/main.ts`, `src/runtime.ts`, content module `src/content.ts`) | only what a scene's file states: a game `event` played as the scene (`game.playEvent`, seen once the game takes it); `skips`, the game's cutscenes skipped by name (`rules.skips`, opt-in a file at a time, each logged: read the warning in scene.md); `ends`, a game cutscene ended early at one of its events while a flag is set (a flow patch; a campaign flag stood for by the mod's own content flag, kept equal in play). A scene with none of them changes nothing of the game's |
| export `npcsHere(keys)` | the campaign's NPCs spawned where Link is, `{ npc id: actor key }`: told at each change, so a shot finds its NPC's actor. The NPCs mod tells them by itself (its event `here`, which this mod hears: nothing to call); the export is for a campaign whose own code spawns its characters |
| shared code (`game/campaign-lib/src/scenes/scene.ts`, in the campaign's package, vendored) | the scene reader: the campaign's content module checks the scenes with it (their NPCs and maps the campaign's) |

It asks the maps submod where each map lies and which one Link is in (its export `laid`). Its flags are the
campaign's, kept with the playthrough by the flags submod (`@longshot/campaign-lib/flags/client`): its content module
declares only the game's flows a scene's `ends` changes, and a content flag for each that a campaign flag holds. Its manifest also names the pickups, shops and start mods, which it does not use (they were needed by its
tests before the shared code was a vendored package).

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

One sibling is required, the **cinematics** mod: a scene is a cinematic played (its format, its player). Every other
sibling is optional (`"? <id> >= 0.1.0"` in `mod.toml`): the mod reads its scenes and starts without them, and only
what reaches a missing one is off, said once in its log (`<sibling> is not here: <feature> is off`). A scene that
ASKS for a missing sibling is refused by name as the mod starts.

| Sibling | What it adds | Without it | Refused without it |
|---|---|---|---|
| **cinematics** (required) | A scene's cinematic made in Blender: its format and its player | The mod does not load | - |
| **flags** | The flag a scene starts on, its `seen`, what a shot `sets` | No campaign flag is ever set and none is kept seen: no scene plays (one on a game flag neither). Said once: `scenes: no flags mod keeps the flag a scene starts on: no scene plays` | - |
| **maps** | Scenes in the campaign's own maps, placed where the maps mod laid each map | Scenes in the game's own maps only (`"map": "KakarikoVillage"`: their places are the game's own, as written) | A scene whose `map` is a map of the campaign's (a lower-case id): `<file> at map: asks for a scene in the campaign map "<id>" ...: the maps mod (<id>) is not in this game` |
| **npcs** | The NPCs spawned where Link is, told at each change (its event `here`): a shot's NPC plays its state and goes somewhere | No NPC is told, unless a campaign's own code tells them (`npcsHere`): a shot's NPC then plays none | - |
| **items** | A cinematic's props (a tier's mesh shown) and an item's look staged on Link | No prop, no look staged | A cinematic with a prop: its scene does not play, said at the start (`<cinematic> at props[0].item: asks for the tier "<id>" shown: the items mod (<id>) is not in this game`) |

The pickups, shops and start mods are no longer dependencies: the mod never called them.

**Tests.** With no campaign beside it (the mod's folder alone): `test/alone.test.ts` (no campaign: it starts and reads
nothing), `test/fixture.test.ts` (a small campaign of its own, `test/fixture`) and `test/runtime.test.ts` (scenes over
`test/fixture-play`, the flags and maps mods stood in: the flags after a load, a cinematic stopped by a map load and
played to its end, a long frame over a short shot, an NPC made late, the camera held by another mod;
`test/fixture-missing` and `test/fixture-faulty`: a cinematic that is not there, or faulty) and
`test/siblings.test.ts` (each optional sibling absent, a scene in a map of the game's own played with no maps mod,
`test/fixture-town`). With Flame of Hope beside it
(`test/campaign.ts`; skipped alone): `test/scenes.test.ts`, Bolder's scene played and stopped by a map load, the
altar's and the intro's cinematics, the player's skip. A shot's NPC playing and running is tested with the campaign's
NPCs, in the campaign's own tests (test/npcs.test.ts, test/quests.test.ts). `Longshot.exe mod test game/mods/campaign-scenes` runs
them all.
