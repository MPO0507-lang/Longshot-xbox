# Mapmaking toolbox: Quest Log

A submod of the campaign (`system/campaign-quest-log`): the game's own quest log, the **Threads of Time**,
goes by the **campaign's name** while the campaign is played. Only its name changes: the labels of the game's message
files that say it (its menu's tab, the button guide's title, the "Open ..." guide of its banner, Navi's reference),
each set to the text the campaign's data gives. The quests in it are the campaign's: each quest whose steps have a
`log` is a challenge of the game's (the quests submod's `game/mods/campaign-quests/src/declare.ts`, [game/mods/campaign-quests/docs/quest.md](../campaign-quests/docs/quest.md)).

No window of its own: the game's screens show it. It is anchored at the campaign's `data/` (`anchor = "data"`), so
another campaign carries it over its own file; with no campaign played, or a campaign with no such file, nothing is
renamed and the game's quest log keeps its name.

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

It reaches no other mod and reads no flag, and nothing reaches it: there is no sibling to be without.

| With | What happens |
|---|---|
| no campaign, or a campaign with no `quest-log/quest-log.json` | Nothing is renamed: the game's quest log keeps its name |
| a campaign with the file | Each label the file names is set to its text |
| the quests mod | Its quests are listed in the log this mod names; neither needs the other |

## The data: `data/quest-log/quest-log.json` (`quest-log/1`)

```json
{
  "format": "flame.quest-log/1",
  "labels": [
    { "file": "LayoutMsg/MenuOverlay_00.msbt", "label": "ChallengeLog", "text": { "en": "Flame of Hope", "fr": "Flamme de l'espoir" } },
    { "file": "LayoutMsg/ActionGuide_00.msbt", "label": "Title_TimeTrail", "text": { "en": "Flame of Hope", "fr": "Flamme de l'espoir" } },
    { "file": "LayoutMsg/ChallengeAttention_00.msbt", "label": "T_Guide_00", "text": { "en": "Open Flame of Hope", "fr": "Ouvrir la flamme de l'espoir" } },
    { "file": "StaticMsg/Reference.msbt", "label": "NaviMemory", "text": { "en": "Flame of Hope", "fr": "flamme de l'espoir" } }
  ]
}
```

This is Flame of Hope's own file, and these four are the game's labels that name the quest log: in a campaign of your
own, copy the file and write your quest log's name in each `text`.

| Field | Type | | What |
|---|---|---|---|
| `format` | `"quest-log/1"`, a prefix before it or not | required | The structure and its version. Written bare, with the toolbox's word (`"flame.quest-log/1"`, as here) or with your campaign's own prefix (`"myth.quest-log/1"`, when its `data/campaign/campaign.json` says `"prefix": "myth"`): [the format's prefix](../../campaign-lib/docs/data.md#the-formats-prefix) |
| `labels` | list, at most 16 | required | The game's labels to set; none: nothing renamed |
| a label's `file` | one of the game's message files | required | `LayoutMsg/MenuOverlay_00.msbt`: as the game names it |
| a label's `label` | a label of that file | required | `ChallengeLog` |
| a label's `text` | `{ "<language>": "<text>" }` | required | Its text by language (`en`, `fr`, `pt-BR`...), at most 400 characters each (a step of the game's quest log or its hint fits; it was 64 before 2026-12-10). English is required: the languages left out read it |

A note of your own may be written in any key beginning `x-`, and the file may name its schema for your editor
(`"$schema": "<path to>/game/mods/campaign-quest-log/schemas/quest-log.schema.json"`). Anything else the file is not is refused when
it is read (as the game starts), naming what is wrong. The names of the game's files and labels are the game's own: a wrong one changes
nothing in the game.

| File | What |
|---|---|
| `src/content.ts` | The content module: the campaign's file read, each label's text set (`content.text`) |
| `src/labels.ts` | The file's reader and its checks (`readLabels`) |
| `schemas/quest-log.schema.json` | The format for an editor |
| `test/content.test.ts` | No campaign: nothing renamed; a campaign of the test's own (`test/fixture`): its labels set; beside Mapmaking toolbox: its four labels (skipped where the mod is alone); a file that is not as it should be refused; the format's prefix (none, the toolbox's, a campaign's own in `test/fixture-prefix`, another's refused) |
