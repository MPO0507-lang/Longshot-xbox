# Mapmaking toolbox: Quests

`system/campaign-quests`, one of Longshot's Mapmaking toolbox system mods: the campaign's quests
(`data/quests/<id>/quest.json`, format `flame.quest/6`: game/mods/campaign-quests/docs/quest.md). It is anchored at the campaign's `data/`
(`anchor = "data"`), so another campaign can carry it over its own quests.

| | |
|---|---|
| content (`src/content.ts`, `src/declare.ts`) | each quest whose steps all have their `log` a challenge of the game's quest log: a row of its Challenge table copied from a listed side event, its progress flag, its entry in the log's list (20 at most: a quest takes the place of one of the game's own), its texts in every language |
| quest log (`src/log.ts`) | the log's tab opened (the story the campaign skips opens it), and each logged quest's challenge flag set to its progress after a load (the game does not save a mod's flag). Seen in the game: the log's page follows a talk's step only, not the flag alone (docs/quest.md, "Not yet") |
| steps by themselves (`src/by-itself.ts`) | a step with no NPC (a web burnt, a rock lifted, a map reached: `needs.map`) done once what it needs is there, and a talk's step the story has gone past (`past`), looked at a few times a second in play |
| carriables (`src/carry.ts`) | a thing Link carries in his hands from the step that hands it to the NPC it is brought to (`data/carriables`, [docs/carriable.md](docs/carriable.md)): the game's own liftable actor, the carriable's look drawn on it |
| debug page (`src/debug.tsx`) | "Quests": each quest's progress, its next step and what it still needs, Reset; its texts in `strings/` (English, French) |

**Shared code** (`game/campaign-lib/src/quests/`, in the campaign's package, vendored): the quest reader (`quest.ts`: `Quest`, `Step`,
`readQuestFile`), the catalog (`catalog.ts`: `QUESTS`, `readQuests`, `progressFlag`), the challenge's names and values
(`challenge.ts`) and the runtime (`runtime.ts`: `stepsDone`, `nextStep`, `stillNeeds`, `stepsOf`, `talkForQuests`,
`stepsByThemselves`, `resetQuest`). The campaign imports them as `@longshot/campaign-lib/quests/<file>`:
its talks do a quest's step at once through the runtime, and its dialogs move a challenge on by its name. A quest's
progress is a campaign flag (`:quest.<id>`, the flags submod's), so the campaign and this submod share it.

**Its code** is `src/`, with its comments: edit it there. `vendor/` holds the shared code it imports
(`@longshot/campaign-lib`), written by `python3 -I game/campaign-lib/vendor.py` at Longshot's root, which also makes
the `game/mods/node_modules` link an editor resolves it through: never edit `vendor/` by hand.

## Works alone / with

Every sibling is optional (`"? <id> >= 0.1.0"` in `mod.toml`): the mod reads its quests and puts them in the game's
quest log without any of them, and only what reaches a missing one is off, said once in its log (`<sibling> is not
here: <feature> is off`). A quest that ASKS for a missing sibling is refused by name as the game starts.

| Sibling | What it adds | Without it | Refused without it |
|---|---|---|---|
| none (truly alone) | The quests read and checked, each logged one a challenge of the game's quest log; steps done by themselves, on the game's own flags, items and rupees; the debug page | - | - |
| **flags** | A quest's progress (`:quest.<id>`), a step's needed flags and what it `sets`, a carriable brought | Nothing keeps a quest's progress: no step is done (nothing is taken or given), the quest log shows each quest's beginning. Said once: `quests: no flags mod keeps a quest's progress: ...` | - |
| **npcs** | Steps done with a new NPC of the campaign's (its `look`; in its talk, the dialogs mod's) | Steps with no `npc` (done by themselves) and steps with a character of the game's taken (an npc.json's `takes`: read here without the NPCs mod, its talk the dialogs mod's) | A step whose `npc` is a new NPC of the campaign's: `<file> at steps[n].npc: asks for a step done with the NPC "<id>" ...: the npcs mod (<id>) is not in this game` |
| **items** | Steps that need, take or give the campaign's own items (a tier by its id) | The campaign's items are not read; steps on the game's own items and rupees | A step whose `needs.items` or `gives` names a tier (a lower-case id) |
| **maps** | The carriables (each lies at its home in a map of the campaign's, placed where the maps mod laid it) | No carriable | A carriable (`data/carriables/<id>`): `<file> at home.map: asks for a carriable's home in the campaign map "<id>" ...` |

The minigames and pickups mods are no longer dependencies: the mod never called them (the seeks are read for the
NPCs' check only when both the NPCs and the minigames mods are in the game).

**Permissions.** Why the mod asks for each:

| Permission | What for |
|---|---|
| `content.patch` | Each logged quest made a challenge of the game's quest log (`src/declare.ts`): a row of the Challenge table, its progress flag, its entry in the log's list, its texts in every language's archive |
| `state.read`, `state.write` | The quest log's flags set to each quest's progress after a load and the two flags that open the log's tab (`src/log.ts`); the steps done by themselves looked at in play, Link's rupees taken and given (`src/by-itself.ts`); one of the game's own flags written by a step, only where the quest's file opts in (`writesGameFlags`) |
| `items.read`, `items.grant` | What a step done by itself needs and takes, and the reward it gives (the shared runtime's purse) |
| `storage` | The flags mod's client: its copy of the playthrough's flags dropped when a save is loaded |
| `actors.read`, `actors.spawn`, `actors.write`, `gfx.world` | A carriable (`src/carry.ts`): the game's liftable actor spawned where it lies, its lift followed, hidden and held still while it lies away from Link, the carriable's mesh drawn on it |
| `ui.settings` | The debug page "Quests" (a `Window` on the debug surface; the mod opens no window of its own, so no `ui.window`) |

`mod check` warns that `items.grant`, `items.read` and `storage` "do not seem to be used": they are, through the
vendored shared code (the purse and the flags client), which the check does not follow.

**Docs.** [docs/quest.md](docs/quest.md): the format `flame.quest/6` field by field, what is done and not yet, "In a
campaign of your own". [docs/carriable.md](docs/carriable.md): the format `flame.carriable/1` and what the runtime
does with it. [schemas/quest.schema.json](schemas/quest.schema.json), [schemas/carriable.schema.json](schemas/carriable.schema.json):
the formats for an editor (a data file may name its schema: `"$schema"`).

**Tests.** `Longshot.exe mod test game/mods/campaign-quests` runs them. Beside the campaign (`test/campaign.ts`; skipped where the
mod is alone): `test/quests.test.ts`, Flame of Hope's quests in the game's quest log and the debug page. Each sibling
absent and truly alone (`test/fixture-toll`, a quest of a step done by itself): `test/siblings.test.ts`. With no
campaign: `test/alone.test.ts`; `test/carry.test.ts` (a carriable's route); `test/checks.test.ts` (what the reader
and the catalog refuse). With a small campaign of its own (`test/fixture`, `test/fixture-talks`):
`test/fixture.test.ts` (its debug page in the menu's language among them), and `test/runtime.test.ts`, the steps done
with no talk and a carriable played by the mod itself. The game's own events written in the two structures
(`test/model/quest/`, `test/model/carriable/`): `test/model.test.ts`. A test that makes up mods, maps or actors with
the fake game's own helpers is marked `fake: true` (`test/fake.ts`): the real game's test mode (`mod test --game`)
reports it skipped. "The Last Fire" played through by talks is the campaign's own test, in its repository.
