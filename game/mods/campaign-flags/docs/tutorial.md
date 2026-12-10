# Tutorial: a campaign flag, set by a talk and read by the rest

A campaign flag (`:id`) is a whole number kept with the playthrough, shared by every system of the campaign. A talk
sets it, and a second talk, an NPC's day, a minigame, a shop or a quest reads it. You make one: an NPC whose first
talk sets `:tutorial-greeted`. Her second talk reads it, and once it is set she moves to another place. You watch
and flip the flag on the campaign's debug page, and see it kept by a save. It takes about twenty minutes. Every
command runs from the campaign's root (the folder with `mod.toml`).

The NPC and the flag here are throwaways: step 7 removes them. The map (`emberfall`), the place Link starts at and
the lines are Flame of Hope's, as examples: in a campaign of your own, name one of your maps and a place in it where
the tutorial says `emberfall`, and read "the campaign" as yours.

## What you need

- Longshot with your own game set up (the builder, `Longshot.exe` below, finds it).
- The campaign's folder, once set up: `npm install`.
- The NPCs and dialogs mods (the tutorial's NPC and her talks are theirs), and the campaign's debug page (its Flags
  tab, step 4).
- The flags submod's page beside you: [README](../README.md).

## 1. Name the flag

A campaign flag is named `:` and an id: `:tutorial-greeted` (a letter, then letters, digits, `_`, `-` and `.`, 64 at
most). It needs no declaration. The first file that sets or reads it names it. Until something sets it, it is 0;
`set` makes it 1 and `clear` 0.

The game's own flags are read by their names, without the `:` (`when.flags: ["<GameFlag>"]`), and the campaign never
sets them.

## 2. An NPC whose talk sets it

Make `data/npcs/tutorial-npc/npc.json` (the [NPCs tutorial](../../campaign-npcs/docs/tutorial.md) explains each field):

```json
{
  "format": "flame.npc/2",
  "id": "tutorial-npc",
  "name": { "en": "Tamsin", "fr": "Tamsin" },
  "look": "Npc_Hylia_003_Child",
  "age": "child",
  "day": [
    { "map": "emberfall", "go": [8.5, 0, 3], "face": 180 }
  ]
}
```

And beside it, `dialog.json`, its words ([dialog](../../campaign-dialogs/docs/dialog.md)):

```json
{
  "format": "flame.dialog/2",
  "id": "tutorial-npc",
  "npc": "tutorial-npc",
  "triggers": [
    {
      "id": "again",
      "when": { "flags": [":tutorial-greeted"] },
      "inquiries": ["You again! Still no fire in the forge."]
    },
    {
      "id": "first",
      "inquiries": ["Oh, hello. I'm Tamsin."],
      "does": { "set": [":tutorial-greeted"] }
    }
  ]
}
```

The triggers are tried in order, and the first that holds is said. Before the flag is set, `again` does not hold,
so `first` is said, and it sets the flag as its last line closes. From then on, `again` holds.

## 3. Check it, headless

```sh
Longshot.exe mod check --types .
Longshot.exe mod test game/mods/campaign-npcs
Longshot.exe mod test game/mods/campaign-flags
```

`mod check` checks the code and the manifests, not the data: a mistake in the two files above is said by the tests
that read the campaign's data (`mod test game/mods/campaign-npcs`, `mod test game/mods/campaign-dialogs`, `mod test .`), and by the game as it
starts.

## 4. See it in the game, and on the debug page

```sh
LONGSHOT_DEV_MODS="$PWD" Longshot.exe mod run "$PWD"
```

1. Start a **new game**: the campaign's start (Flame of Hope's: Emberfall, Link before the forge). Tamsin stands
   where her `go` says, a few steps behind him there.
2. Open the menu (<kbd>F1</kbd>), the **Mods** tab, the campaign (**Flame of Hope**), then **Open debug page**. Its **Flags** tab
   lists every campaign flag the data names: `:tutorial-greeted` reads `0`.
3. Close the page and talk to Tamsin: *"Oh, hello. I'm Tamsin."*
4. Open the page again: `:tutorial-greeted` reads `1`. Talk to her again: *"You again! ..."*
5. On the page, press **Clear :tutorial-greeted**, then talk to her: she says her first line again. The page's
   button sets and clears any flag at once, so you can try each step without playing up to it.

## 5. Kept with the playthrough

Set the flag (talk to her, or press **Set**), then save the game. Quit, run the game again, and **continue** that
save: the page reads `1`, and Tamsin says her second line. A load brings back the save's flags, and going back to an
older save drops the ones set after it.

## 6. The flag moves her

Other data reads the same flag. Give Tamsin's day a second action that holds only while it is set (`while`,
[npc.md](../../campaign-npcs/docs/npc.md)), and a walk to get there:

```json
  "moves": { "walk": { "play": "Walk", "speed": 1.2 } },
  "day": [
    { "at": "6:00", "map": "emberfall", "go": [8.5, 0, 3], "face": 180, "while": "!tutorial-greeted" },
    { "at": "6:00", "map": "emberfall", "go": [-3, 0, 4], "face": 90, "while": "tutorial-greeted" }
  ]
```

An NPC's `while` names the campaign flag by its id alone, without the `:` (`tutorial-greeted` is `:tutorial-greeted`), and `!` before it means "while unset". The two actions start at the same hour, and their `while` tells them apart.
`mod test game/mods/campaign-npcs`, run the game, start a new game and talk to her: as her line closes, she walks to her second
place. Clear the flag on the page and she walks back.

The same flag can hold back a minigame (`requires`, [minigames tutorial](../../campaign-minigames/docs/tutorial.md)), a shop's
offer, or a quest.

## 7. Clean up (the throwaway)

```sh
rm -r data/npcs/tutorial-npc
Longshot.exe mod test game/mods/campaign-npcs
```

The flag goes with it: nothing names it any more. The saves you played belong to the campaign's playthroughs, so they
are disposable.

## From code

A mod reads and sets flags through this submod's exports, calls between mods
(`import { all, set } from "mod:system/campaign-flags"`, with the flags mod in its `dependencies`), and hears
`changed` and `reset`. A system that reads flags every frame keeps a copy of its own: the shared package's client
(`@longshot/campaign-lib/flags/client`: `flagsReady`, `getFlag`, `setFlag`) is that copy, and what every system of the
toolbox uses. The [README](../README.md) has both, what a flag's name and value may be, and what the title screen and
a load do.

## The game's own flags

Everything above is a flag of your campaign's (`:` and an id). The game's own story flags (a cutscene seen, a door
opened) are named without the `:`, as Longshot's name list writes them, and every structure that reads a flag reads
them the same way: a step's `needs.flags`, a scene's `starts`, the finale's `when`. Writing one is opt-in: the file
names it in its `writesGameFlags` (a quest, [quest.md](../../campaign-quests/docs/quest.md)), and the
[README](../README.md#the-games-own-flags-read-watched-written-opt-in) says what such a write can skip or replay. It
stays in your campaign's saves.
