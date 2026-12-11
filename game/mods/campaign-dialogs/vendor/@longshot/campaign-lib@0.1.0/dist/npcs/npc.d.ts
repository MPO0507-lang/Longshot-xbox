import { type Json, type Localized, type Versions } from "../data/read.js";
export type Point = readonly [number, number, number];
/** One part of the day: from its hour, in its map, standing at a place (`go`) or walking a path (`walk`: its points;
 *  `path`: one drawn in a campaign map, by name). */
export type Action = {
    /** Its name, for a dialog's trigger to name it (`when.at`): one of the NPC's day. */
    readonly id?: string;
    /** Its start in hours: 6.5 for "6:30". */
    readonly at: number;
    readonly map: string;
    readonly gait: "walk" | "run";
    /** Where it leaves this map, in its metres, when the day's next action is in another map: with the look's `moves`,
     *  in a campaign map, it walks there, then is gone (Bolder out of his chamber's doorway). */
    readonly out?: Point;
    /** Held only while this campaign flag is set (`not`: while it is not): Bolder trapped in his chamber until freed;
     *  the smith mourning at his cold forge until Link first talks to him (`!quest.the-last-fire`: a quest's progress). */
    readonly while?: {
        readonly flag: string;
        readonly not?: true;
    };
} & ({
    readonly go: Point;
    readonly face?: number;
    readonly animation?: string;
    /** In a campaign map: a state of its look's animation graph it holds there (`Ball_Wait`: a Goron curled up),
     *  the game's own plays of its body held off (the NPCs submod's src/present.ts). */
    readonly pose?: string;
    /** With `pose`: the speed its pose plays at (1 its own; 0 held at its first frame: the smith bent over, his
     *  hands on his face, `Crouch_Ed` held), kept on its body (`actors.setAnimRate`). */
    readonly rate?: number;
    /** In a campaign map: a face animation of its look held there (`Face_Def_Sad_Wait`: `actors.faceNames` lists a
     *  look's), the game's own plays of its face held off. */
    readonly expression?: string;
    readonly sound?: WorkSound;
    /** In a campaign map: a path drawn in the map (its empties `walk = "<path>/<k>"`, game/mods/campaign-maps/docs/map.md) it
     *  walks along on its way here, from the end nearest to it: the campaign's maps have no navmesh to find a way. */
    readonly by?: string;
} | {
    readonly walk: readonly Point[];
    readonly closed: boolean;
}
/** In a campaign map: a path drawn in the map, by name, walked round (closed) or there and back. */
 | {
    readonly path: string;
}
/** A taken character whose file gives no day: the game's own day, which this reader does not know (one action,
 *  at every hour, in its map: so every reader of a day finds it there). */
 | {
    readonly own: true;
});
/** A character the game placed, taken where it stands: its actor (`Npc_Hylia_012_Child`), the game map it is placed
 *  in (`KakarikoVillage`; the NPC's `age` picks the map's file) and its placement there (16 hex digits, as
 *  `read.placements` and `mod catalog --maps` give it). */
export type Takes = {
    readonly actor: string;
    readonly map: string;
    readonly placement: string;
};
/** A sound of its work at a place (the smith's anvil), played on it while it is there, every `every` seconds (a
 *  random time between the two). */
export type WorkSound = {
    readonly file: string;
    readonly every: readonly [number, number];
};
/** How it reacts to an item Link shows near it (the items submod: an item with a place of its own in the item selector,
 *  used with ZL or ZR, held up over his head), or to a carriable brought to it (the quests submod: put down by it), as
 *  the game's characters react to a trade item shown them: it turns to him, plays a state of its body once, makes a
 *  sound, and sets a flag (a dialog's `when`). */
export type Reaction = {
    /** The item shown: its id, or one tier's id (`pearl`); or the carriable brought. */
    readonly to: string;
    /** How near Link it reacts (metres). */
    readonly within: number;
    /** Only while this campaign flag is set (`not`: while it is not), as an action's `while`. */
    readonly while?: {
        readonly flag: string;
        readonly not?: true;
    };
    /** A state of its look's body, played once (`Act_Ocarina_Applause`: clapping). */
    readonly play?: string;
    /** A face animation of its look, played with it. */
    readonly expression?: string;
    /** A sound of its folder, played on it. */
    readonly sound?: string;
    /** The campaign's flag set to 1 (`:MaskSeen`). */
    readonly set?: string;
    /** How long it reacts before it goes back to what it did (seconds). */
    readonly for: number;
};
/** How it gets about in a campaign map, by a gait: a state of its look's body played while it walks (the game's
 *  `Def_Move_Walk`, `Def_Move_Run`; a Goron's roll `Goron_Move_Roll`) and its speed (metres a second, to match the
 *  animation's stride). */
export type Move = {
    readonly play: string;
    readonly speed: number;
};
/** What talking to it does, after what it says (its dialog's, data/npcs/<id>/dialog.json). */
export type Talk = {
    readonly shop?: string;
    readonly minigame?: string;
};
/** Where a placement stands: its point in the map (`[x, y, z]`) and, when given, the way it faces (degrees about y). */
export type Moved = {
    readonly go: Point;
    readonly face?: number;
};
/** One finer change of a taken character: a place its game day goes to (`anchor`: the game's `AnchorAction<n>`
 *  placement it is linked to, by its id) moved; or the path its game day walks (`rail`: its points) made anew. */
export type Change = ({
    readonly anchor: string;
} & Moved) | {
    readonly rail: readonly Point[];
    readonly closed: boolean;
};
export type Npc = {
    readonly id: string;
    /** Its name. A taken character's is the game's own unless its file gives one (`renamed`); left out, its actor's. */
    readonly name: Localized;
    /** The game's character it is a copy of (`Npc_Hylia_035_Child`): its model, animations and behaviour. A taken
     *  character's own actor. */
    readonly look: string;
    /** A character the game placed, taken where it stands (no copy is made): only what its file states is changed (its
     *  name, its day, its talk by a dialog); the rest of it stays the game's. */
    readonly takes?: Takes;
    /** A taken character whose file gives it a name: the game's own label of its name is replaced. */
    readonly renamed?: true;
    /** A taken character's placement moved (and turned): where the game places it, in every state of the story. */
    readonly place?: Moved;
    /** A taken character's finer changes, each its own part of the game's: a place of its game day moved (its anchor),
     *  the path its game day walks made anew (its rail). */
    readonly changes?: readonly Change[];
    /** Which version of the maps it lives in. */
    readonly age: "child" | "adult";
    /** Its day, in the order of the hours: each action holds until the next one's hour, the last through the night. */
    readonly day: readonly Action[];
    readonly talk?: Talk;
    /** Its voice (a `.wav` or `.ogg` of its folder: `voice.wav`), played on it when Link talks to it. */
    readonly voice?: string;
    /** The seek it hides in (a day's `{ "hide": "<seek>" }`): while it hides, at the spot picked for it there (its day's
     *  actions, one a spot, added where the NPCs are read: catalog.ts). */
    readonly hide?: string;
    /** Unseen: its body hidden once it is spawned (actors.setVisible), so it is a presence Link talks to where something
     *  of the map stands (the Flame Altar's: data/npcs/the-altar). Its body is still there, and still hit. */
    readonly unseen?: true;
    /** How it reacts to the items Link shows it. */
    readonly reacts?: readonly Reaction[];
    /** How it walks or runs in a campaign map (game/mods/campaign-npcs/src/walks.ts): from one place of its day to the next while Link
     *  is there, along its `walk` path, out of the map by its action's `out`. Without the gait's move, it is spawned at
     *  its next place instead. (In a game map the game walks it, by its own schedule.) */
    readonly moves?: {
        readonly walk?: Move;
        readonly run?: Move;
    };
};
/** Version 3 adds `takes`: a version-2 file is a `look` NPC, read as it is. Version 4 (2026-12-10) adds a taken
 *  character's `place` and `changes`: a version-3 file reads as it is. */
export declare const NPC: Versions<Npc>;
/** Whether a taken character's file gives it a day: without one its day is the game's own (`own`). */
export declare const ownDay: (npc: Npc) => boolean;
export declare function readNpcFile(file: string, value: Json): Npc;
export declare function readFlagsWith(read: (id: string) => boolean): void;
/** Whether an action holds now by its `while`. */
export declare const holdsNow: (a: {
    readonly while?: {
        readonly flag: string;
        readonly not?: true;
    };
}) => boolean;
/** What its day has it do at this hour: of the actions holding now (their `while`), the last started by then (the
 *  last of the day before the first); null when none holds (a day wholly under flags, none set as it wants): the NPC
 *  is nowhere then, until one holds. */
export declare function actionAt(npc: Npc, hour: number): Action | null;
/** The maps of its day, in the order first gone to. */
export declare const mapsOf: (npc: Npc) => string[];
