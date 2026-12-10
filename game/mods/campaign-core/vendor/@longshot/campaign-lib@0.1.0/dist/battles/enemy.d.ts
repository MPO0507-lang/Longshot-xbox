import { type Json, type Localized, type Versions } from "../data/read.js";
export type Stats = {
    /** Its life in quarter hearts. */
    readonly life: number;
    /** Its hits on Link, times this. */
    readonly attack: number;
    /** Link's hits on it, times this (below 1: it takes less). */
    readonly guard: number;
};
export type { Mesh } from "../rigs/rig.js";
import type { Mesh } from "../rigs/rig.js";
/** The game enemy an own enemy (`"from": "own"`) is carried by when its data names none: Link's sword hurts it (a
 *  game run, 2026-12-04: the Stalfos takes its hits; the Moblin never does), it stays by day (the Stalchild burrows back
 *  into the ground by day and the game takes it away: a game run, 2026-12-08), it is of a man's size, and its look is
 *  hidden under the enemy's mesh. */
export declare const DEFAULT_CARRIER = "Enemy_Stalfos";
/** A bone of the game enemy's model turned on top of its own animation (`actors.setPose`, mode add): its name as
 *  `actors.pose` gives it (`Arm_1_R`), the turn in degrees in its own axes. */
export type PosedBone = {
    readonly bone: string;
    readonly turn: {
        readonly pitch: number;
        readonly yaw: number;
        readonly roll: number;
    };
};
/** A blow felt where it lands: a shockwave `ring` spreading over the ground to `radius` metres in `time` seconds
 *  (`color`), and/or the controller's `rumble` (its strength, 0 to 1, for `seconds`). */
export type Impact = {
    readonly ring?: {
        readonly radius: number;
        readonly time: number;
        readonly color: string;
    };
    readonly rumble?: {
        readonly strength: number;
        readonly seconds: number;
    };
};
/** Where a step acts: on the foe itself, or at the point its move aimed at (an `aim` step: where Link stood). */
export type Place = "self" | "aim";
/** One step of a move, run in order (game/mods/campaign-battles/docs/enemy.md, "Steps"). */
export type Step = 
/** The point the move aims at fixed: where Link stands now (on the ground under him, once the navmesh answers). */
{
    readonly step: "aim";
}
/** A ring shown on the ground (the blow's telegraph) until the move ends; a `hit` flashes it. */
 | {
    readonly step: "ring";
    readonly at: Place;
    readonly radius: number;
    readonly color: string;
}
/** Seconds waited; or until the clip playing passes its mark of that name; or until it ends (`"end"`). */
 | {
    readonly step: "wait";
    readonly seconds?: number;
    readonly mark?: string;
}
/** A game animation state played on its body (`actors.play`: the Stalfos's `Walk`). */
 | {
    readonly step: "anim";
    readonly state: string;
}
/** A clip of its own played: its rig's (a mesh of parts), else its `bones`'s on its game body. */
 | {
    readonly step: "clip";
    readonly clip: string;
}
/** Bones of its game body turned on top of its animation and held; an empty list lets them go. */
 | {
    readonly step: "pose";
    readonly bones: readonly PosedBone[];
}
/** One of its sounds played on it, or at the aimed point. */
 | {
    readonly step: "sound";
    readonly sound: string;
    readonly at: Place;
}
/** It leaps to the aimed point in an arc: `time` seconds in the air, `height` metres up. */
 | {
    readonly step: "leap";
    readonly time: number;
    readonly height: number;
}
/** It dashes toward Link at `speed` m/s for `seconds` (stopping at its walk's `near`, or a metre). */
 | {
    readonly step: "dash";
    readonly speed: number;
    readonly seconds: number;
}
/** Link within `radius` metres of the place (and 2.5 m of its height) is hit `damage` quarter hearts, unless his
 *  shield takes it (a shieldable blow); `impact` felt there. */
 | {
    readonly step: "hit";
    readonly at: Place;
    readonly radius: number;
    readonly damage: number;
    readonly shieldable: boolean;
    readonly impact?: Impact;
}
/** A thing of its own thrown at Link: `mesh` (a `.glb` of its folder) from `from` ([right, up, forward] metres of
 *  the foe), straight at where he is at `speed` m/s for `reach` metres, spinning; it hits him within `radius`. */
 | {
    readonly step: "spawn";
    readonly mesh: string;
    readonly from: readonly [number, number, number];
    readonly speed: number;
    readonly reach: number;
    readonly radius: number;
    readonly damage: number;
    readonly shieldable: boolean;
}
/** For `seconds`, Link's hits on it do nothing (its guard up: `rules.damageDealt` on its type, then let go). */
 | {
    readonly step: "guard";
    readonly seconds: number;
};
/** A move of the campaign's own, run by the battles system on top of the game enemy's own (src/moves.ts). */
export type Move = {
    /** Its name (the debug page's, a log's). */
    readonly move: string;
    /** Seconds between two of it, and before its first; how far Link may be (metres) for it to start. */
    readonly every: number;
    readonly first: number;
    readonly range: readonly [number, number];
    /** Its weight when the enemy picks among its ready moves at random (`pick`); a move with 0 is never picked so. */
    readonly odds: number;
    /** Who it turns to while it runs: Link, the aimed point, or neither. */
    readonly face: "link" | "aim" | "none";
    readonly steps: readonly Step[];
};
/** A sound a clip or an animation state cues: at `at` seconds into it (again each `every` seconds while it plays),
 *  or at its mark of that name (a clip of its `bones`). */
export type Cue = {
    readonly sound: string;
    readonly at?: number;
    readonly mark?: string;
    readonly every?: number;
};
export type Enemy = {
    readonly id: string;
    readonly name: Localized;
    /** The game's enemy it is a copy of: its behaviour, its attacks, its collision (`Enemy_Stalfos`); for an own
     *  enemy, its carrier. */
    readonly from: string;
    /** One of the campaign's own (`"from": "own"`): its game enemy (`from`) only carries it, its look hidden. */
    readonly own: boolean;
    readonly stats: Stats;
    readonly mesh?: Mesh;
    /** Its sounds by name (`.wav` or `.ogg` files of its folder: `sounds/step.wav`), played on it: a rig clip's marks name them; `hurt` and
     *  `death` play when it is hit and when it falls (an enemy without a rig); its moves' `sound` steps and its cues play the others. */
    readonly sounds: {
        readonly [name: string]: string;
    };
    readonly moves: readonly Move[];
    /** How it picks a move when more than one is ready: the first in its list, or at random by their odds. */
    readonly pick: "first" | "random";
    /** Seconds it rests after any move. */
    readonly rest: number;
    /** Sounds its clips and animation states cue, by the clip's or the state's name. */
    readonly cues: {
        readonly [clipOrState: string]: readonly Cue[];
    };
    /** Its own body's clips (a Blender animation of bones named as the game's skeleton has them: `bones.json`,
     *  flame.bones/1, written by game/mods/campaign-battles/tools/export_bones.py), which its `clip` steps play. */
    readonly bones?: string;
    /** It walks to Link itself, the campaign holding its place each frame (the game enemy's own way of moving
     *  overruled): `speed` metres a second, stopping `near` metres from him. */
    readonly walk?: Walk;
};
/** How it walks: `speed` m/s, stopping `near` m from Link; `state`, the game animation its body plays meanwhile (the
 *  game's own, by its state's name: the Stalfos's `Walk`), and `stand`, the one it is put in once it stops (the
 *  Stalfos's guard stance: the game's AI, its one-shot behaviours cut short by the walk, may not play its own again); a rig
 *  plays its own `walk` clip. */
export type Walk = {
    readonly speed: number;
    readonly near: number;
    readonly state?: string;
    readonly stand?: string;
};
/** One of the game's enemies taken (`takes`, version 3): every one of it, in every map, while the campaign is played.
 *  Each stat present changes that part of it, a stat absent stays the game's; with `takes` alone nothing changes. */
export type TakenEnemy = {
    readonly id: string;
    /** The game's enemy (`Enemy_Octorok`). */
    readonly takes: string;
    /** The stats the file states, each in place of the game's: its life (its actor's MaxLife, every one of it), its
     *  hits on Link times `attack`, Link's hits on it times `guard`. */
    readonly stats: Partial<Stats>;
};
/** An enemy file: one of the campaign's (`enemy`), or one of the game's taken (`taken`). */
export type EnemyFile = {
    readonly enemy: Enemy;
} | {
    readonly taken: TakenEnemy;
};
/** The keys of a value that should be an object of free names (sounds, cues): none for one that is not, which `object`
 *  then refuses with its place (`Object.keys(null)` throws a bare TypeError, with no file). */
export declare const keysOf: (v: Json | undefined) => string[];
export declare const ENEMY: Versions<EnemyFile>;
/** Either kind of enemy file. */
export declare function readEnemyEntry(file: string, value: Json): EnemyFile;
/** An enemy of the campaign's (one that takes one of the game's is refused: `readTakenEnemyFile`). */
export declare function readEnemyFile(file: string, value: Json): Enemy;
/** One of the game's enemies taken (`takes`). */
export declare function readTakenEnemyFile(file: string, value: Json): TakenEnemy;
/** Whether a name is the game's enemy (`Enemy_Octorok`) rather than one of the campaign's (`cinder-golem`). */
export declare const isGameEnemy: (name: string) => boolean;
/** The meshes an enemy's moves throw (their `spawn` steps), to read before a battle. */
export declare const thrown: (e: Enemy) => string[];
