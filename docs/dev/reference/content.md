# Content

How `longshot/content` works inside the game: the content stage that runs a mod's content module once at the start,
the files made of its declarations, the RomFS layers that serve them, and `content.read`, the game's data as the mods
left it. What a mod sees is [Content](../../modding/content.md) in the modding docs; models, skins and
animations are [Assets](assets.md).

| What | Where |
|---|---|
| The stage's declarations, the names they gave, `content.read` | `game/crates/api/src/services/content.rs`; the stage run by `api::loader` |
| The plan: declarations checked, mod-owned names, the outputs | `game/crates/content/src/plan/` |
| Typed patches (rows, texts, placements, rails, flags) applied to the game's files | `game/crates/content/src/patch/` |
| A path's curve: the rail made of a mod's points | `game/crates/content/src/plan/curve.rs` |
| The RomFS layers | `game/crates/content/src/layers.rs` |
| The reader of `content.read` | `game/crates/content/src/read.rs`, `game/crates/longshot-game/src/reader.rs` |
| The checks | `cargo test -p content`, `cargo test -p api`; `game/crates/content/vectors/content.json` holds the game side and the fake game (`mod-tools/lib/fake-content.js`) to the same outputs |

## The stage

A mod's content module runs once while the game starts, before the game opens its first file: the loader drives it at
`game_init` (`content_begin`, the module run in the `content` context, `content_end`, or `content_abort` when it fails).
Its calls declare what the mod adds into a `content::plan::Content`; the loader makes the outputs from it, and a later
start with the same files takes the plan from the cache instead of running the module. Every mod's declarations are
given to the runtime's services at the first acquire phase and kept for the session, so `items.grant("owner/name:id")`,
`actors.list` and the others resolve a mod's own names, and the declarations are features (`has()`) from then on.

**Mod-owned names.** A mod's word is `M` and 8 lower-case hex digits, the FNV-1a 32 of its id (`owner/name`), the same
at every start and on every PC. A new actor's or item's game name is `<category>_<word>_<id>`, the category being the
first part of the actor it copies (`Obj`, `Enemy`, `Npc`, `Item`..., `Mod` when it has none), at most 63 bytes. A
model's name is `<word>_<id>`; a message file's `<folder>/<word>_<name>.msbt`; a flag's `<word>.<id>`; a placement's id
the FNV-1a 64 of `longshot content place`, the mod's id, the map's file and the id, each followed by a NUL. A
placement's SRTHash is not known: the FNV-1a 32 of its scale, rotation and position stands in.

**The outputs**, in the stage's folder (`modcache/content/<key>/`): typed patches (`patches/rows-<table>.json`,
`texts-<code>-<n>.json`, `place-<n>.json`, `change-<n>.json`, `rails-<n>.json`, `anchors-<n>.json`, `walk-<n>.json`,
`schedule-<n>.json`,
`flags.json`, `patch-<n>.json`, `pouch.json`), each new or changed actor's pack spec (`packs/`), behaviour-tree changes (`trees/`), the mod's files copied or made on the player's
PC by a recipe (`skins/`, `romfs/`: `bntx:`, `bwav:`, `zs:`), the player's own game files an alias copies
(`romfs/<to>` from `game:<from>`, read whole and written again, a zstd frame for a `.zs`), and `plan.json` last.

**The layers.** Layer 0 is the game's own RomFS; each mod that is on is a layer above it, in the list's order, and a
path several layers have is served the last layer's copy whole, except an archive several mods ship (a `.zs` whose
game file is a SARC): that is served as one archive, each file inside it from the mod that changed it. A file made in
`modcache/` (a merged archive, the resource size table fitted to the served files) is served in the copies' place. The
table is published whole: a game open takes it with one short read lock, so it never waits for a rebuild and never
sees half of one.

## New flags in the game's list

A content module's `flag` adds an entry to the game's flag list for the session. A **saved** flag (`saved: true`) is a
`bool64` flag only: a `Bool64bitKey` entry whose key is the id of the mod's placement of its id. The list is sorted by
key and the save writes the keys set of that list, 8 bytes each, in the room the save keeps for every entry, so the
stage puts the new entry in at its sorted place (`apply_flag64` in `patch/apply.rs`) and no offset of the save moves. A
key of 0 is refused (the game takes it for no flag). A saved flag of another kind is refused, since it would move the
save's offsets. Declaring a saved flag needs `save.flags`. A name whose hash the list already has is not added, and the
log says so.

`has("content.flag.saved")` stays false until a game run has shown the cases below.

## Paths and patrols

`content.path`, `content.patrol` and `content.schedule` make what the game's own scheduled characters have, read from
the game's files:

**The rail.** A map's static file (`..._Static.bcett.byml.zs`) has a `Rails` array beside its `Actors`. A walker's rail
has `Gyaml` and `Name` `Guide`, its `Hash` (a uint64), `IsClosed` and `Points`; a point has `Gyaml` `Guide`, its own
`Hash` (a uint64), `Translate`, and where the rail curves `Control0` and `Control1`, `PrevDistance` and
`NextDistance` (floats; an open rail's first point has no `PrevDistance`, its last no `NextDistance`). A point may have
a `Rotate` and a `Dynamic` with a wait (`WaitFrame`, a float), an animation (`WaitASKeyName`) and
`IsAdjustPosAndDirToPoint` (true wherever the point has a `Rotate`, and only there): a path's point with `wait` is
written so, its seconds as 30 frames each. The game's waits are on corners and on rounded points, on closed and on open
rails alike; most are 60 to 900 frames. A point may also wait for a flag (`OnFlagName`, `OffFlagName`): not written.

**The curve.** The way from a point to the next is the cubic Bezier from the point by its `Control1` and the next
point's `Control0` (a point without them standing for its own handle): over the game's 1,296 Guide spans, that curve's
length measured in ten straight pieces is the stored `NextDistance` to a millimetre at the median. So
`plan/curve.rs` measures a way the same. The game's handles are 0.20 to 0.38 of their stretch (the quartiles; the
median 0.28) and follow the slope in three points of five: the stage's are a third, along the curve's direction in
all three axes. A path's direction at a point is its two stretches' directions, each weighed by the other's length.

**The reference.** A placement that follows a rail has `Rails`: a list of `{ Dst, Gyaml: "Reference", Name:
"Reference" }`, `Dst` the rail's hash (a uint64). It also has a `MoveRadius` (a float): on the game's placements that
only follow a rail it is the distance from the placement to the rail's farthest place, and larger where the placement's
`Links` lead further. The patch applier's `follow` (`patch/apply.rs`, a placements `set` with `"rail"`) writes both
from the document it is applied to: the reference in place of one to a rail of the same `Gyaml`, the radius the rail's
reach sampled 16 times a span, never smaller than it was. It is an op of its own because a placements `set` only
changes a key the placement has, and a number inside a list a patch adds takes its type from how the JSON wrote it (a
hash under 2^63 would be an int64).

**The schedule.** An NPC's AISchedule component is a file of its own in the RomFS
(`Component/AIScheduleParam/<name>...bgyml`), not a member of its pack; the actor's `AIScheduleRef` names it, through
its ActorParam's parents (`pack::reference`). Its `DefaultSchedule/ActionSchedule` is a list of actions, each with an
`ActionTimeDivision` and an `ActionType` (uints: the MurmurHash3 x86 32 of the game's name for each, `patch::flag_hash`)
and a `Setting`; `ConditionalSchedule` is a list of the same under a flag of the story's. The game's own
single-action wanderers are `{ ActionTimeDivision: Always, ActionType: Wander1, Setting }`, 29 of them: the action that
walks the Guide rail the placement names. The stage writes that action as a keys patch of the schedule file
(`patches/schedule-<n>.json`): the list set, the two names added with `"type": "uint"`, in `DefaultSchedule` and in each
entry of `ConditionalSchedule` alike (`ConditionalSchedule/<n>/ActionSchedule`). Each of those schedules has an
`EventEntry` of its own, the events of that state of the story: `OnPlayerTalk` is what the character says when
talked to. The stage first emptied `ConditionalSchedule`, which left the default's talk in every state, and in a
run in the adult village two of four characters then did not answer the talk button. The default's talk may not be
one that save's state can play (Npc_Hylia_007_Adult's default is a talk of its group, `..._C6_GT`, while its first
story schedule has a talk of its own, `..._C0_T`), so the stage changes the actions of every schedule and nothing else
of them. In the next run Npc_Hylia_007_Adult answered; two others still did not
([what a game run has to confirm](#what-a-game-run-has-to-confirm)). Each action's `Setting` starts from the game's
own in the same schedule (`GameSchedule::game_actions`, `plan::outputs::game_setting`): its first action of the same
kind (a walk from a `Wander<n>`, a place from an `Action<n>`), else its first. Most keys are the character's
(`EquipmentStateWhenWalk`/`Wait`: the 24 Hylian soldiers' 36 actions all have `Hold`, and without it a patrolling
soldier put his spear away; talk turns, emotion, balloons). Left out are those of the game's action itself
(`ACTION_KEYS`: its `MovingAS`/`MovingUpperAS`, arrival, chase, fly, sleep, and the `Gathering*`/`Rainy*` keys; its
posture too when the base is of another kind: 8 of the game's schedules start asleep). Each key is added with its
file's type (`"type"`: most are uints, hashes of names). When the game's has none, `IsTurnToTargetFromVeryClose:
false` and, for a walk, `WaitMovePostTalkTime: 0`, as most of the game's wanderers have; then `MovingAS: "Run"` for a
run (no `MovingAS` is the actor's own walk). A run needs the
actor's clip of it: the 15 game actors whose schedules ask for `Run` each have `Def_Move_Run` (people) or `Move_Run`
(animals) in an animation file their Animation component names (`AnimationResources[].ModelProjectName`,
`Model/<name>.anim.bfres.zs`), and of the Hylian bodies looked at (`ML`, `MN`, `MO`, `WN`, `WX`) only `MN` has it; one
without it stands still, as seen in a run with Npc_Hylia_005_Adult (an `MO` body). The stage asks `GameFiles::runs` and refuses a run for an actor without the clip
(`assets::anim_named`, `plan::RUN_CLIPS`). The stage reads the
player's schedule file first (`GameFiles::schedule_of`) to set what is there and add what is not, and the map's file to
refuse a placement that is not there or is another actor's.

**A game character's talk.** `changeActor({ actor, talk })` (`Content::changed_talks`, `talk_patches`) is a keys patch
of the same file, `patches/talk-<n>.json`: `set <schedule>/EventEntry/<i>/EventName` for the default schedule and each
story schedule, `<i>` the index of each of that schedule's `OnPlayerTalk` entries (`GameSchedule::talks`, found by
its `$type`, `game__aischedule__OnPlayerTalk`, or its `$parent`; every one is set, though the files read have one). Read from the schedule files of the 45 characters of Kokiri Forest
and the child's Kakariko: an `EventEntry` holds at most one `OnPlayerTalk` (136 of 142 schedules have one, at index 0,
1 or 2), beside `OnNearPlayer` (83: `EventName`, `Distance`) and `OnActorGathering` (25: `TalkEventName`,
`NearEventName`, `TargetAction`, `TargetActor`) entries, and a story schedule names its condition as `ConditionFlag`
(a Bool or BoolExp flag's name), sometimes with `IsReverseCondition`. So the talk is one entry among the character's
triggers and the patch names that entry's one key: nothing is added to a schedule with no talk, and an actor whose
schedules have none is `plan.talk`. A `changeActor` of `talk` alone writes no pack spec (`talk_alone`). An `actor()`
copy's `talk` is still the whole list set (`talk_ops`): its schedule is its own component, and the entries it loses
start events that cast the copied character. Variants of a character name one schedule file
(`Npc_Kokiri_001_Shop_Child_ShortStock` the shop keeper's), which `GameFiles::schedule_of` follows: the patch's target
is the file, whichever of them was named, and two different talks of one mod on one file are `plan.talk` (one patch
of the same layer would silently win).

**A game character's talk under a flag.** `changeActor({ actor, talk, when })` (`Content::flag_talks`,
`flag_talk_patches`, the user's decision of 2026-12-10: a keeper, a host or a task giver keeps its game talk while the
flag is clear) leaves the schedule file unpatched and patches the talk's flow instead. Two ways were weighed. A story
schedule of the mod's own (`ConditionalSchedule` entry, `ConditionFlag` the flag) would keep the flow as it is, but the
first entry whose condition holds wins (the game's keeper file has one already, `KokiriForest_Shop_Talking`, set by his
own talk's camera subflow), so one entry of ours would replace the day of every story state while the flag is set, and
a keys patch cannot copy each state's actions; and indices of the list shift under the routines' ops. The check in the
flow keeps every schedule byte-identical and every game event of the flow as it was (the evfl writer keeps each byte of
the file up to its relocation table; the entry point's start is the one index moved). Each `OnPlayerTalk` row
(`GameSchedule::talk_rows`) is read in the events' table as for the copy below; each flow file and entry point must be
the game's (`evfl::action_switches` reads the entry point). The patch (`patches/talk-when-<n>.json`) is an `actor` op
(the flow's `GameDataActor` given `EventQueryIsGameDataBool`: the branch's check needs it, and not every talk flow
has it), one `subflow` to the mod's flowchart and entry point with no next (the talk ends there), and a `branch`
before `@<entry>` for each entry point. A subflow into another flowchart takes no actor param: the game's own talks
call others so (`Npc_Kokiri_001_Shop_Child`'s `Talk` calls `Npc_Kokiri_010_Child:DekuShield_TutorialTalk`, `InitTalk`,
`DisplayShop` with none), the starter being one binding for the event. The mod's row is found in its own `patch` of a
table whose path starts `RSDB/EventSetting.` (an `add` of that key: `FlowchartFileName`, `EntryPointName` from its
`value` or `set`, else the game row it copies `from`), else in the game's table. The game loads a talk's subflows from
`RSDB/GameAnalyzedEventInfo.Product.<n>` (its row's `SubFlowList`, a list of flowchart names in the order of their
names, case aside), the table of the events' table's product number (`event_info_of`; the game ships both as 111):
every row of the events' table that starts at a checked entry point gets the mod's flowchart and its own row's list
(its patch's, else the copied row's, else the game's row's) inserted at their places, as a rows `set` of
`SubFlowList` (`patches/talk-when-loads.json`). Rows of the events' table that start there but are not the character's
are named in the flow patch's description: the game's flows serve several talks in 33 of 2217 (flow, entry point)
pairs, most of them one character's rows in two schedules (`MiniGame_Diving`'s `Ready_Npc_Zora_001_Talk`), a few a
story's cast (`SageOfSpirit`'s `Step02_Npc_Gerudo_001_Talk`). `Content::talks` leaves a talk under a flag out, so the
game's talk is still copied to a day of the mod's. The fake game (no files) takes the actor's talk for its own flow's
entry point `Talk`, and patches no loads.

**The places' numbers, and the character's own talk.** A game run of `content.schedule` on Npc_Hylia_012_Child (the
child's Kakariko; its game day is `Action5` three times and `Action2`) showed its own talk answering only at the
stage's `Action2` and `Action5` of a five-place day, and ending as it started at `Action1`, `3`, `4` and on a
`Wander1`. Its talk's flow (`Npc_Hylia_012_Child`, entry `Talk`) starts with a switch on
`Npc_EventStarter.EventQueryAIScheduleCheckActorActionAll`, 27 cases: two an action in the order `Action1`, `Action2`...
(the even one at the place, the odd one on the way), the cases of its own day's actions going to its lines and every
other to `GameSystemActor.EventTriggerSendErrorToEventResource` ("a flow that is not passed"). 9 of the 43 talk flows
of Kokiri Forest and that village start so (the villagers with days; 8 with that error event); a row with no
`ActionType` answers as `Action1`. This explains the two walkers that did not answer in the adult village. So the stage
numbers a game character's places by its game day's own numbers (`game_numbers`: the default schedule's in their
order, then the story schedules', each only where the schedule has a talk (`talking_actions`: a state with no
`OnPlayerTalk` never starts the talk), then the unused from 1, or numbers of its own where its talk is another
character's too (below); `shared_numbers`, `Routine::places`), the anchors and links with them
(the game's link of that number is dropped: the applier's `link` sets the placement's first link to an anchor of
that number to the stage's and drops any other, so the character has one place of each number; the made village files
of four runs had one link a number, the stage's where it used that number, and the carpenter's other game links, a
door, a `DestinationAnchor` and two villagers he meets, stayed). What its schedule gives no number for (`Routine::silent`: a place past them, a walk with no
`Wander1` in any of its schedules with a talk; nothing for a character with no talk, or no actions where it talks)
was mute in the game, so the stage now copies the character's talk there (`talk_copy`, the user's decision of
2026-12-10, "Copy his talk to every place"). Each `OnPlayerTalk` row of its schedule (`GameSchedule::talk_rows`) is
looked up in the events' table (`RSDB/EventSetting.Product.*`, `Game::event_setting`: `FlowchartFileName`
`Work/Event/EventFlow/<name>.evfc` is the file `Event/EventFlow/<name>.bfevfl.zs`, `EntryPointName` the entry point),
and `evfl::action_switches` walks the flow from that entry point (nexts, cases, forks and joins, subflows into the
same flowchart) for the switches on `EventQueryAIScheduleCheckActorActionAll`. A case "answers" when its event is not
the action `EventTriggerSendErrorToEventResource`. Every answer the routine's day uses (two a place, `2(n-1)` at
`Action<n>` and `2n-1` on the way; `WALK_ANSWER` 22 on `Wander1`) that a switch does not answer becomes a `case` op
(`{ "op": "case", "switch", "answer", "like" }`, `patches/talk-copy-<k>.json`, one patch a flow) sending it where the
first of its game numbers that the switch answers goes (the same half: at the place for a place and a walk, on the way
for the way; else the other half, else the switch's first answering case). The switch's other cases stay, so the
character, and any other that shares the flow, says what it always said at the actions its day always had. The
numbering is read from the game's talks, game-free (every schedule file of the game and the flows its talks start, read
with a scratch reader): of the schedules with a talk, 31 start with that switch and 132 reach one, and they answer
`2(n-1)` and `2n-1` for each `Action<n>` of their day, 0 and 1 for a row with no `ActionType`, and 22 for `Wander1`
(`Npc_Hylia_037`, `040`, `043`, the three whose talking days walk; none answers 23). Nothing is copied, and the old rule holds (said in the schedule patch's
`description` with why, and refused with `keepTalk`, `plan.patrol`), when the talk cannot be read (no table, no row,
no flow file, not a flow, no such entry point), when the talk calls a flow of another flowchart that asks the action
itself (`asked_elsewhere`; a patch there would change every character that calls it: none of the 37 flowcharts the
game's talks call directly does), or when a switch has no answering case to copy. A talk that reaches no such switch
asks nothing and answers everywhere: nothing copied, said or refused. Leaving out an action of its own day is no
longer silent either (Npc_Hylia_014_Child's flow has no case for its `Action1` and `Action5`, its home and its
meeting): a day of the mod's that goes there gets the copy.

**Two characters, one talk.** The switch asks the speaker's own action, but its cases are one for every character whose
talk reaches it, so a number is a line of whoever stands at it. Characters whose talks reach one switch therefore take
numbers of their own (`shared_numbers`, the user's decision of 2026-12-11, "disjoint numbers"): each one's game-day
numbers first, as before, then numbers no other of their places takes (one with the same game numbers, a copy of the
same character, may share them: its copies go to the same lines), those the switch has no line for first (a number
with a line is another character's of the game's, as far as the stage can tell). Each answer a copy sends is then one
character's, to a line of its own. Before, a character's places past its game day took the next numbers, which could
be another character's lines (it said that one's words), and two characters' copies of one answer kept the first's
(the second said the first's line, review finding 8 of the base). Refused, `plan.patrol` naming the characters and the
flow: when the nine numbers run out on such a switch, and when two copies would still send one answer to two lines
(both walk, `WALK_ANSWER` being one answer; or both go to a number of their game days the flow has no line for). A
character whose talk asks nothing, or is not read, numbers its places as before. In the game itself no switch is
shared so: a game-free scan of the player's game (2026-12-11, every actor's schedule and the flows its talk rows start,
read with a scratch reader) found 380 actors with a schedule, 286 with a talk, 375 talk entry points, none started by
two schedule files, and one flow file reached by two (two graveyard tombstones' `MelodyGet_Sun_SubEvent`, no switch on
the action). So this guards the mods' days (and another game's data), not a case the game's characters have now.

**A day of several actions.** The game's schedules of one action are `Always`; its days of two are a `Noon` and a
`Night` action with a start hour each; its days of more (up to twelve) are `Free` actions, each with `StartTime` and
often `StartTime_Minutes` (uints). `content.schedule` writes one action as `Always` and several as `Free` with both
times. An action that goes to a place is `Action1` to `Action9` (the hashes of those names); the character's placement
has a link (`Links`: `{ Dst, Src, Gyaml: "Reference", Name: "Reference" }`, `Src` its own hash) to a placement of the
actor `AnchorAction<n>`, which is only a place and a rotation. Its `Setting` has `ArrivalAS` (what it does there) and
`IsAlignmentWaitPosition` (it takes the anchor's rotation). The stage adds each place as such an anchor
(`patches/anchors-<n>.json`, its id [`anchor_hash`]) and links the placement to it with a placements `set` with
`"link"`: the applier's `link` replaces the link to a placement of the same actor (the game's character has an anchor
of that number already), drops any further link to one, and makes `MoveRadius` reach it.

**A mod's own actor.** A copy's ActorParam inherits the `AIScheduleRef` of the actor it copies, a file of the RomFS
both would share. The pack builder (`pack::make`) takes a component file the pack does not hold from the RomFS
(`read("romfs:<path>")`), changes it and puts the copy in the new actor's pack under its name, so a routine of a mod's
actor is a `component AIScheduleRef` line of its pack spec with the same ops, and the game's actor's file is left. A
mod's own placement is added by `place-<n>.json` before the walk's patch applies; the stage does not look for it in
the game's file.

**The order.** One mod's patches of one file apply in their files' names' order: `anchors-<n>.json`, `place-<n>.json`
and `rails-<n>.json` (the places, placements and rails added) before `walk-<n>.json` (the placement that follows and
is linked).

A path's points are kept at least 0.65 apart: the village tests of the hand-written rails found a walker stalling
between points closer than its reach of one.

## Reading the merged data

`content.read` answers from the game's data as the RomFS serves it, every mod's layer included. A call checks its names
and queues the read (at most 64 wait, all mods together); a reader thread reads through `longshot-game`'s
`ContentReader` and settles the Promise at a later frame.

- **Rows**: `RSDB/<table>.Product.<n>.rstbl.byml.zs`, the highest `<n>` the RomFS has. The rows are indexed once by
  their `__RowId`, sorted in byte order, so a lookup is a binary search.
- **Texts**: `Mals/<code>.Product.<n>.sarc.zs`, the archive of the language asked, else the game's own. An actor's name
  is the label `<actor>_Name` in the pouch's, the enemies' or the people's message file; a map's name is its label in
  `LocationMsg/Location.msbt` with `_MQ`, `_Alternative`, `_Child`, `_Adult` taken off, else the label of its `Banc/`
  folder.
- **Components**: the actor's pack (`Pack/Actor/<actor>.pack.zs`), the component resolved and made a document.
- **Placements**: the map's `Dynamic` and `Static` files. A map's answer is made in parts and settles in parts; the
  reader waits while more than 8 MiB wait to be handed to the mods, and stops a read whose Promise was let go.

The bytes may come from a mod, so nothing in them is trusted: every offset is checked, containers nest to a fixed depth
and a value's JSON is capped. A file read once (a table, a language's texts) is kept for the session.

## What a game run has to confirm

Built from reading the game's files; the feature tests are its only runs in the game. A first run should confirm:

- A new item and a new actor copied from the game's appear and behave as the copied one; a changed game actor takes its
  changes. **Seen in a run** (Windows, adult Hyrule Field): `Player_Adult` changed to Dark Link's model (`modelOf`, and
  its ModelInfo and ActorInfo row set by `components` and `rows`) is drawn with it and runs with Link's animations.
- An item of a mod in a pause menu slot shows its icon.
- A placement of a mod's appears in its map, and a changed placement takes its change.
- New texts show, with the named control tags (`color`, `icon`, `page`) drawn as the game draws its own.
- A replaced music stream plays, and loops where it is set to.
- A saved flag is kept through a save and a load, an older save loads with it unset, and a save made with it loads
  with the mod off.
- A patrol: **seen in a run** (Windows, the adult village): the game's placed character walks to a closed path and
  around it, on a slope and round bends.
- Talking to a walker. **Seen in a run** with the story schedules kept: Npc_Hylia_007_Adult, who had not answered
  before, stops and talks. Npc_Hylia_052_Adult and Npc_Hylia_003_Adult did not answer while on their paths: for
  Npc_Hylia_003_Adult the talk's camera starts and lets go before the first line, and its other placement in the
  village, which follows no path, answers. Not yet known: whether those two answer at that spot on the game's own
  routine in the same save, and whether the walk is what ends the talk.
- A path's stops: the walker waits the seconds given (30 frames a second is read from the game's values, not measured),
  plays the animation and turns the way given; an open path is walked to its end and back.
- A schedule: the character changes action at each start, walks to a place by itself and stands there as given; whether
  the village's clock moves, and what a `Free` day does before its first start.
- A mod's own actor and placement: the copy patrols by the schedule in its pack while the game's actor keeps its own.

## Maps

What `content.map` writes and why, as game runs showed (a mod's map, `maptest` runs of 2026-11-30):

- **The arrival needs a doorway.** The game's arrival event (`Dm_SY_BancChangeArrive`) fades in, shows the HUD and
  starts the sound only when it finds the entrance actor named as the start, as at the game's own doors: a start with
  only its `StartPos` stays black and silent. Each start gets one in the static file: a
  `FieldAndDungeonEntranceEventRequestActor` named as the start (its way back out to the same arrival), linked
  (`Reference`) to two `DestinationAnchor`s, `FieldDungeonEntranceGo` and `HorsePos`.
- **Leaving walks Link to his door's `FieldDungeonEntranceGo`.** The leaving event (`Dm_SY_BancChangeGo`, what a
  travel plays) walks Link toward the `FieldDungeonEntranceGo` anchor linked to the event's starter while the screen
  fades out: at the game's doors the starter is the door itself, and its anchor is through the doorway, metres behind
  the arrival (Kakariko's: 8 to 28 m behind each `StartPos`, read from its Banc files), so Link walks on into the door.
  A start's `go` places its door's anchor; `world.travel`'s `starter` names the door that starts the event (the
  doorway's entrance actor, named as the start). Started by Link (no door, no link), the event walked him toward the
  map's origin, whatever way he was going: the yaw he took matched the origin's to a tenth of a degree from the
  kids' hole, the mine's mouth and the Goron Chamber's doorframe (Flame of Hope, 2026-12-08).
- **Placed actors do not collide.** A static actor's collision is the one its map's compound body holds for it (the
  game bakes every static actor's shape into the map's `Phive/StaticCompoundBody` file), so the game's floor pieces,
  blocks and scaled invisible walls (`FldObj_AirWall_*`) placed in a mod's map hold nothing, static or dynamic; an
  actor with a body of its own (a pot) has it. The mod's actors go in the dynamic file.
- **The collision is written**: `solids` become the map's compound, by `content::phive` (its module documentation has
  the file's layout): one actor, a body and an `hknpMeshShape` a mesh, every body on the ground's layer (6) with the
  ground's material (7, sub material 5). A box is cut into pieces of 50 m at most (a section's u16 vertices at 1/512 m
  span 128 m), and the pieces whose centres share a 50 m cell make one mesh (31 boxes at most: 255 vertices).
  Found by reading the game's compounds: the writer's container and shape tagfiles were checked against a room's
  (`SageRoom`) by writing it again from its parts, byte for byte (the type descriptions too); the meshes' vertex
  packing, primitives and 8-bit trees were read back as the game reads them. In the game: Link stands on written
  floors (a 200 m floor of 18 meshes, a raised block, an island 150 m out), falls where none is, and a closed room
  of written walls stops him (he walks into a wall and slides along it).
- **A new game's map** (`newGame`): the game's root sequence gives its title module (node `Title.module`) a constant
  input `FirstBancParam`, the first map's parameter file, handed down through `NormalTitle.module` to
  `Opening.module`'s map change (`ChangeBanc.module`, its `BancParam`). `content::ainb::newgame` sets it. Game runs: a
  new game from no save loaded a mod's map at once (no Kokiri Forest); with the opening's two events skipped, no intro
  video. Link arrived at the map's first arrival point by name (`Far` before `Gate`; `FromCinderHall` before
  `FromEmberMine` and `Gate`); setting the map change's `OverrideTraverseStartPosName` to another did not change it.
  In a campaign's map the opening's event camera stayed (`EventCamera`, 60 m off and looking away, then in Link's
  head: Link not drawn; Link and Navi at the arrival, moving); a travel to the map after (its arrival event) hands the
  camera back.
- **Not yet**: a solid's own material (the sound of steps, grass or stone), sensor bodies (water, climbing), meshes
  other than boxes (a model's triangles: the same section format takes them), and whether the game reads the
  compound's actor (its hash, a placement's) for more than switching bodies on and off.
