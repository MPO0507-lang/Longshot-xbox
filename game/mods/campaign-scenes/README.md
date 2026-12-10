# Mapmaking toolbox: Scenes

`system/campaign-scenes`: the campaign's scenes (short cutscenes), an inline submod anchored at the campaign's
`data/` (it plays `data/scenes/<id>/scene.json`, format `flame.scene/1`: game/mods/campaign-scenes/docs/scene.md).

**For another campaign.** The mod holds no scene: it plays the ones of the campaign it is played with
(`data/scenes/<id>/`, each scene's cinematic and its files beside it; with no such folder, or no campaign at all, it
starts, reads nothing and does nothing). The names in these pages (Bolder, the Goron Chamber, the Flame Altar, the
flags `BoulderBlown` and `AltarLit`) are Flame of Hope's, given as examples: yours take their place. Beside it the mod
wants the flags mod (what starts a scene, and its `seen`: without it no scene plays), the maps mod (a scene plays in a
map of the campaign's, placed where that mod lays it) and, for a shot's NPC, whatever mod spawns the campaign's NPCs
to tell it their actors (`npcsHere`); a cinematic's item looks are the items mod's. A mistake in the data is said at
the game's start, with its file and the place in it (the mod's log: its start fails and it plays nothing); `mod check`
does not read a campaign's data.

| | |
|---|---|
| entry (`src/main.ts`, `src/runtime.ts`) | a scene whose `starts` flag is set while Link is in its map, and not yet `seen`, starts after its `after` seconds: the camera the scene's shot by shot (`camera.override`, cut or glided), the controller held (`pad.intercept`), a shot's NPC playing a state of its body and going to its `to`; at its end both are given back and its `seen` flag set. A map load, the menu or a load stops it unseen (a cinematic's sounds with it): it plays again the next time. Nothing starts until the playthrough's flags are read |
| export `npcsHere(keys)` | the campaign's NPCs spawned where Link is, `{ npc id: actor key }`: told at each change, so a shot finds its NPC's actor. The NPCs mod tells them by itself (its event `here`, which this mod hears: nothing to call); the export is for a campaign whose own code spawns its characters |
| shared code (`game/campaign-lib/src/scenes/scene.ts`, in the campaign's package, vendored) | the scene reader: the campaign's content module checks the scenes with it (their NPCs and maps the campaign's) |

It asks the maps submod where each map lies and which one Link is in (its export `laid`). Its flags are the
campaign's, kept with the playthrough by the flags submod (`@longshot/campaign-lib/flags/client`): it declares no content
of its own. Its manifest also names the pickups, shops and start mods, which it does not use (they were needed by its
tests before the shared code was a vendored package).

**Tests.** With no campaign beside it (the mod's folder alone): `test/alone.test.ts` (no campaign: it starts and reads
nothing), `test/fixture.test.ts` (a small campaign of its own, `test/fixture`) and `test/runtime.test.ts` (scenes over
`test/fixture-play`, the flags and maps mods stood in: the flags after a load, a cinematic stopped by a map load and
played to its end, a long frame over a short shot, an NPC made late, the camera held by another mod;
`test/fixture-missing` and `test/fixture-faulty`: a cinematic that is not there, or faulty). With Flame of Hope beside it
(`test/campaign.ts`; skipped alone): `test/scenes.test.ts`, Bolder's scene played and stopped by a map load, the
altar's and the intro's cinematics, the player's skip. A shot's NPC playing and running is tested with the campaign's
NPCs, in the campaign's own tests (test/npcs.test.ts, test/quests.test.ts). `Longshot.exe mod test game/mods/campaign-scenes` runs
them all.
