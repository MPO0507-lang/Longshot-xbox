# Quest (`flame.quest/6`)

A quest: steps in order, each done by talking to its NPC once what it needs is there. A step takes what it asks for,
sets the campaign's flags (and the game's own, when the file says so) and gives a reward; how many steps are done is kept with the playthrough
(`:quest.<id>`). What the NPC says is its [dialog](../../campaign-dialogs/docs/dialog.md)'s: a trigger on the step (`"when": { "step":
"<quest>/<step>" }`), and one on `waiting` for its words while the step still needs something.

The names in this page's examples (The Last Fire, the smith, Bolder, Nessa, Old Wren) are Flame of Hope's, the
campaign these mods were made for: in a campaign of your own they are your quests and NPCs. The names written
`Like_This` are the game's own.

A quest whose steps each have a `log` is in the game's own **quest log**, the Threads of Time (the
[quest-log mod](../../campaign-quest-log/README.md) gives it the campaign's name: Flame of Hope's is "Flame of Hope"): its name, and once a step is done its `log` (what
happened, and the hint for what to do next); after the last step, that step's text as the quest done. No window of the
campaign's: the game's menu shows it (Minus, its middle tab). The step's talk moves it on, as the game's own talks do.

```json
{
  "format": "flame.quest/6",
  "id": "the-last-fire",
  "name": "The Last Fire",
  "kind": "main",
  "steps": [
    {
      "id": "the-dying-forge",
      "npc": "smith",
      "log": {
        "text": "Brann the Smith's forge fire is dying. Ember ore from\nBolder's mine up the mountain would wake it.",
        "next": "Get ember ore from Bolder the Miner."
      }
    },
    {
      "id": "the-ore-vein",
      "npc": "miner",
      "needs": { "items": { "Item_Bomb": 5 } },
      "sets": [":HasEmberOre"]
    },
    {
      "id": "the-fire-wakes",
      "npc": "smith",
      "needs": { "flags": [":HasEmberOre", ":HasPearl"] },
      "sets": [":FlameBladeForged"],
      "gives": [{ "rupees": 50 }]
    }
  ]
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"flame.quest/6"` | required | The structure and its version (a file of versions 1 to 5 reads the same) |
| `id` | id | required | The quest's id |
| `name` | text | required | Its name (the quest log's title too) |
| `kind` | `"main"` or `"side"` | `"side"` | Where the game's quest log lists it: with the main story or the side events |
| `requires` | list of flags | none | Flags that must be set before its first step can be done |
| `steps` | list of 1 to 32 | required | Its steps, done in this order |
| `writesGameFlags` | list of 1 to 16 game flag names | none | **Opt-in**: the game's own flags its steps' `sets` write ([below](#writing-the-games-own-flags)). Each must be set by a step; a step's `sets` naming a game flag not listed here is refused as the game starts |

### A step

| Field | Type | | What |
|---|---|---|---|
| `id` | id | required | The step's id, once in the quest |
| `npc` | NPC id | none | Who it is done with, in its talk: an NPC of `data/npcs` (checked), new (its `look`) or a character of the game's taken (its npc.json's `takes`: [npc.md](../../campaign-npcs/docs/npc.md); taking it changes nothing of it by itself, and a step on it needs no NPCs mod). A game actor's name (`Npc_Hylia_012_Adult`) is refused as the game starts: it would have no talk of ours, and the quest would wait on it in silence; take the character with an npc.json and name that file's id. Without one the step is done by itself as soon as all it needs is there (checked a few times a second in play): it must then need something, a flag or an item (The Last Fire's `the-web-burns` needs `:WebBurnt`, which the burnt web's `gone` sets) |
| `needs` | `{ map, flags, items, rupees, brought }` | nothing | The map Link is in (`map`: one of the game's by its name, `KakarikoVillage`, either age's file; or one of the campaign's by its id, which asks for the maps mod: the game map it is made into, so a map laid with others in one counts in any of them). A step with no `npc` and a `map` is done as Link reaches it. Flags set (the campaign's `:name` or the game's), items held (`{ "Item_Bomb": 5 }`, a tier by its id), rupees, [carriables](carriable.md) brought (`["lost-cucco"]`: each put down by the step's NPC while the step is next; the step's `npc` is then an NPC of the campaign's, checked, and one step wants a carriable) |
| `takes` | boolean | `true` | Whether the items and rupees it needs are taken, or only shown |
| `past` | list of 1 to 16 flags | none | For a talk's step: flags that show the story has gone past it. Once all are set while the step is next, it is done with no talk: nothing is taken, what it `sets` and `gives` is still set and given, its `log` entry is written. Without it only the talk does the step, and a player who did things out of order is stuck behind it: The Last Fire's `a-stick-and-a-flame` (showing Old Wren the stick) is past once `:WebBurnt` is set, `free-at-last` (Bolder's thanks) once `:HeartContainerTaken` is. What the NPC's dialog does on that step (`does`) is not done: give `past` only to a talk whose dialog gives nothing the story needs |
| `sets` | list of flags | none | Set to 1 as it is done: the campaign's own (`:FlameBladeForged`: what an item's upgrade or a shop's offer may wait for), or one of the game's by its name when the file's `writesGameFlags` names it |
| `gives` | list of 1 to 8 | none | Each an `item` (`count`) and/or `rupees` |
| `hands` | list of 1 to 4 [carriables](carriable.md) | none | Handed to Link as it is done: each lies at his feet then, his to carry (`["lost-cucco"]`). One step hands a carriable (checked) |
| `log` | `{ text, next? }` | none | The game's quest log once it is done: `text` what happened (up to 200 characters; `\n` breaks a line, about 55 characters a line as the game's), `next` the hint for what to do next. Every step of a quest has one or the quest is not in the log |

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start (each step's NPC and items, its `hands` and `brought` against data/carriables) | Done: `game/campaign-lib/src/quests/catalog.ts` |
| Carriables handed and brought ([carriable.md](carriable.md)) | Done: `game/mods/campaign-quests/src/carry.ts`; its routes tested (`game/mods/campaign-quests/test/carry.test.ts`) |
| Talking to an NPC does the next step of each quest that is its own, when all is there (its dialog's trigger on the step says it; its `waiting` trigger while it still needs something) | Done: `game/campaign-lib/src/quests/runtime.ts`; "The Last Fire" played through in the fake game |
| The quests submod's debug page, "Quests": progress, the next step and what it still needs, Reset | Done |
| Talking in the game itself | The game's own talk ([dialog.md](../../campaign-dialogs/docs/dialog.md)) |
| In the game's quest log: each quest a challenge of the game's (a row of its Challenge table copied from a listed side event, `SubEvent_GetMelodySun`, with the quest's kind and steps; its entry in the log's own list, `Game/UI/ChallengeMenu/ChallengeMenuTable`, without which it is never shown; its texts `ChallengeMsg/Info_<name>.msbt` in every language; its progress the Enum flag `Step_<name>`: `NotReady`, `Ready`, the steps, `Complete`). A step's talk moves it with the game's challenge action (`ChallengeSystemActor.EventExecuteProgressChallengeStep`, as the game's opening does); the game does not save a mod's flag, so in play the flag is set when it is behind the quest's progress (never ahead of a talk's own move; put back whenever the value it should have goes back: the debug page's Reset, an older save loaded, a quest none of whose steps is done whose `requires` are no longer all set, which leaves the log again). The log's tab opened (`UI_IsFinishChallengeMenuOpenEvent`, `UI_IsOpenChallengeMenuOnce`: the game's story sets them, which a new campaign game skips; without, the tab is "???", "Unavailable right now.") | Done: `game/campaign-lib/src/quests/challenge.ts` (the names and values), `game/mods/campaign-quests/src/declare.ts` (the content), `src/log.ts` (the flag kept up), the talk's action in `game/mods/campaign-dialogs/src/declare.ts`; the flag's values in the fake game (`game/mods/campaign-quests/test/runtime.test.ts`, "a quest whose requires are no longer all set leaves the game's quest log again"; a campaign's own quests: `game/mods/campaign-quests/test/quests.test.ts`, run beside that campaign); in the game: the list shows "The Last Fire" at its first step after the smith's talk (2026-12-02); the page does not follow the flag set by this mod alone (2026-12-12: [Not yet](#not-yet)) |

## Writing the game's own flags

A step reads the game's flags as it reads the campaign's (`needs.flags`, `past`, `requires`: a name without `:`). It
**writes** one only when the quest's file says so: the flag in the file's `writesGameFlags`, then in a step's `sets`.

```json
{
  "format": "flame.quest/6",
  "id": "the-gate",
  "name": "The Old Gate",
  "writesGameFlags": ["Some.GameFlag"],
  "steps": [{ "id": "opened", "npc": "gatekeeper", "sets": [":GateQuestDone", "Some.GameFlag"] }]
}
```

(`Some.GameFlag` stands for a name of Longshot's flag list: the game's, as `game.flags` takes it.)

Read this before you write one:

- **It can skip or replay the game's events.** A flag the game sets as a cutscene ends skips that cutscene when a
  quest sets it first; a door's or a chest's flag opens it; a challenge's step moved on can leave one of the game's own
  quests half-done or unfinishable. Write only flags whose meaning you have checked in the game.
- **A switch or a counter, set to 1.** The game refuses a flag it does not let a mod write, or a name it does not have:
  the step is still done, and the quests mod's log names the flag once (`flags: the game's flag ... is not written`).
- **In the campaign's saves only.** A campaign's mods run only in its own playthroughs: the player's own story never
  sees the write.
- **The debug page's Reset** puts the quest back and clears the campaign's flags its steps set, never the game's.
- The quests mod holds `state.write` for it (it has it already: Link's rupees and items).

## Modelled from the game

| Model | What it says |
|---|---|
| `game/mods/campaign-quests/test/model/quest/biggoron-trades.json` (read by `game/mods/campaign-quests/test/model.test.ts`) | Two trades of the chain that ends with the Biggoron's Sword: the carpenters' boss (the saw for the broken sword), King Zora (the prescription for the frog), each named by the id of an npc.json that takes the game's character |

## Not yet

- **The game's quest log follows only a step done in a talk** (seen in the game, 2026-12-12). A talk moves the log with
  the game's own challenge action: the quest is listed, at its step, with its text and hint. The flag this mod sets
  itself (a step done by itself, the progress put back after a save is loaded, a Reset) is set and reads back right,
  but the log's page does not follow it: a step done by itself leaves the page at the last talk's step, and after a
  load the page is empty until a talk moves a quest again. What the game's page reads beside the flag is not known
  yet. A quest's progress itself is right and kept with the playthrough (the debug page shows it).
- A step against the clock (the game's frog that must reach the lab in time).
- A step done by something other than talking or a map reached: a place within a map, a minigame won (a step done by itself reads what the
  win left: The Last Fire's `the-pearl` needs the pearl, the Ember Pool's first prize, which Nessa's talk gives as the
  round is won; a step could need `:wins.<id>`).
- Branches: a step with two ways on.

## In a campaign of your own

- **What it needs beside it**: nothing it cannot start without. Its `mod.toml` names four mods, each optional (`"?
  <id>"`): the flags mod (a quest's progress `:quest.<id>`, a step's flags: without it no step is ever done), the items
  mod (a campaign's own items that a step needs, takes or gives), the NPCs mod (a new NPC of the campaign's a step is
  done with) and the maps mod (a carriable's home). What each adds, what is off without it and what is refused by name:
  the README's "Works alone / with". A step's words are the dialogs mod's, which this mod does not name: a quest with
  no dialog on its steps is never done in a talk (the dialogs mod checks that every step is said).
- **The quest log** holds the game's 20 entries: each logged quest takes the place of one of the game's own, from the
  last. Its texts are read in each of the game's languages: `{ "en": ..., "fr": ..., "pt-BR": ... }`, a region's own
  text before the language's, English where there is none.
- **Two steps of one look are never paid with the same items or rupees**: a step done by itself that takes what
  another just took waits for the next look.
- **Out of order**: give a talk's step its `past` flags when the story can go past it, or a player who did things in
  another order is stuck behind it.
- The debug page (the menu's Mods tab) shows each quest's progress and what its next step still needs, and resets one.
- A data file may name this page's schema for your editor: `"$schema": "<path to>/game/mods/campaign-quests/schemas/quest.schema.json"`.

## Versions

- **1** (2026-11-30): the first.
- **2** (2026-12-01): a step's words (`says`, `waiting`) are gone: the NPC's [dialog](../../campaign-dialogs/docs/dialog.md) says them (a trigger
  on the step, one on `waiting`). Migration: a version-1 file reads with its words dropped; write them in the dialog.
- **3** (2026-12-02): the quest's `kind` and its steps' `log`, for the game's quest log. Both optional: a version-2 file
  reads as it is (a side quest, not in the log).
- **4** (2026-12-09): a step's `past`. Optional: a version-3 file reads as it is.
- **5** (2026-12-10): the quest's `writesGameFlags`, and a step's `sets` on the game's own flags it names (opt-in).
  Optional: a version-4 file reads as it is (its `sets` were the campaign's flags only, which they still may be).
- **6** (2026-12-10): a step's `needs.map` (a map reached, the game's or the campaign's). Optional: a version-5 file
  reads as it is.
