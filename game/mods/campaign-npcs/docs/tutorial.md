# Tutorial: an NPC of your own, from nothing to talking to it in the game

You add a character to the campaign, stand it in Emberfall's square where a new game's opening leaves Link, place it exactly
with the NPCs' debug page, give it a word to say, and walk it to a second place later in the day. It takes about
twenty minutes. Every command runs from the campaign's root (the folder with `mod.toml`).

**In a campaign of your own.** The tutorial is written in Mapmaking toolbox: `emberfall` is its town's map, the forge and
the square are places of it, and "Mapmaking toolbox: NPCs" is this mod's name there. In your campaign, write your own
map's id for `emberfall` (a folder of your `data/maps`, or one of the game's maps by its name), and take every spot
from the game with the debug page (step 5) instead of the numbers below. Where the mods are not in your campaign's
folder (`game/mods/campaign-npcs`) but installed, test them where they are.

The NPC here is `tutorial-npc`, a throwaway: step 8 removes it. For a real one, pick its id and keep it.

## What you need

- Longshot with your own game set up (the builder, `Longshot.exe` below, finds it).
- The campaign's folder, once set up: `npm install` (only where the mods are in the campaign's folder with their
  shared package, as in Flame of Hope).
- The format's reference beside you: [npc.md](npc.md).

## 1. Pick its look

An NPC is the game's plain villager with another character's body: its **look**. A look is the name of one of the
game's characters. The names come from your own game, so these docs never list them. Get them on your PC:

```sh
Longshot.exe mod data --lists actors --out ~/longshot-actors.json   # outside the campaign's folder: never commit it
```

The Hylian villagers are `Npc_Hylia_<nnn>_Child` and `_Adult`. A look that walks has the `Walk` state:
[npc.md, Moves](npc.md#moves) lists the ones tried in the game. This tutorial takes `Npc_Hylia_003_Child`, which
walks. With the catalog set up in Blender ([game/campaign-tools/catalog](../../../campaign-tools/catalog/README.md)), each look is also a model in the
asset browser's Actors.

## 2. Write its file

Make the folder `data/npcs/tutorial-npc/` and in it `npc.json`:

```json
{
  "format": "flame.npc/4",
  "id": "tutorial-npc",
  "name": { "en": "Tamsin", "fr": "Tamsin" },
  "look": "Npc_Hylia_003_Child",
  "age": "child",
  "day": [
    { "map": "emberfall", "go": [8.5, 0, 3], "face": 180 }
  ]
}
```

- `day` holds one action: from the start of the day, in the campaign's map `emberfall`, it stands at `go`.
- `go` is in the map's own metres, `[x, y, z]`, y up: `[8.5, 0, 3]` is a few steps behind Link where the opening leaves
  him, before the forge. `face` is the way it looks, in degrees about the up axis.
- A day of one action needs no `at`.

## 3. Check it, headless

```sh
Longshot.exe mod check --types .
Longshot.exe mod test game/mods/campaign-npcs
```

`mod check` checks the mods' code and manifests; it does not read the campaign's data, so a mistake in `npc.json`
still gives "no problems" there. `mod test` reads every NPC of `data/npcs` with the campaign beside it, over the fake
game: a field it does not know or a value out of range fails there, naming the file and the field (as the game's
start does, in its log), so fix it before you play.

## 4. See it in the game

```sh
LONGSHOT_DEV_MODS="$PWD" Longshot.exe mod run "$PWD"
```

Start a **new game**. The campaign opens in Emberfall ([start](../../campaign-start/docs/start.md)), and its opening leaves Link
before the forge. Turn round: Tamsin stands a few steps behind him. The NPCs spawn once the playthrough has begun, about two seconds after the arrival.

Nothing there? The log (`Longshot.exe`'s console) says why, on a line starting with this mod's id
(`system/campaign-npcs:` in Flame of Hope). A look the game lacks is named there.

## 5. Place it exactly: the debug page

A spot typed by hand is rarely right: it floats or sinks. Let the game measure it:

1. Walk Link to where Tamsin should stand.
2. Open the menu (<kbd>F1</kbd>), the **Mods** tab, this mod (**Mapmaking toolbox: NPCs** there), then **Open debug page**.
3. On Tamsin's row, press **Place tutorial-npc here**. The page shows, and the log writes, the data's line:
   `tutorial-npc day[0] (emberfall) go: [4.62,0.01,15.8]`: Link's spot set on the ground, in the map's own metres
   (also in a map joined beside another).
4. Press **Ground tutorial-npc** to check a spot: how far the data's spot of the hour is from walkable ground.
   `0.0 m off` is on the ground.

Copy the numbers into `go`, quit the game, and run it again: Tamsin stands there.

## 6. Give it something to say

What an NPC says is its dialog's, the dialogs submod's ([dialog](../../campaign-dialogs/docs/dialog.md)). Beside `npc.json`,
add `dialog.json`:

```json
{
  "format": "flame.dialog/2",
  "id": "tutorial-npc",
  "npc": "tutorial-npc",
  "triggers": [
    { "id": "everyday", "inquiries": ["The forge has been cold for days."] }
  ]
}
```

Run the game again. Walk up to Tamsin: the game's **Talk** prompt shows. Press <kbd>A</kbd>: her line is in the game's
message box.

## 7. A second place, walked to

Give the day a second action, later. Tamsin walks there on her own, with her look's walk:

```json
  "moves": { "walk": { "play": "Walk", "speed": 1.2 } },
  "day": [
    { "at": "6:00", "map": "emberfall", "go": [8.5, 0, 3], "face": 180 },
    { "at": "10:00", "map": "emberfall", "go": [-3, 0, 4], "face": 90 }
  ]
```

- With two actions, each needs its `at`. Each holds until the next one's hour.
- `moves.walk` is how she walks between them. Every NPC the runtime moves needs one, so `mod test` refuses a day
  that moves without it.
- A new game begins at 9:00 ([start](../../campaign-start/docs/start.md)). At 10:00 of the game's clock, about 12 real minutes
  later, she walks from the square to her second place. To see it sooner, set the first `at` to `6:00` and the second to
  `9:15`.

`mod test game/mods/campaign-npcs`, then run the game: she stands in the square, then walks to `[-3, 0, 4]` and turns to face 90.

## 8. Clean up (the throwaway)

```sh
rm -r data/npcs/tutorial-npc
Longshot.exe mod test game/mods/campaign-npcs
```

The saves you played belong to the campaign's playthroughs, so they are disposable.

## 9. Take a character of the game's instead

To change one of the game's own characters (a Kakariko villager's day, its name, its words) you do not copy it: you
write a file that **takes** it, and only what the file states changes ([npc.md](npc.md#a-character-of-the-games-takes)).

1. Write its starting file, one of two ways:
   - **In the game**: walk up to the character (its Talk prompt shown), open the debug menu's NPCs page and press
     **Take this one**. The page shows, and the log writes (`npc take: ...`), a ready `npc.json` that takes the
     character Navi attends to at its placement in that map (the one nearest to it, when the map places it twice),
     and its `dialog.json`'s skeleton.
   - **From the catalog**: on your PC, `Longshot.exe mod catalog --maps KakarikoVillage_Child` writes every placement
     of the map and each character's schedule (made from your game: never commit it). Then, from the campaign's
     root, `python3 -I game/mods/campaign-npcs/tools/take.py Npc_Hylia_012_Child --map KakarikoVillage_Child --catalog <its
     folder>` writes `data/npcs/<id>/npc.json`, and beside it `game-day.json`: the character's own day in every state
     of the story, as `day` rows to copy from. `game-day.json` is your game's (the campaign's `.gitignore` keeps it
     out of git, and `mod check` refuses the folder while it is there): copy what you need, then delete it.
2. Save it as `data/npcs/<id>/npc.json`. As it is, it changes nothing: run the game and the character is the game's.
3. Add a `name` (its name in the talk box), or a `day` (its whole day: every action in its map, no `map` needed),
   or a `dialog.json` beside it (its words, with the dialogs mod). Each changes that part only. A dialog trigger with
   `"when": { "shown": "<item>" }` answers that item shown to it, in place of the game's own show for that character
   ([dialog.md](../../campaign-dialogs/docs/dialog.md), `shown`); a dialog without one leaves its show the game's. A dialog
   with `"while": ":some-flag"` is its talk only while that flag is set, the game's own talk (a keeper's shop) while it
   is clear ([dialog.md](../../campaign-dialogs/docs/dialog.md#a-taken-characters-talk-under-a-flag-while)). A `place`
   (`{ "go": [x, y, z], "face": 90 }`) moves where the game places it, keeping its day; `changes` moves one place of
   its game day (`anchor`, the place's placement id) or gives it a new path to walk (`rail`)
   ([npc.md](npc.md#its-placement-its-places-its-path)).

```json
{
  "format": "flame.npc/4",
  "id": "tutorial-boss",
  "takes": { "actor": "Npc_Hylia_012_Child", "map": "KakarikoVillage", "placement": "<its placement id>" },
  "age": "child",
  "name": { "en": "Old Mutoh" }
}
```

To see a game character live its day, begin the new game in a map of the campaign's own (Flame of Hope does): a new
game begun in the game's own opening holds the clock at 6:00 until the story frees it.

## Next

- A place's work sound and a voice: `sound` and `voice` ([npc.md](npc.md)), any `.wav` or `.ogg` in the NPC's folder
  (Flame of Hope makes its own with its `tools/make_npc_sounds.py`).
- A pose held at a place (`pose`), a part of the day only while a flag holds (`while`): the [flags
  tutorial](../../campaign-flags/docs/tutorial.md) sets one from a talk.
- Running a minigame: `talk.minigame` ([minigames tutorial](../../campaign-minigames/docs/tutorial.md)).
