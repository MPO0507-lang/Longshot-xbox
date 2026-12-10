# Tutorial: where and when a new game begins

The start is one file, `data/start/start.json`. You move a new game's beginning from Emberfall's gate into the
Cinder Hall at its door, set it to begin in the evening, see both in the game, then put the campaign's own start
back. It takes about ten minutes. Every command runs from the campaign's root (the folder with `mod.toml`).

This changes the campaign's real start, so work on a copy you can throw away (a branch or a worktree of your own),
and put the file back at the end (step 6).

The maps and arrival points here are Flame of Hope's (`emberfall`, `cinder-hall`), as examples: in a campaign of
your own, read them as two of your maps, each with an arrival point.

## What you need

- Longshot with your own game set up (the builder, `Longshot.exe` below, finds it).
- The campaign's folder, once set up: `npm install`.
- The format's reference beside you: [start.md](start.md).

## 1. Read the start as it is

`data/start/start.json`:

```json
{
  "format": "flame.start/1",
  "skip": ["Opening_Introduction", "Opening_LoadingKokiriForest"],
  "arrive": "emberfall:Gate",
  "hour": 9
}
```

- `skip`: the game's own opening, its intro video and the Kokiri Forest load after it, skipped while the campaign is
  played (the same two Longshot's **Skip opening** setting skips).
- `arrive`: a new game begins in the campaign's map `emberfall` (`data/maps/emberfall`), at its arrival point `Gate`.
- `hour`: the game's clock is set to 9:00 as a new playthrough begins.

## 2. Find an arrival point

An arrival point is an empty with `start = "<name>"` in a map's Blender scene ([map](../../campaign-maps/docs/map.md)):
open `data/maps/<id>/map.blend` and look for the empties named in the Object properties' custom properties.
Flame of Hope's maps, with their arrivals (yours are the ones your own scenes name):

| Map | Arrivals |
|---|---|
| `emberfall` | `Gate`, `FromCinderHall`, `FromEmberMine`, `FromKidsHideout` |
| `cinder-hall` | `Door` |
| `kids-hideout` | `FromEmberfall` |

An exit of another map (`exit = "cinder-hall:Door"`) names its arrival the same way.

## 3. Begin in the Cinder Hall, in the evening

Change two lines:

```json
  "arrive": "cinder-hall:Door",
  "hour": 20
```

`hour` is from 0 to 23.99 (`20.5` is half past eight). Then:

```sh
Longshot.exe mod check --types .
Longshot.exe mod test game/mods/campaign-start
```

A value out of range, or an `arrive` not written `<map>:<arrival>`, fails the test, naming the field (`mod check`
checks the code and the manifests, not the data: the tests and the game's start read it).

## 4. See it in the game

```sh
LONGSHOT_DEV_MODS="$PWD" Longshot.exe mod run "$PWD"
```

Start a **new game**. No opening plays, and the game loads the Cinder Hall at once: Link stands at its door, facing
the way the arrival's arrow points. Step out into Emberfall: the sky is the evening's and the lamps are lit.

An arrival the campaign's maps do not have is refused by the maps mod as the game starts: the log (`Longshot.exe`'s
console) says `data/start/start.json at arrive: <map>:<arrival> is no arrival point of the campaign's maps`.

## 5. What `skip` is for (read, don't change)

`skip` takes the game's one-shot events by their own names. An event with no branch for a skip can leave the game
waiting, so skip only events a game run has shown to end cleanly. The opening's two are the ones Longshot's Skip
opening skips: leave them as they are.

## 6. Put the start back

```sh
git checkout -- data/start/start.json
Longshot.exe mod test game/mods/campaign-start
```

A new game begins at Emberfall's gate at 9:00 again. The saves you played belong to the campaign's playthroughs, so
they are disposable.

## Next

- A new arrival point of your own: an empty with `start = "<name>"` in a map's scene, exported with the maps' tools
  ([maps](../../campaign-maps/README.md)).
- Once the playthrough is in play at the arrival, the submod sets the campaign flag `:start.begun`, and the NPCs
  spawn after it ([NPCs tutorial](../../campaign-npcs/docs/tutorial.md)).
- **Begin in one of the game's own maps**, adult, with a bottle (a campaign with no map of its own, or one that opens
  in Hyrule as the game draws it): write the start as below (version 2), start a new game, and once the game's
  opening is over Link is made adult, taken to the village by the game's own travel and given the bottle, once.
  The start position's name is the game map's own (left out: its first entrance).

  ```json
  {
    "format": "flame.start/2",
    "skip": ["Opening_Introduction", "Opening_LoadingKokiriForest"],
    "arrive": "KakarikoVillage",
    "age": "adult",
    "gives": [{ "item": "Item_Bottle" }]
  }
  ```

  Every field: [start.md](start.md) ("In one of the game's maps").
