# Dialog (`flame.dialog/2`)

What an NPC says, through the game's own talk: Link walks up, the game's Talk prompt shows, A starts it, and the lines
show in the game's message box. A dialog is **triggers** (the moments the NPC speaks), each a list of **inquiries**
(the lines it says in turn: a text, a sound, an animation). A trigger holds by its requirements (`when`), is said a
number of times at most (`uses`) and does something once said (`does`: items or rupees given, flags set or cleared,
so one talk opens another trigger, a quest or a door). One dialog an NPC, in its NPC's folder (`data/npcs/<npc>/dialog.json`, beside its `npc.json`), its
sounds beside it.

The names in this page's examples (the smith, Nessa the diver, Bolder, The Last Fire, the Sun Pearl, the Tux Mask)
are Flame of Hope's, the campaign these mods were made for: in a campaign of your own they are your NPCs, quests and
items. The names written `Like_This` are the game's own.

```json
{
  "format": "flame.dialog/2",
  "id": "smith",
  "npc": "smith",
  "triggers": [
    {
      "id": "the-dying-forge",
      "when": { "step": "the-last-fire/the-dying-forge" },
      "inquiries": [
        { "text": "My forge fire is dying.", "sound": "sigh.wav", "animation": "TalkMonolog" },
        "Ember ore from Bolder up the mountain would wake it."
      ]
    },
    {
      "id": "spare-shield",
      "when": { "at": "forge", "lacks": ["Item_Shield_Deku"] },
      "uses": 1,
      "inquiries": ["No shield? Take this old one."],
      "does": { "gives": [{ "item": "Item_Shield_Deku" }], "set": [":smith-gave-shield"] }
    },
    { "id": "night", "when": { "hours": ["20:00", "6:00"] }, "inquiries": ["Forge's cold. Come back by day."] },
    { "id": "everyday", "inquiries": ["Steel needs fire, and fire needs feeding."] }
  ]
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"flame.dialog/2"` | required | The structure and its version |
| `id` | id | required | The dialog's id: its folder's name, as its NPC's (checked). It names its lines' labels and its triggers' counts |
| `npc` | NPC id | required | Who speaks: an NPC of `data/npcs`, one dialog an NPC (checked) |
| `triggers` | list of 1 to 64 | required | Tried in this order: **a trigger on a quest step done now** (`when.step`, its needs all there) **first, wherever it is in the list**; else the first that holds, in the list's order ([below](#the-order-a-talk-tries-its-triggers-in)) |
| `turn` | `true` / `false` | `true` | A character of the game's taken (the NPCs mod's `npc.json`: `takes`) only: its talk starts with it turning its whole body to Link, as the game's own talks do (the game's `EventNPCTurnToTarget`; on a Longshot without `content.patch.vector`, its head and shoulders only, said once in the log); `false` keeps it facing its work (a guard at his post). Refused on a new character (`look`): its copy's talk turns it already |
| `while` | flag | (always) | A character of the game's taken (`takes`) only: this dialog (and a keeper's sale in it) is its talk **only while this flag is set**; while it is clear the character has its own whole game talk, its shop, its game or its task with it ([below](#a-taken-characters-talk-under-a-flag-while)). The campaign's flag (`":stand-open"`) or one of the game's by its name. Left out: this dialog always, in place of its own. Refused on a new character (`look`), whose talk is this dialog alone |

### A trigger

| Field | Type | | What |
|---|---|---|---|
| `id` | id | required | Once in the dialog |
| `when` | object | always | Its requirements: every condition it names holds (below) |
| `inquiries` | list of 1 to 16 | required | Its lines, in order |
| `ask` | object | none | Its last line asks the game's two-way question (below) |
| `uses` | 1 to 999 | no end | Said at most this many times in a playthrough (its count `:said.<dialog>.<trigger>`), then passed over for the next trigger that holds |
| `does` | object | nothing | What saying it does, as its last line closes (below) |

### Its requirements (`when`)

| Field | What |
|---|---|
| `step` | `<quest>/<step>`: the NPC's quest step this talk does now (all it needs there). When the quest is in the game's quest log, the talk moves it on there as its last line closes (the game's own challenge action) |
| `waiting` | The NPC's step that is next but still needs something; or a step done by itself (no `npc`, any NPC may wait on it): Nessa's words while The Last Fire waits for the pearl |
| `flags` / `unset` | Flags all set / none set (the campaign's `:id`, the game's by name). For what Link carries, ask the item (`has`, `lacks`) rather than a flag set when he got it |
| `hours` | `[from, to]`, whole or `"h:mm"`, across midnight when `from` is later. Midnight is `0` or `"24:00"` (nothing past it): `[18, 0]` is the evening, `[0, 6]` the small hours; two hours that are the same are refused |
| `at` | The action of the NPC's day it is at now, by its `id` (data/npcs: an action's `id`; checked). A taken character's (`takes`) needs its `day` of the NPCs mod's, so the NPCs mod (refused by name without it); it holds by the hour, the game walking it there |
| `going` | The action of the NPC's day it is **on its way to**, by its `id` (checked): walking to its place in a campaign map, or walking its round (a `walk` action), with its look's `moves` (the NPCs mod's `docs/npc.md`, "moves"). Once it stands there, `at` holds instead. A hider's spots are all `hide`. Not for a taken character (`takes`, refused): the game walks it and does not say where to |
| `has` | Items Link has, each at least that many: `{ "Item_Scale_Silver": 1 }` (the game's by name, a campaign tier by id). A campaign tier counts its item's later tiers too: an upgrade replaces the tier it improves, so `ember-blade-2` holds with the Sunfire Blade (`ember-blade-3`) in hand, and `lacks: ["ember-blade-2"]` means neither. A name in lower case is a tier of the campaign's items (checked, here and in `lacks`, `wearing`, `shown` and a gift's `item`: a mistyped one is refused when the data is read) |
| `lacks` | Items Link has none of, a list: `["pearl"]` (the game's by name, a campaign tier by id; a tier and its item's later ones, as `has`) |
| `wearing` | What Link wears, any one of a list: `["tux-mask"]` (a head armor of the game's by name, `Armor_Child_Mask_Keaton`; a campaign tier by id). Worn is its actor standing at Link's feet, as the game sets a worn armor's (a campaign tier's: the very item the items mod made of it, by its whole name, `Armor_<the items mod's word>_TuxMask`: not the game's mask it is made from, nor another mod's actor that ends in the same name). Each NPC has a line for the Tux Mask before its everyday words: the game's villagers answer masks the same way |
| `shown` | An item Link **shows** the NPC with the game's own show: `"pearl"` (a campaign tier by id, or the game's name). Picked in the item selector (L1) and used before the NPC (ZR, from where its Talk prompt shows), the game holds it up and plays the NPC's **show**: a flow and EventSetting row of its own beside its talk (`<word>_Show_<npc>`), which its `ShowItemReplaceEventParam` names (a copy of a guard's, `Npc_Hylia_Soldier_003`, who wants Zelda's Letter: the item shown is built on `Item_ZeldaLetter`, Not yet below). A new character's copies get it from the NPCs mod. **A character of the game's taken** (`takes`) gets it from this mod with its talk (Longshot's `changeActor` `gameParams`): its own show, the game's (an item the game has it want), is **replaced** by yours, every one of it, everywhere, while the campaign is played; a taken character whose dialog has no `shown` keeps the game's show. A trigger with `shown` is said there only, never in the talk; Link has the item. A show asks nothing (no `ask`). An NPC's show answers **one item** (checked): the game plays the show without saying which item was shown, so its triggers may differ by their other requirements, not by the item. Flame of Hope's smith's second forge: `{ "step": "the-last-fire/the-second-forge", "shown": "pearl" }` |
| `won` | The NPC's own minigame (its npc.json's `talk.minigame`, checked), a round of it just won: said while that win's prize is owed (`:prize.<minigame>`, which the minigames submod sets at the win and this one clears once the talk is done). The NPC **speaks to Link at once**, as the game's own minigame hosts do: its talk played with it as the starter (Longshot's `game.playEvent`), wherever Link is, this trigger said, then the prize given in the game's item-get after its lines (the minigame's data says what: the minigames mod's `docs/minigame.md`). Not played (a game without `playEvent`, the NPC not there), the prize waits: the trigger is said the next time Link talks to the NPC. Put these before the NPC's other triggers (a talk says the first that holds); a trigger on a quest step done now is said before them all the same, and the prize waits for the next talk. No `ask`, no `shown`, no `uses` (a prize is told each time it is won; checked) |
| `prize` | With `won`, required: which of the minigame's `prizes` the win owes, from 1 (checked against them). Nessa's first prize, the Sun Pearl: `{ "won": "ember-pool-dive", "prize": 1 }`; every later win's 20 rupees: `"prize": 2` |

### What it does (`does`)

| Field | What |
|---|---|
| `gives` | Up to 8 gifts, as a quest step's: `{ "item": ..., "count": 1 }` or `{ "rupees": 20 }`. Rupees are given in the talk, the game's way, after the lines (after yes, for a question): the fewest of the game's rupees (1, 5, 20, 50, 200: 10 is two blue ones), each in the game's item-get scene (`Dm_SY_GetInEvent`'s `GetInEvent_NotTurn`, as its talks give one). Items are given the same way, in the talk after the lines, each in the game's item-get scene by its game name (a campaign tier's own name, as its item made it); a count past one, the rest by the runtime once the talk ends. A quest step a talk does that takes items (`needs.items`) takes them as soon as the game is in play again (not in the talk's item-get or its shop) |
| `set` / `clear` | The campaign's own flags (`:id`) set to 1 / to 0: another trigger's `when`, a quest's `requires`, a shop's offer |

A gift said once is a trigger of `uses: 1`: its count is kept with the playthrough, so it is never given twice.

### The order a talk tries its triggers in

A trigger on a quest step done now (`when.step`, all it needs there) is said first, wherever it is in the list, so a
step is never passed over for the words above it; else the first trigger that holds, in the list's order. So put the
narrow ones (a prize, a mask worn, an item held, the hours) above the everyday words, which come last.

A talk says one trigger. When two quests' steps of one NPC are ready at once, the first one's trigger is said and its
step done; the other is said the next time Link talks to it (the debug page's Talk does them all at once). A step's
trigger says the step: **every step of a campaign NPC's quests needs a trigger on it** in its NPC's dialog (checked),
so no step is done in silence. An NPC that sells or hosts in its talk (its npc.json's `talk`) needs its dialog too
(checked): a keeper's sale follows its words, and a host's round starts at the yes of a question, so one of a host's
triggers asks (`ask`, on no quest step).

### A question (`ask`)

The trigger's last line shows with Link's two answers beside the box, as the game's own questions do (the dive
minigame's Zora asks this way).

| Field | Type | | What |
|---|---|---|---|
| `yes` | text | required | Link's first answer. The talk is done: its step, what it `does`, then its NPC's shop or a round of its minigame. For a minigame with a fee, only when Link has the fee (the game's own check, `EventQueryHasRuppe`); the round takes it as it starts. A question on a quest step (`when.step`) is a sale instead: the step's `needs` (rupees, items) are its price, taken on yes, and the trigger is said only once they are all there (its `waiting` trigger before), so no fee is checked and no round follows (Nessa's ice secret) |
| `no` | text | required | Link's second answer |
| `declined` | list of 1 to 8 inquiries | none | Said in turn after no |
| `short` | list of 1 to 8 inquiries | none | Said in turn after yes when Link has less than the fee |

After `no`, or a `yes` without the fee, the talk ends with nothing done: no step, no count of `uses`, no gift, no
round. Talking again asks again.

```json
{
  "id": "everyday",
  "inquiries": ["Ten rupees, forty-five seconds, five gems. Ready?"],
  "ask": {
    "yes": "Let's dive!",
    "no": "Not now.",
    "declined": ["Suit yourself. The pool isn't going anywhere."],
    "short": ["Ten rupees, friend. Come back when your purse is heavier."]
  }
}
```

### An inquiry

A text alone (a string: one language), or:

| Field | Type | | What |
|---|---|---|---|
| `text` | text | required | The line, in the game's message box (`{ "en": ..., "fr": ... }` for each language) |
| `sound` | `.wav` or `.ogg` of the folder | the NPC's `voice` | Played on the NPC as the line shows |
| `animation` | the game's animation name | none | Played on the NPC as it says the line (the game's talk, its `ASName`): one of its look's talk animations, as the game's own talks name them (`Act_Surprise_Wait`, `TalkMonolog`). A state of the look that is not a talk animation (`Crouch`) shows nothing, and the runtime cannot play one in a talk (`actors.play` is refused outside play) |
| `expression` | | refused | **Not yet**: a face for the line. The line shows in the game's talk, an event, and a mod's face (`actors.expression`) plays in play only, so it would never show: a file that gives one is refused, saying so (Not yet, below) |

### A taken character's talk under a flag (`while`)

A character of the game's taken keeps its own talk while a flag is clear and says this dialog while it is set: a
keeper who sells your goods once a quest is done and his game shop before it, a host who runs your game for a while.

```json
{
  "format": "flame.dialog/2",
  "id": "kokiri-keeper",
  "npc": "kokiri-keeper",
  "while": ":stand-open",
  "triggers": [{ "id": "stand", "inquiries": ["The Deku Tree sent nuts. Want some?"] }]
}
```

(`kokiri-keeper` is an example: an `npc.json` beside it that `takes` the game's keeper, `Npc_Kokiri_001_Shop_Child`,
and a `"talk": { "shop": "..." }` for a sale of yours in it.) Flag clear: Link talks to the keeper and the game's shop
opens as always. Flag set: the keeper says this dialog, and sells your shop after it. The flag is read each time a talk
starts.

- **How**: Longshot's `changeActor({ actor, talk, when })` (feature `content.changeActor.when`). The character's
  schedule file is not changed: the check is in the game's talk flow, before its first event, on to this mod's talk
  while the flag is set. What the game's talk did stays the game's while the flag is clear, word for word.
- **The campaign's flag** (`:id`, the flags mod's) is stood for in the game by a flag of this mod's,
  `system/campaign-dialogs:Under<d>` (`d`: the dialog's place among the campaign's, by file), kept equal to it
  while in play: set or cleared within a quarter second. **One of the game's flags** (its name, `Event.SomeFlag`) is
  read by the talk itself.
- **No lost-shop warning**: a keeper's shop is his again while the flag is clear, so the start says nothing of it (it
  says `dialogs: <npc>'s dialog is said while <flag> is set; <actor>'s own game talk while it is clear`).
- **A day of the NPCs mod's** (`day`): while the flag is clear the character's own talk answers at the places of your
  day too (Longshot copies it there, `content.schedule.copyTalk`).
- **Other characters through the same talk**: a talk event the game shares between characters (a schedule file
  several variant actors share, or one talk row two characters name) gets the check for each of them: they say this
  dialog under the flag too. Longshot names them in its flow patch's description.
- **On a Longshot without `content.changeActor.when`** the dialog is not given at all (the character keeps its own
  talk always), said once by name: `dialogs: this Longshot cannot give a talk under a flag (...)`. To have it always,
  remove `while`.

## What the systems do with it

| Part | Status |
|---|---|
| Read and checked at the start (its NPC, its steps, its sounds, every step said, one NPC a look) | Done: `game/campaign-lib/src/dialogs/catalog.ts` |
| The game's own talk says it (content: a message file, flags, a talk of the dialog's own: its flow and EventSetting row; the NPC's copies talk through it) | Done: `game/mods/campaign-dialogs/src/declare.ts`, `game/mods/campaign-npcs/src/declare.ts`; confirmed in game (2026-12-02): the smith's, herbalist's, courier's and diver's lines in the game's box, the smith's step done by his talk, the diver's question (no fee: his `short` line, nothing paid; 50 rupees: 10 taken, the round's targets out) |
| The trigger picked while Link stands by the NPC (in a campaign map or one of the game's own); each line's sound as it shows; the step, the count, what it does, the shop or minigame after the last line, done once the game is in play again (the talk's end is seen in its event, where the game takes no rupees nor flag of a mod's). The trigger the game's talk says is held to its end: a pick that changed as the talk started does not take its end, and a talk left open is never let go while the game is out of play | Done in the fake game (the campaign's `test/talks.test.ts`: the smith's step and shop, the herbalist's welcome given once, the diver's question: yes with and without the fee, no; the game's flags played by hand; this mod's `test/talk.test.ts`: the runtime alone, the game's side the test's): `game/mods/campaign-dialogs/src/talk.ts` |
| The debug page's Talk (its Talks tab): the same pick, at once, its words shown | Done |
| A minigame won (`won`, `prize`): the prize owed, its talk played at once with the NPC as the starter (`game.playEvent`: its say flag set and the trigger held wherever Link is), the prize given in the game's item-get after the trigger's lines, no longer owed once said; not played, said at Link's next talk | Done: `declare.ts` (the prize's item-get), `talk.ts` (`hold`), `main.tsx` (the minigames submod's registry `tellers` and event `won`); tested in the fake game (`test/quests.test.ts`: the dive's first win, the pearl; the second, 20 rupees) |
| An item shown (`shown`): the NPC's show, its own flow and row; its copies' ShowItemReplaceEventParam (the guard's, Npc_Hylia_Soldier_003) naming it; the trigger picked beside the talk's, its own done flag (`Shown<d>`) | Done: `declare.ts`, `talk.ts`, `game/mods/campaign-npcs/src/declare.ts`; tested in the fake game (`test/talks.test.ts`: the smith's show); in the game (2026-12-06): the pearl on ZR before the smith, his second forge's lines, the Flame Blade's item-get, the pearl and the Ember Blade gone (13 of 17). The debug page's Show beside Talk |
| A character of the game's taken (npc/3 `takes`): its dialog's talk given it where the game placed it (Longshot's `changeActor({ actor, talk })`: the row in place of its own talk in its schedule file, in every state of the story that has one; no pack, no copy), with or without the NPCs mod; its talk starting with its whole body turned to Link (`turn`: `TURN_BODY`, the game's `EventNPCTurnToTarget`, on a Longshot with `content.patch.vector`; else its head, `TURN`, said once in the log); its name over the box the game's (below); the actors sharing its schedule file named in the log (they get the talk too); the trigger picked while Link stands by the game's own actor (by its file, or a variant's that shares its schedule file and so its talk, the nearest to Link); a shop keeper's lost shop warned of by name (`game-talks.json`, below in Not yet); an item shown to it (`when.shown`): its show given with its talk (`gameParams`, its ShowItemReplaceEventParam in place of its own; only for a dialog that answers one) | Done: `content.ts`, `declare.ts` (`TURN_BODY`, `TURN`), `game-talks.ts`; tested in the fake game (`test/taken.test.ts`, `test/fixture-taken`: a smith whose talk starts with his whole body turned to Link (his head on a Longshot without vector params), a guard who does not turn, with and without the NPCs mod; Link by the smith's actor picks his first words; the smith answers a letter shown, his show given him and the guard's left the game's; `test/keeper.test.ts`, `test/fixture-keeper`: a keeper's lost shop said; `test/under.test.ts`, `test/fixture-under`: a keeper's dialog and sale under a campaign flag (`while`), given under the mod's flag that stands for it, kept equal to it in play, no loss said). On a Longshot without `content.changeActor.talk` the talk is not given, said once by name. In the game (2026-12-10, Longshot's mapmaking-toolbox base): a Kakariko villager (`Npc_Hylia_051_Child`) taken, her dialog's first words then her everyday ones (`uses: 1`) in the game's box; talked to from her side, she looks at Link (head and shoulders: her body keeps its yaw). Again (2026-12-10, Longshot's mapmaking-toolbox/talk-turn, a probe mod's talk made as this mod makes it): talked to from behind, her whole body turns to Link, face to face (her yaw from -70.3 to 109.7, Link at 109.7; outdoors from 68.6 to -152.7, Link at -146.3) |

How it reaches the game: each NPC is the game's plain character `Npc_Hylia_001_Adult` with its look's body taken in
(model, animations, skeleton, physics, voice: the NPCs submod's game/mods/campaign-npcs/src/declare.ts), and its talk is the dialog's
own: an event flow of the campaign's (`Event/EventFlow/<word>_Talk_<npc>.bfevfl.zs`, the name the NPCs submod gives its
copies' `talk`: `talkRow`), made from a talk of the game's whose only character is
the one Link talks to, so **no other character of the game is cast into it** (a look's own talk names its cast, and the
game makes each one it does not find: a second smith, his friend). An EventSetting row of that name names the flow; the
NPC's schedule starts it as Link talks (Longshot's `actor({ talk })`; a taken character's own schedule file, `changeActor({ actor, talk })`, its flow starting with its turn to Link unless `"turn": false`: `Npc_EventStarter`'s `EventNPCTurnToTarget`, Target 2, the player, on a Longshot with `content.patch.vector`, else `EventTriggerLookAtObject`, its head and shoulders). The flow's `Talk` is a check for each trigger, on
a flag of the campaign's (`Say<k>`) that the runtime sets while Link stands within 6 m of the NPC and that trigger is the
one to say. The branch says the trigger's lines (`EventTalk`, the campaign's message file
`EventFlowMsg/<word>_Talk.msbt`), each after a flag the runtime hears (`Line<k>n<i>`: its sound), then sets the
dialog's done flag (`Done<d>`); with no flag set the talk ends at once (`Quiet`). A question's last line names its
two answers (`ChoiceLabel1`/`2`: the game names them by number, labels of four digits in the same message file,
`0001`, `0002`, ...); a check of the answer (`GameSystemActor`'s `EventQueryTalkChoice2`, added to the flow with
Longshot's `actor` op, checked with its `switch` op) goes to the fee's check (`PouchSystemActor`'s `EventQueryHasRuppe`)
then the done flag, or to the `declined` / `short` lines and the dialog's off flag (`Off<d>`: ended, nothing done).

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/dialog/zora-child.json` (the campaign's repository, Flame of Hope's: beside its tests, not shipped with this mod) | A Zora child's talk: its first words once (`uses: 1`), its words for the Silver Scale in Link's pouch (`has`), its night words by the hour, then its everyday ones; a line with the game's own `TalkMonolog` |

## Not yet

- An NPC answering several items shown: the game's show does not tell the runtime which item it was, so an NPC's show
  answers one item (checked).
- An item shown of another type than Zelda's Letter's: the show copies the guard's entry (`Npc_Hylia_Soldier_003`, one
  `ShowItemType`, the letter's), so a shown item is built on `Item_ZeldaLetter` (a still item: the Wake-Up Cucco's actor
  moves its model with the cucco's own animations).
- A face for a line (an inquiry's `expression`, refused): the line shows in the game's talk, an event, where a mod's
  face (`actors.expression`) is not played (in play only). A face the talk's flow plays itself, as its animation
  (`ASName`) is, is not found yet.
- Questions of three or four answers (`ChoiceNumber` 3 and 4, `EventQueryTalkChoice3`): `ask` is the two-way one.
- The game's rupee display beside a question about a fee (`UISystemActor`'s `EventTriggerOpenRupeeDisplay`).
- Words when Link only walks by (the game's `Near` balloon): the NPC's talk has none.
- A taken character's `going`: the game walks it and does not say where to.
- A taken character's own show kept beside yours: a `shown` trigger replaces it (its game item no longer answered).
- A name over the talk box for a taken character the game names nowhere (a Kakariko villager, `Npc_Hylia_051_Child`:
  no `<actor>_Name` label): it shows none, in its own talk and in a dialog, and the npcs mod's `name` does not give it
  one (the label it adds is not read for it). A character the game names shows its name in a dialog as in its own
  talk ("Master Craftsman"), and the npcs mod's `name` replaces it (seen in the game, 2026-12-10: the label replaced,
  the carpenters' boss's new name over his talk).
- The game's talk camera on a taken character (its talks' shared start, InitTalk, frames the two): a dialog's talk
  keeps the game's view.
- What a taken character's own talk did beside its words (a shop's sale, a task, a game it runs): a dialog of ours
  replaces the whole talk event, so those are not started (Longshot's content.md, "The talk of a game character").
  **A shop keeper of the game's given a dialog (or a keeper's sale in its talk) loses his game shop while the campaign
  is played**, unless the dialog is said under a flag (`while`, [above](#a-taken-characters-talk-under-a-flag-while)):
  then his shop is his while the flag is clear. It is not refused (you may mean it), but the start says it in the log,
  as a warning naming the character and what is lost: `dialogs: <npc> (<actor>) is a shop keeper: our dialog replaces
  its whole game talk, so its shop (its game talk opens it) is lost while the campaign is played; to keep it, say the
  dialog under a flag ("while")`. A dialog with `while` is not warned of. The mod cannot read from the game which
  talks are more than words: it knows them from a data list, `game/mods/campaign-dialogs/src/game-talks.json` (the game's shop
  keepers by their names: `*_Shop`, `*_Shop_*`, `*BottleShop*`); a character it does not list (a minigame host, a
  task giver) loses the same with no warning, so add the ones you find there.
- Both talks in one (a keeper's game shop offered beside a sale of ours): under a flag (`while`) it is one or the other.

## In a campaign of your own

- **What it works with**, each optional: the NPCs mod (the new characters who speak and where they stand: without
  it only the game's characters taken, `takes`, talk), the quests mod (a trigger's `step` and `waiting`, the quest log), the items mod (`has`, `lacks`, `wearing`,
  `shown` and gifts of the campaign's own items; the game's own need none), the shops mod (a keeper's sale), the
  minigames mod (a host's round, `won`), the flags mod (`flags`, `unset`, `uses`, `does`, a `while` of the campaign's), the maps mod (talks in the
  campaign's maps). A dialog that names what a missing one gives is refused by name; the mod's README has the table
  ("Works alone / with").
- **Every mistake the data can say is refused when it is read**, naming the file and the field: an NPC, a step, an
  action or a tier that is not there, a dialog out of its NPC's folder, a keeper or a host with no dialog. Animations
  are names of the player's own game, not checked: a wrong one shows nothing.
- **Texts** fit the game's message box, three lines of about 46 characters: a longer text is broken into lines as it
  is read. Each text is `"..."` or `{ "en": ..., "fr": ... }`; a language left out reads the English.
- **Trying a talk without walking there**: this mod's debug page (the menu's Mods tab) says each NPC's talk at once
  (Talk), and its show (Show).
- A data file may name this page's schema for your editor: `"$schema": "<path to>/game/mods/campaign-dialogs/schemas/dialog.schema.json"`.

## Versions

- **2** (2026-12-11): an inquiry's `expression` refused (it never showed: Not yet). A file that gave one is read once
  it is taken out.
- **2** (2026-12-10): `while`, a taken character's dialog under a flag (optional: a file without it reads the same).
- **2** (2026-12-10): `turn` (optional: a file without it reads the same).
- **2** (2026-12-01): `when.at`, `when.has`, `when.lacks`, `uses` and `does`. A version 1 file reads as version 2: its
  `once: true` is `uses: 1`.
- **1** (2026-12-01): the first. The words of quests (`says`, `waiting`: quest version 1) and of NPCs (`talk.says`:
  npc version 1) moved here.
