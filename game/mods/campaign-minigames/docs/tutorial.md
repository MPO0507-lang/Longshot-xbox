# Tutorial: a minigame of your own, from nothing to a round won in the game

You make a small timed game: rupees set out around Link, picked up before the clock runs out, for a prize. You
start it first from the minigames' debug page, then give it a host who offers a round when Link talks to her. It
takes about twenty minutes. Every command runs from the campaign's root (the folder with `mod.toml`).

It is written in Flame of Hope, the campaign these mods come from: `game/mods/campaign-minigames` is the mod's folder there, the
new game opens in its village Emberfall, and step 5's NPC is the one of the NPCs' tutorial. In a campaign of your
own the steps are the same, with your campaign's folder, your maps and your NPC.

The minigame here is `tutorial-dash`, a throwaway: step 7 removes it. For a real one, pick its id and keep it.

## What you need

- Longshot with your own game set up (the builder, `Longshot.exe` below, finds it).
- The campaign's folder, once set up: `npm install`.
- The format's reference beside you: [minigame.md](minigame.md).

## 1. Write its file

Make the folder `data/minigames/tutorial-dash/` and in it `minigame.json`:

```json
{
  "format": "flame.minigame/1",
  "id": "tutorial-dash",
  "name": { "en": "The Rupee Dash", "fr": "La Course aux rubis" },
  "kind": "dive",
  "time": 30,
  "origin": "player",
  "targets": [
    { "actor": "Obj_Rupee_Green", "at": [3, 0.5, 0] },
    { "actor": "Obj_Rupee_Green", "at": [-3, 0.5, 0] },
    { "actor": "Obj_Rupee_Blue", "at": [0, 0.5, 4] }
  ],
  "prizes": [{ "rupees": 20 }, { "rupees": 5 }]
}
```

- `kind: "dive"` is the one kind so far: things set out, each counted once the game takes it away (a rupee Link
  touches). It needs no water: these lie on the ground.
- `origin: "player"` measures each `at` from where Link stands as the round starts, in metres, y up. With
  `origin: "map"` they are measured from the map's origin, and `map` names the map: the Ember Pool Dive's way.
- `targets` are the game's actors by name. `Obj_Rupee_Green` and `_Blue` are the game's rupees; any name of
  `Longshot.exe mod data --lists actors` works (write that list outside the campaign's folder: never commit it).
- `prizes`: the first win gives 20 rupees, every win after it 5.
- No `fee`: a round is free.

## 2. Check it, headless

```sh
Longshot.exe mod check --types .
Longshot.exe mod test game/mods/campaign-minigames
```

A field it does not know, a value out of range or a prize item the campaign lacks fails the tests, naming the file
and the field: `mod test` plays the campaign, whose mods read its data as the game's start does. `mod check` reads
the code and the manifests, not the campaign's data.

## 3. Play a round from the debug page

```sh
LONGSHOT_DEV_MODS="$PWD" Longshot.exe mod run "$PWD"
```

1. Start a **new game**: the campaign opens in Emberfall, Link before the forge. Walk him a few steps onto the
   square's open, flat ground.
2. Open the menu (<kbd>F1</kbd>), the **Mods** tab, **Mapmaking toolbox: Minigames**, then **Open debug page**.
3. On the **tutorial-dash** row, press **Start tutorial-dash**, then close the page (<kbd>Esc</kbd>).
4. Three rupees lie around Link. The HUD's line reads `0 / 3` and the seconds left.
5. Pick all three up before the clock runs out. The round is won, and 20 rupees are given. In a new game, the
   first green rupee and the first blue one Link ever picks up are held up as the game does it ("You got a green
   rupee!"): press <kbd>A</kbd> to go on. The round's clock keeps running meanwhile.

The page's row shows the wins (`:wins.tutorial-dash`, a campaign flag kept with the playthrough), the next prize and
how the last round ended. Let the clock run out or walk into another map, and the round is lost: what is left is
taken away. **Stop tutorial-dash** ends a round at once.

## 4. Sounds (optional)

A round can play its own music while the clock runs, and a sound on a win and on a loss. Each is a file of the
minigame's folder (`.ogg` or `.wav`):

```json
  "music": "round.ogg",
  "win": "win.ogg",
  "lose": "lose.ogg"
```

Any sound of your own does. (Flame of Hope's `tools/make_minigame_sounds.py` makes stubs to start from, as its Ember
Pool Dive's are.)

## 5. A host who offers a round

A round is usually started by talking to its host, an NPC of the campaign. Make one as in the [NPCs
tutorial](../../campaign-npcs/docs/tutorial.md) (`tutorial-npc`, Tamsin, in Emberfall's square), then:

- in `data/minigames/tutorial-dash/minigame.json`, add `"host": "tutorial-npc"`;
- in `data/npcs/tutorial-npc/npc.json`, add `"talk": { "minigame": "tutorial-dash" }`;
- in `data/npcs/tutorial-npc/dialog.json`, ask the question ([dialog](../../campaign-dialogs/docs/dialog.md)):

```json
  "triggers": [
    {
      "id": "dash",
      "inquiries": ["Three rupees, thirty seconds. Want to try?"],
      "ask": {
        "yes": "Let's go!",
        "no": "Not now.",
        "declined": ["Come back when you feel quick."]
      }
    }
  ]
```

```sh
Longshot.exe mod test game/mods/campaign-minigames
Longshot.exe mod test game/mods/campaign-npcs
```

Run the game, start a new game and talk to Tamsin. Answer **Let's go!**: the round starts where Link stands.

To have Tamsin give each prize herself, the way the game's minigame hosts do, add one trigger for each prize **before**
the question. When a round is won she speaks to Link at once and hands the prize over in the game's item-get:

```json
    { "id": "dash-won", "when": { "won": "tutorial-dash", "prize": 1 }, "inquiries": ["Quick feet! Twenty rupees, as promised."] },
    { "id": "dash-again", "when": { "won": "tutorial-dash", "prize": 2 }, "inquiries": ["Again! Here's your five."] },
```

A prize with no trigger is put in the purse (or the pouch) as soon as the round is won.

## 6. Only once something is done (optional)

`"requires": [":tutorial-greeted"]` holds the minigame back until that campaign flag is set: the debug page's
**Start** stays off (its row says `cannot start: needs :tutorial-greeted`), and a yes to the host starts no round. The [flags tutorial](../../campaign-flags/docs/tutorial.md) sets such a
flag from a talk.

## 7. Clean up (the throwaway)

```sh
rm -r data/minigames/tutorial-dash
Longshot.exe mod test game/mods/campaign-minigames
```

If you made Tamsin for step 5, remove `data/npcs/tutorial-npc` too. The saves you played belong to the campaign's
playthroughs, so they are disposable.

## Next

- The rupees thrown out by the host, the camera on them (`throw`), as Nessa throws hers into the Ember Pool:
  [minigame.md](minigame.md).
- Hide-and-seek, the other game of this submod: NPCs hidden across the maps, found by talking to them:
  [seek.md](seek.md).
