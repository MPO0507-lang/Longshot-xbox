# Mapmaking toolbox: Quests

`system/campaign-quests`, one of Longshot's Mapmaking toolbox system mods: the campaign's quests
(`data/quests/<id>/quest.json`, format `flame.quest/4`: game/mods/campaign-quests/docs/quest.md). It is anchored at the campaign's `data/`
(`anchor = "data"`), so another campaign can carry it over its own quests.

| | |
|---|---|
| content (`src/content.ts`, `src/declare.ts`) | each quest whose steps all have their `log` a challenge of the game's quest log: a row of its Challenge table copied from a listed side event, its progress flag, its entry in the log's list (20 at most: a quest takes the place of one of the game's own), its texts in every language |
| quest log (`src/log.ts`) | the log's tab opened (the story the campaign skips opens it), and each logged quest's challenge flag set to its progress after a load (the game does not save a mod's flag) |
| steps by themselves (`src/by-itself.ts`) | a step with no NPC (a web burnt, a rock lifted) done once what it needs is there, and a talk's step the story has gone past (`past`), looked at a few times a second in play |
| carriables (`src/carry.ts`) | a thing Link carries in his hands from the step that hands it to the NPC it is brought to (`data/carriables`, [docs/carriable.md](docs/carriable.md)): the game's own liftable actor, the carriable's look drawn on it |
| debug page | "Mapmaking toolbox: Quests": each quest's progress, its next step and what it still needs, Reset |

**Shared code** (`game/campaign-lib/src/quests/`, in the campaign's package, vendored): the quest reader (`quest.ts`: `Quest`, `Step`,
`readQuestFile`), the catalog (`catalog.ts`: `QUESTS`, `readQuests`, `progressFlag`), the challenge's names and values
(`challenge.ts`) and the runtime (`runtime.ts`: `stepsDone`, `nextStep`, `stillNeeds`, `stepsOf`, `talkForQuests`,
`stepsByThemselves`, `resetQuest`). The campaign imports them as `@longshot/campaign-lib/quests/<file>`:
its talks do a quest's step at once through the runtime, and its dialogs move a challenge on by its name. A quest's
progress is a campaign flag (`:quest.<id>`, the flags submod's), so the campaign and this submod share it.

It needs the data, flags, items, maps, minigames, npcs and pickups libraries (its dependencies: the NPC reader's own).

**Docs.** [docs/quest.md](docs/quest.md): the format `flame.quest/4` field by field, what is done and not yet, "In a
campaign of your own". [docs/carriable.md](docs/carriable.md): the format `flame.carriable/1` and what the runtime
does with it. [schemas/quest.schema.json](schemas/quest.schema.json), [schemas/carriable.schema.json](schemas/carriable.schema.json):
the formats for an editor (a data file may name its schema: `"$schema"`).

**Tests.** `Longshot.exe mod test game/mods/campaign-quests` runs them. Beside the campaign (`test/campaign.ts`; skipped where the
mod is alone): `test/quests.test.ts`, Flame of Hope's quests in the game's quest log and the debug page. With no
campaign: `test/alone.test.ts`; `test/carry.test.ts` (a carriable's route); `test/checks.test.ts` (what the reader
and the catalog refuse). With a small campaign of its own (`test/fixture`, `test/fixture-talks`):
`test/fixture.test.ts`, and `test/runtime.test.ts`, the steps done with no talk and a carriable played by the mod
itself. "The Last Fire" played through by talks is the campaign's test (`test/quests.test.ts`).
