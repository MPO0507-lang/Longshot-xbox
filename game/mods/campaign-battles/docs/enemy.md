# Enemy (`flame.enemy/3`)

An enemy of the campaign: a copy of a game enemy (its behaviour, attacks and collision) with stats of its own, or **one
of the campaign's own** (`"from": "own"`) carried by a game enemy that gives it only its life, its hit box and its
damage events. Optionally a mesh of the campaign's (made in Blender) drawn in place of its look, one model or a rig of
parts played by its own clips, its own sounds, and moves of the campaign's on top of the game enemy's own, each a list
of steps. How it fights is data: its walk, its moves, when each is taken, the sounds its clips and animations cue.
Nothing of the game's ships: the copy is made on the player's PC from their own game (`content.actor`), and the mesh,
clips and sounds are the campaign's own files. Or **one of the game's enemies taken** (`takes`): every one of it, in
every map, changed in place in the stats the file states ([below](#one-of-the-games-enemies-takes)).

The examples here are Flame of Hope's two enemies, the Cinder Golem and the Grave Stalfos: a campaign of your own
writes its own in `data/enemies/<id>/enemy.json`, each asset's files beside it. The paths of their make scripts
(`data/enemies/cinder-golem/make.py`...) are that campaign's repository's, not the mod's.

```json
{
  "format": "flame.enemy/2",
  "id": "cinder-golem",
  "name": "Cinder Golem",
  "from": "own",
  "carrier": "Enemy_Stalfos",
  "stats": { "life": 80, "attack": 1.5, "guard": 0.6 },
  "mesh": { "rig": "rig.json", "scale": 1.4 },
  "sounds": { "step": "sounds/step.wav", "slam": "sounds/slam.wav", "hurt": "sounds/hurt.wav" },
  "walk": { "speed": 1.6, "near": 2.2 },
  "moves": [
    {
      "move": "ground-slam", "every": 4, "range": [0, 2.8],
      "steps": [
        { "ring": "self", "radius": 3 },
        { "clip": "attack" },
        { "wait": 0.77 },
        { "hit": "self", "radius": 3, "damage": 4, "impact": { "rumble": { "strength": 0.8, "seconds": 0.35 } } },
        { "wait": 0.25 }
      ]
    }
  ]
}
```

| Field | Type | | What |
|---|---|---|---|
| `id` | id, at most 20 | required | Its id (an encounter's foes name it) |
| `name` | text | required | Its name |
| `from` | `Enemy_...` or `"own"` | required | The game's enemy it is a copy of; `"own"`: one of the campaign's own, on `carrier` |
| `carrier` | `Enemy_...` | `Enemy_Stalfos` | An own enemy's carrier (below); only with `"from": "own"` |
| `stats.life` | 1 to 4000 | required | Its life, in quarter hearts (the copy's `Life` component) |
| `stats.attack` | 0 to 10 | 1 | Its hits on Link, times this: its moves' hits and the things it throws, where they are dealt (rounded to quarter hearts), the game's own blows of its type by a `rules.damageTaken` rule |
| `stats.guard` | 0 to 10 | 1 | Link's hits on it, times this; below 1 it takes less (`rules.damageDealt`, by target). A rule is on the enemy's type: one a battle, however many foes of the enemy it has |
| `mesh.file` | a `.glb` of its folder | one of the two | A glTF 2.0 file of the campaign: drawn following the enemy (`gfx.world.model`), base colours, its rest pose |
| `mesh.rig` | its folder's `rig.json` | one of the two | A rig ([rig.md](../../../campaign-lib/docs/rig.md)): its parts drawn following the enemy, posed by its clips (below) |
| `mesh.scale`, `mesh.yaw`, `mesh.offset` | | 1, 0, `[0,0,0]` | Its size, its turn and its place from the enemy's |
| `mesh.hideBase` | boolean | `true` | Whether the game enemy's own look is hidden under it (`actors.setVisible`); an own enemy's always is |
| `sounds` | name → a `.wav` or `.ogg` of its folder | none | At most 16, played on the enemy (`audio.playOn`): a rig clip's marks name them; without a rig, `hurt` and `death` play when it is hit and when it falls; its moves' `sound` steps and its `cues` play the others |
| `moves` | at most 8 | none | Moves of the campaign's, each a list of steps ([below](#moves)) |
| `pick` | `"first"` or `"random"` | `"first"` | Which of its ready moves it takes: the first in its list, or one at random by their `odds` |
| `rest` | 0 to 30 s | 1.5 | Seconds it rests after any move |
| `cues` | clip or state → cues | none | Sounds on its clips' marks and its animation states' times ([below](#cues-sounds-on-its-clips-and-animations)) |
| `walk` | `{ speed, near, state, stand }` | none | It walks to Link itself: the campaign holds its place each frame (the game enemy's own way of moving overruled: a Moblin charges, a lunge of metres in a moment) and steps it toward him at `speed` metres a second, turned to him, stopping `near` metres (2) from him; its rig's `walk` clip plays at that speed, or, without a rig, `state`: the game animation its body plays meanwhile, by its state's name and `stand`: the one it is put in once it stops (near Link, or a move of its own on), so it never walks on the spot. It walks once the game has made it appear (its behaviour past `Appear`, which waits for its own animation), and while it walks the game's own plays of its body are cancelled (the runtime's animation rules), given back when it stops; a one-shot behaviour of the game's AI the walk cuts short (`BackStep`) may wait for its animation for good, hence `stand`. The Cinder Golem walks so (its own rig). The Grave Stalfos has no walk: the campaign's maps have a navmesh ([map](../../campaign-maps/docs/map.md#navmesh)), on which the game's Stalfos moves by its own AI (runs at Link, strafes in its `Walk`, backsteps), as in Kakariko |
| `bones` | its folder's `bones.json` | none | Its body's clips ([bones.md](bones.md)): a Blender animation of the game skeleton's bones, which its `clip` steps play |

### One of the game's enemies (`takes`)

A file that `takes` one of the game's enemies changes **every one of it, in every map** (those the game placed and those
an encounter spawns by the game's name), while the campaign is played: only the stats the file states, the rest staying
the game's. A file with `takes` alone changes nothing (it names the enemy, and the enemy stays the game's).

```json
{ "format": "flame.enemy/3", "id": "tough-octorok", "takes": "Enemy_Octorok", "stats": { "life": 12, "attack": 1.5 } }
```

| Field | | What |
|---|---|---|
| `takes` | required | The game's enemy, by its actor's name (`Enemy_Octorok`) |
| `stats.life` | none: the game's | Its life in quarter hearts: its actor's own `MaxLife`, changed in place (Longshot's `changeActor`) |
| `stats.attack` | none: the game's | Its blows on Link times this (a damage rule on its type, `rules.damageTaken`) |
| `stats.guard` | none: the game's | Link's hits on it times this (`rules.damageDealt` on its type) |
| `from`, `carrier`, `name`, `mesh`, `sounds`, `moves`, `pick`, `rest`, `cues`, `walk`, `bones` | refused | Its look, moves, sounds and name stay the game's |

- **Every one, everywhere**: there is no single one changed in place. One of them placed or behaving differently is a
  new enemy, a copy (`from`, above), placed apart (an encounter's foe).
- An encounter's foe of it names the game's enemy (`"enemy": "Enemy_Octorok"`), which is already changed; naming the
  file's id is refused, and so are two files taking one enemy.
- Its life is made on the player's PC as the campaign starts (the content stage); its attack and guard are rules the
  submod sets as it starts. Both are the campaign's playthroughs' only: the original story's Octoroks stay the game's.
- The damage rules match the enemy by its **type** (its life parameters' name, as `longshot/actors` gives it), which
  for the game's enemies is taken to be its actor's name, as Longshot's own examples write it: an enemy whose type is
  another is not matched (a game run will say; its life, by `changeActor`, is its actor's either way).

To change the game's Octoroks, step by step:

1. Write `data/enemies/<id>/enemy.json` with `takes` and only the stats you want changed.
2. Start the campaign: the log says `battles: 1 of the game's enemies taken, 1 given a life of the campaign's` and, for
   an attack or a guard, `battles: the game's Enemy_Octorok attack changed`.
3. Meet one anywhere in the game while the campaign is played: it takes the hits and deals the blows you stated.
4. To undo it, delete the file (a file with `takes` alone is the same as none).

### An own enemy and its carrier

`"from": "own"` makes an enemy of the campaign's own, with no game enemy of its look: the content part declares a copy
of its **carrier** (`carrier`, else `DEFAULT_CARRIER` in `game/campaign-lib/src/battles/enemy.ts`: `Enemy_Stalfos`) with
the enemy's life, and the battle hides the carrier's look under the enemy's mesh (so an own enemy must have a `mesh`,
and its `hideBase` stays true). The carrier gives only its life, its hit box (Link's sword and arrows hit it there) and
its damage events (`actors.damaged`, `died`); its own blows on Link do nothing (a `rules.damageTaken` rule of scale 0
on the hits it deals that the game marks as not the player's: the moves' hits, `actors.damage`'s, the game marks as the
player's). Pick a carrier Link's sword hurts, of the enemy's size, that stays: the Stalfos takes sword hits (a game
run, 2026-12-04) and stays by day; the Moblin never took one; the Stalchild burrows back into the ground by day and the
game takes it away (a game run, 2026-12-08). One the game takes away alive anyway is made again where it was, with its
life: the battle is never won with it alive. A walking own enemy is held where the campaign walks it; one without `walk` moves as
its carrier does.

### Its rig's clips

`walk` while it moves faster than 0.4 m/s (played faster as it runs: its keys are for 1.6 m/s), `attack` while the
game's behaviour for it is an attack (its behaviour's name holds "attack": a preview read, to confirm in a run), `hit`
when it is hit, `death` once it falls (held while the game shows its body), `idle` otherwise; 0.15 s blends between
two. A clip the rig lacks is never played; `idle` is required.

### Moves

On top of the game enemy's own behaviour, while its battle stands. Each waits `every` seconds (`first` before its first:
half of `every` when left out), starts when Link is within its `range` (`[nearer, farther]` metres, on the ground), and
the enemy rests `rest` seconds after any move. When several are ready, `pick` chooses: the first in the list, or one at
random weighted by their `odds` (1; a move of odds 0 is never picked at random). While it runs the enemy turns to
`face` (`"link"`, the aimed point `"aim"`, or `"none"`), and its walk stops.

| Move field | | What |
|---|---|---|
| `move` | required | Its name (a lower-case word with `-`: the logs', the debug page's) |
| `every` | required | Seconds between two of it, 1 to 120 |
| `first` | `every / 2` | Seconds before its first |
| `range` | required | `[nearer, farther]` metres from Link |
| `odds` | 1 | Its weight when picked at random |
| `face` | `"link"` | What it turns to while it runs |
| `steps` | required, 1 to 32 | What it does, in order |

#### Steps

Each step is an object with one kind as its key; the runner (`game/mods/campaign-battles/src/moves.ts`) runs them in order, each
frame as far as the next one that takes time (`wait`, `leap`, `dash`). Places: `"self"` the enemy, `"aim"` the point its
`aim` step fixed (a step that acts there needs an `aim` before it).

| Step | Its fields | What |
|---|---|---|
| `{ "aim": "link" }` | | The point it aims at fixed: where Link stands (on the ground under him, once the navmesh answers) |
| `{ "ring": "self"\|"aim", "radius" }` | `color` `#ff5a1f` | A ring shown on the ground until the move ends (its telegraph); a `hit` there flashes it |
| `{ "wait": 0.6 }` | | Seconds waited |
| `{ "wait": "release" }` | | Until the clip playing passes its mark of that name; `"end"`: until it ends. A clip of its `bones`, started by a `clip` step before it in the move: a rig's clip is waited for in seconds, and a clip that loops has no end to wait for (each refused when the data is read) |
| `{ "anim": "Walk" }` | | A game animation state played on its body (`actors.play`), by the game's name; one its graph lacks is said once in the log |
| `{ "clip": "throw" }` | | One of its own clips: its `bones`'s on its game body (`actors.setPose`, added), else its rig's. Without a rig, a name its `bones` file lacks is refused when the data is read |
| `{ "pose": [{ "bone", "turn": [p, y, r] }] }` | | Bones of its game body turned and held; `[]` lets them go |
| `{ "sound": "leap" }` | `at` `"self"` | One of its sounds, on it or at the aimed point |
| `{ "leap": 0.7 }` | `height` 3 | It leaps onto the aimed point in an arc, in that many seconds |
| `{ "dash": 0.6, "speed" }` | | It rushes at Link at `speed` m/s for that many seconds, stopping at its walk's `near` (or a metre) |
| `{ "hit": "self"\|"aim", "radius", "damage" }` | `shieldable` true, `impact` | Link within `radius` m of the place (and 2.5 m of its height) is hit `damage` quarter hearts |
| `{ "spawn": "thrown-bone.glb", "speed", "reach", "radius", "damage" }` | `from` `[0, 1.3, 0]`, `shieldable` true | A spinning mesh of its folder thrown from `from` (`[right, up, forward]` m of it) straight at Link, flying `reach` m: it hits him within `radius` m, `damage` times its `stats.attack` |
| `{ "guard": 1.2 }` | | Link's hits on it do nothing for that many seconds (`rules.damageDealt`, scale 0 on its type: every foe of this enemy in the battle is guarded meanwhile) |

Link is hit through the game's own damage path (`actors.damage` on him, as from the enemy): `damage` quarter hearts
before his defense, Heart protection and the damage rules, as the game's own hits. Every hit is **shieldable** unless
it says `"shieldable": false`: Link's shield, up (a shield equipped, the game's actor of it on him, and his body in one
of the game's lock-on states: the game raises the shield while he targets, ZL) and turned toward the blow (within 70
degrees of his facing: toward the enemy for a hit round it, where it leapt from for a hit at the aimed point, where a
thrown thing flies from), takes it: a clack, no hit. A hit's `impact` is the blow felt where it lands: `ring` a
shockwave spreading over the ground to `radius` m in `time` s (0.35) in `color` (`#e8d9b0`), and/or `rumble` the
controller shaken (`strength` 0 to 1, 0.5; `seconds`, 0.2).

The Grave Stalfos's bone throw, its blade put away first and drawn again after (its clips keyed in its
`make_moves.py`, their sounds cued on their marks):

```json
{
  "move": "bone-throw", "every": 4, "range": [4, 14],
  "steps": [
    { "clip": "sheathe" }, { "wait": "end" },
    { "clip": "throw" }, { "wait": "release" },
    { "spawn": "thrown-bone.glb", "speed": 10, "reach": 18, "radius": 0.9, "damage": 2 },
    { "wait": "end" },
    { "clip": "draw" }, { "wait": "end" }
  ]
}
```

### Cues: sounds on its clips and animations

`cues` maps a clip's name (of its `bones`) or a game animation state's (`Walk`) to sounds: each `{ "sound", "mark" }`
plays on the clip's mark of that name (as a rig's clips play theirs, [rig.md](../../../campaign-lib/docs/rig.md)), or `{ "sound", "at" }` that
many seconds into it, again each `every` seconds while it plays (a footfall on a walk). A state's time is counted from
when the enemy's body is seen in it, not read from the game's animation, so a cue on a game state is timed by ear.
A cue at 0 s (or a mark at a clip's start) is heard on the clip's first frame; a looping clip's cues are heard on each
pass. A cue's `mark` must be a mark of the clip it is under, in the `bones` file: checked when the data is read.

```json
"cues": {
  "throw": [{ "sound": "throw", "mark": "release" }],
  "Walk": [{ "sound": "step", "at": 0.2, "every": 0.5 }]
}
```

How Flame of Hope makes its own (its repository's files, an example of the workflow: none of it is part of the mod):
the Cinder Golem is made by its folder's `make.py` (`blender -b --factory-startup --python
data/enemies/cinder-golem/make.py`): blocks of basalt with glowing seams, ember eyes and a core, six parts, five clips and their
sound marks, saved as its folder's `cinder-golem.blend` (edit the clips there, then `game/campaign-lib/tools/export_rig.py`). Its sounds and the
Stalfos's are synthesised by that campaign's `tools/make_enemy_sounds.py`; the thrown bone is `data/enemies/grave-stalfos/make_thrown_bone.py`'s.

### What is checked, and when

When the game starts (the mod's content module; in a test, `game.content.error`), each with its file and the place in
it: every field's form and range; an id used twice; a mesh, a rig, a sound, a thrown mesh or a `bones` file that is not
in the campaign; a `sound` step or a cue naming a sound the enemy lacks; a step at the aimed point with no `aim` before
it; a `clip` step, a wait's mark or a cue's mark the `bones` file lacks; a foe of an encounter that is neither an enemy
of the campaign's nor `Enemy_...`; a prize that is no tier of the campaign's items. Not checked (found in play, or in the log): that `from`, a carrier, an `anim` or a
walk's `state` are names the player's game has; a clip name of a rig; the bones a clip turns.

**Not yet for one of the game's enemies (`takes`):** its look (a mesh over every one of it), its moves, its sounds;
one of them placed by the game counted in an encounter (an encounter spawns its own foes: the game's room's foes and
bars are its placements', which a mod cannot yet make present only under a flag), so a room of the game's cannot be
made a battle of the campaign's in place.

**Not yet:** a rig's parts are rigid (Longshot's `gfx.world.model` reads no skins: no bending mesh), lit by one light
from above, not by the game's. It follows the enemy's place and facing; its clips are chosen from what the enemy does,
not played by the game's own animation, so a game attack's hit and the `attack` clip's slam are not timed together. A
move is the campaign's script: the game enemy's own animation plays under it (a leap is a moved body, not a jump), and
its hits on Link do not go through the game's damage (no knock-back; the shield is the moves' own check, above). A
`clip` step turns the game body's bones, it does not take its held weapon away (the Grave Stalfos's sword stays in its
hand while it "sheathes" it: a game state of the Stalfos's for it, if one exists, would be an `anim` step). A cue on a
game state is timed from when it is seen, not from the game's animation frames (no animation event reaches a mod). An
own enemy's carrier still runs its AI under the mesh (its blows made harmless, its place held only while it walks);
`spawn` throws only along a straight line from the enemy, not from a bone's place. An enemy's stats and its `guard`
are rules on its type, the only handle the game's damage has: two foes of one enemy in a battle share them (one's
guard up guards both). True new moves of the game's (a
state of the enemy's animation state machine, its own clips) are the next Longshot work.

The game's enemies move by their own AI over a map's navmesh. Before the campaign's maps had one (2026-12-06), placed
there by name the Stalfos, the Moblin, the ReDead and the Stalchild stood, waited and struck in place, where in
Kakariko the same Stalfos backsteps, strafes in its `Walk` and runs at Link; hence `walk`. Now each map has its
navmesh, made by the game as it loads ([map](../../campaign-maps/docs/map.md#navmesh)): a Stalfos spawned in Emberfall
(played 2026-12-06, the navmesh fork) runs at Link, jump-attacks, strafes and backsteps as in Kakariko. `walk` stays
for the battles that use it; an enemy without one moves by itself. And `play` (a walk's `state`, its
`stand`, an `anim` step) knows only the states the Mod API reads from the game's data for the actor: on the Stalfos,
23, among them `Walk` and `WeaponTripleAttackChance` but not the `Wait`, `BackStep`, `Run` or `Appear` its AI plays
(a Longshot request: the state set as the actor's controller has it).

## Modelled from the game

`game/mods/campaign-battles/test/model/enemy/`: `stronger-octorok.json`, the game's Octorok toughened as a copy (three times its
life, its rocks twice as hard); `octorok-taken.json`, every one of the game's Octoroks toughened in place (`takes`); `stalfos-guard-leap.json`, the game's Stalfos's way of fighting as
steps (its guard up, a jump at Link and a slash where it lands, picked at random); `own-wisp.json`, an enemy of no game
look on the default carrier.

## Versions

- **3** (2026-12-10): `takes`, one of the game's enemies changed in place (only its stated stats). A version-2 file
  reads as it did.

- **2** (2026-12-04): a move is a list of `steps` (with `first`, `odds`, `face`), `pick`, `rest`, `cues`, and
  `"from": "own"` with `carrier`. A version 1 file still reads: its `leap-slam`, `ground-slam` and `bone-throw` moves
  become the same moves as steps (`ENEMY.migrate[1]` in `game/campaign-lib/src/battles/enemy.ts`); a `ground-slam`
  plays its rig's `attack` clip when the enemy has a rig, its `slam` sound when it has none.
- **1** (2026-11-30): the first; `mesh.rig`, `sounds` and `moves` added the same day (optional fields: the version
  stays 1).
