# Mapmaking toolbox: Dialogs

A Mapmaking toolbox mod (`game/mods/campaign-dialogs`): what the campaign's NPCs say, through the game's own talk (its
Talk prompt, A, its message box). It makes each NPC's talk (its content module), runs the talks (its entry) and has its
own debug page, "Dialogs" (each NPC where it is now, Talk). Anchored at the campaign's `data/`
(`anchor = "data"`): the dialogs are each NPC's `data/npcs/<npc>/dialog.json`, so another campaign can carry it over
its own NPCs' dialogs.

**Docs.** [docs/dialog.md](docs/dialog.md): the format `flame.dialog/2` field by field, how it reaches the game, what
is done and not yet, and "In a campaign of your own" (the mods it needs beside it, what is checked, the texts).
[schemas/dialog.schema.json](schemas/dialog.schema.json): the format for an editor (a data file may name it:
`"$schema"`).

| File | What it is |
|---|---|
| `src/content.ts` | The content module: reads the items, shops, minigames, NPCs, quests and dialogs, then makes each NPC's talk (`declareDialogs`) |
| `src/declare.ts` | Each NPC's talk made an event flow of the campaign's: its lines, its question, the rupees and items it gives in the game's item-get scene (`rupeePieces`), a quest step's banner |
| `src/sale.ts` | A keeper's sale in its talk (`saleOps`): the game's questions over the offers, the price, the purse's check, said in the shop's own lines (the shops' data, `lines`: the shops mod's `docs/shop.md`, "The keeper's lines"; none is written in this mod) |
| `src/flow.ts` | The ops a talk's flow is made of (`TALK`, `setFlag`) |
| `src/talk.ts` | The runtime (`startDialogs`): the trigger to say picked while Link stands by the NPC, its lines' sounds, what the talk does once it ends (in play) |
| `src/main.tsx` | The entry: the moment a trigger is picked at, what a talk does after (a quest's steps, gifts, a minigame's round, the fee), a won round's host speaking to Link at once with its prize (`game.playEvent`), the debug page |
| `src/debug.tsx` | The debug page's Talks (`TalksPage`) |
| `strings/en.json`, `strings/fr.json` | The debug page's texts, in the menu's language (`longshot/i18n`'s `t`); the NPCs' names and words are the campaign's data |
| `game/campaign-lib/src/dialogs/dialog.ts` | Shared: the dialog reader (`flame.dialog/2`, game/mods/campaign-dialogs/docs/dialog.md), a trigger's conditions and `pick`, the flags' names, `saidFlag` |
| `game/campaign-lib/src/dialogs/catalog.ts` | Shared: the dialogs read from each NPC's folder and checked against the NPCs and the quests' steps (`readDialogs`, `readDialogsSpread`, `dialogsDir()`) |

Other mods import only `game/campaign-lib/src/dialogs/` (`@longshot/campaign-lib/dialogs/<file>`): the campaign reads the
dialogs for its Flags page, the NPCs submod names its copies' talk by this submod's word (`TALKS_MOD`, `talkRow`).
The talks' flags are this submod's (`system/campaign-dialogs:Say0`, `Line0n0`, `Done0`, ...).

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

Every sibling is optional (`"? <id> >= 0.1.0"` in `mod.toml`): the mod starts without any of them, and only what
reaches a missing one is off, said once in its log (`<sibling> is not here: <feature> is off`). A dialog that ASKS
for a missing sibling is refused by name as the game starts, never read with the trigger dropped.

| Sibling | What it adds | Without it | Refused without it |
|---|---|---|---|
| none (truly alone) | The mod starts and makes the talks of the game's characters taken (npc/3 `takes`: a patch of each one's schedule file, Longshot's `changeActor`'s `talk`; and its show in place of the game's when its dialog answers an item shown, `gameParams`); a new character's dialog asks for the NPCs mod | - | - |
| **npcs** | The new characters' talks (a `look`: its copies made by the NPCs mod), and a taken character's `day` (`when.at`) | No talk for a new character, which is not read; a taken one talks all the same | A new character's dialog (`<file> at npc: asks for the dialog of the NPC "<id>" ...: the npcs mod (<id>) is not in this game`); a taken one's `when.at` |
| **flags** | A trigger's `when.flags`, its count (`uses`: first words said once), what it sets and clears, a prize owed, a taken character's dialog under a campaign flag (`while`) | Every campaign flag reads unset: first words are said again each time, nothing a talk sets is kept; a dialog under a campaign flag is never said (the game's talk answers) | - |
| **quests** | A quest's step done in a talk (`when.step`), words while one waits (`when.waiting`) | No step is done in a talk; the quests are not read | A trigger with `when.step` or `when.waiting` |
| **minigames** | A round started at the yes of a host's question; a win's prize told in its host's talk (`when.won`) | No round started, no prize told | A trigger with `when.won` (and, in the NPCs' data, an NPC whose `talk` names a minigame) |
| **shops** | A keeper's sale in its talk | No sale | (in the NPCs' data) an NPC whose `talk` names a shop |
| **items** | Gifts and conditions on the campaign's own items (a tier by its id): `does.gives`, `when.has`, `lacks`, `wearing`, `shown` | The game's own items only: a talk gives `Item_Heart`, asks for `Item_Bottle`, sees a mask of the game's worn | A trigger that names a tier (a lower-case id) in any of those |
| **maps** | Talks in the campaign's own maps (where the maps mod laid each map) | Talks in the game's own maps | (in the NPCs' data) an NPC with a place in a map of the campaign's |

The pickups mod is no longer a dependency: the mod never called it.

**Tests.** `Longshot.exe mod test game/mods/campaign-dialogs` runs them. Each sibling absent and truly alone:
`test/siblings.test.ts` (`test/fixture-hello`, `test/fixture-none`). The game's characters taken, with and without the
NPCs mod: `test/taken.test.ts` (`test/fixture-taken`); a shop keeper of the game's given a dialog, its lost shop
warned of, and a taken keeper whose talk names a shop mistyped refused with and without the NPCs mod:
`test/keeper.test.ts` (`test/fixture-keeper`, `test/fixture-typo`); a keeper's dialog and sale under a flag (`while`), his
shop his own while it is clear: `test/under.test.ts` (`test/fixture-under`). Beside the campaign (`test/campaign.ts`; skipped where the
mod is alone): `test/talks.test.ts`, its debug page's Talk, its talks made and a talk's rupees. With no campaign:
`test/alone.test.ts`; `test/talk.test.ts`, the talks' runtime over a dialog of the test's own (the trigger picked, the
one the game says held to its end, a talk left open or let go, the mod's writes refused out of play as the game
refuses them: what a talk does done back in play, its flags cleared there; where the NPCs stand asked only when
needed); `test/taken.test.ts` also finds a taken character by a variant sharing its schedule file; `test/checks.test.ts`, what the reader and the catalog refuse, and the order a talk tries its triggers in.
Tests that use the fake game's own helpers say `fake: true` (testing.md): `mod test --game` reports them skipped.
With a small campaign of its own (`test/fixture`): `test/fixture.test.ts`, and `test/flow.test.ts`, every op of a
talk's flow reached from its entry. Link talking to an NPC in a map needs the NPCs' copies spawned, which only the
whole campaign does in the fake game: those are the campaign's tests (`test/talks.test.ts`, `test/dialogs.test.ts`,
`test/quests.test.ts`, `test/shops.test.ts`).

## Permissions

| Permission | What it is for |
|---|---|
| `actors.read` | The NPC's actor where Link is (`actors.list`): how near Link stands for a trigger to be picked, and the actor a line's sound is played on |
| `audio` | A line's sound, played on the NPC as the line shows (none: its voice) |
| `content.add` | Each NPC's talk: its message file, its flags, its own event flow |
| `content.patch` | The EventSetting row its copies talk through; a taken character's talk given it in its schedule file (`changeActor`) |
| `items.grant` | A talk's gifts past the one its item-get gives (`does.gives`, a prize's count), through the items library's purse |
| `items.read` | What Link holds and wears for a trigger's `has`, `lacks`, `wearing`, `shown` |
| `state.read` | The game's mode, the hour, Link's place, the game's flags a trigger reads |
| `state.write` | The talks' own flags (which trigger to say, cleared after a line and a talk), a taken character's flag stood for (`while`), a gift's rupees (`player.set`) |
| `storage` | The campaign's flags read again at a load (the flags library hears it) |
| `ui.settings` | Its debug page, "Dialogs" (each NPC, Talk, Show) |

## Known

- A talk's end is done once the game is in play again, a frame or so after its event (its steps, count, gifts,
  flags, the round after a yes): the game takes no rupees nor flag of a mod's in a talk.
- A line's face (`expression`) is refused: not shown yet (docs/dialog.md, Not yet).
- A keeper's sale fills its offers' names and prices into its lines as the talk is made: a long name may take more
  than the message box's three lines, which this mod does not check (Flame of Hope checks its own texts in a test of
  its campaign).
- Without the NPCs mod only the game's characters taken (`takes`) talk; a new character's dialog asks for it.
