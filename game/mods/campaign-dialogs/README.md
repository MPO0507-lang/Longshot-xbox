# Mapmaking toolbox: Dialogs

A Mapmaking toolbox mod (`game/mods/campaign-dialogs`): what the campaign's NPCs say, through the game's own talk (its
Talk prompt, A, its message box). It makes each NPC's talk (its content module), runs the talks (its entry) and has its
own debug page, "Mapmaking toolbox: Dialogs" (each NPC where it is now, Talk). Anchored at the campaign's `data/`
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
| `src/sale.ts` | A keeper's sale in its talk (`saleOps`): the game's questions over the offers, the price, the purse's check, said in the shop's own lines (the shops' data, `lines`: [shop.md](../campaign-shops/docs/shop.md#the-keepers-lines); none is written in this mod) |
| `src/flow.ts` | The ops a talk's flow is made of (`TALK`, `setFlag`) |
| `src/talk.ts` | The runtime (`startDialogs`): the trigger to say picked while Link stands by the NPC, its lines' sounds and faces, what the talk does once it ends |
| `src/main.tsx` | The entry: the moment a trigger is picked at, what a talk does after (a quest's steps, gifts, a minigame's round, the fee), a won round's host speaking to Link at once with its prize (`game.playEvent`), the debug page |
| `src/debug.tsx` | The debug page's Talks (`TalksPage`) |
| `game/campaign-lib/src/dialogs/dialog.ts` | Shared: the dialog reader (`flame.dialog/2`, game/mods/campaign-dialogs/docs/dialog.md), a trigger's conditions and `pick`, the flags' names, `saidFlag` |
| `game/campaign-lib/src/dialogs/catalog.ts` | Shared: the dialogs read from each NPC's folder and checked against the NPCs and the quests' steps (`readDialogs`, `readDialogsSpread`, `dialogsDir()`) |

Other mods import only `game/campaign-lib/src/dialogs/` (`@longshot/campaign-lib/dialogs/<file>`): the campaign reads the
dialogs for its Flags page, the NPCs submod names its copies' talk by this submod's word (`TALKS_MOD`, `talkRow`).
The talks' flags are this submod's (`system/campaign-dialogs:Say0`, `Line0n0`, `Done0`, ...).

**Tests.** `Longshot.exe mod test game/mods/campaign-dialogs` runs them. Beside the campaign (`test/campaign.ts`; skipped where the
mod is alone): `test/talks.test.ts`, its debug page's Talk, its talks made and a talk's rupees. With no campaign:
`test/alone.test.ts`; `test/talk.test.ts`, the talks' runtime over a dialog of the test's own (the trigger picked, the
one the game says held to its end, a talk left open); `test/checks.test.ts`, what the reader and the catalog refuse.
With a small campaign of its own (`test/fixture`): `test/fixture.test.ts`, and `test/flow.test.ts`, every op of a
talk's flow reached from its entry. Link talking to an NPC in a map needs the NPCs' copies spawned, which only the
whole campaign does in the fake game: those are the campaign's tests (`test/talks.test.ts`, `test/dialogs.test.ts`,
`test/quests.test.ts`, `test/shops.test.ts`).
