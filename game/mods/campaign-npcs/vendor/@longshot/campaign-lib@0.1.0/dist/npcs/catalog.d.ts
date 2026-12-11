import { At } from "../data/read.js";
import { type Npc } from "./npc.js";
import { type Seek } from "../minigames/seek.js";
/** The folder of the campaign's NPCs, in its data folder (`dataDir(NPCS)` reads it). */
export declare const NPCS = "npcs";
/** What the NPCs are checked against: a talk's shop and minigame (each checked when given: the NPCs submod has not the
 *  minigames, the campaign checks them), the seeks they hide in. */
/** The id of a hider's actions at its seek's spots (all of them). */
export declare const HIDE = "hide";
type Known = {
    readonly shops?: readonly {
        id: string;
        way?: string;
    }[];
    readonly minigames?: readonly {
        id: string;
    }[];
    readonly seeks?: readonly Seek[];
};
export declare function readNpcs(known: Known, read?: (file: string) => string): Npc[];
/** The same, spread over frames (`tick` awaited between files: the runtime's start, a few ms a frame at most). */
export declare function readNpcsSpread(known: Known, read: (file: string) => string, tick: () => Promise<void>): Promise<Npc[]>;
/** The characters of the game's the campaign takes (npc/3 `takes`), read alone: what a mod that talks through them
 *  reads when the NPCs mod is not in the game (the dialogs: a taken character's talk is a patch of its schedule, which
 *  no NPCs mod makes). The new characters (`look`) are left out unread: they are the NPCs mod's. Checked as
 *  `readNpcs` checks them (one NPC a schedule file, what each asks of the siblings, and a talk's shop and minigame
 *  against `known`'s, when given: the dialogs mod gives its). */
export declare function readTakenNpcs(read?: (file: string) => string, known?: Known): Npc[];
/** The same, spread over frames (`tick` awaited between files). */
export declare function readTakenNpcsSpread(read: (file: string) => string, tick: () => Promise<void>, known?: Known): Promise<Npc[]>;
/** A hider's day with its seek's spots: one action a spot (at the day's start, the last of the day: it wins over its
 *  own place while held), each held while its spot's flag is set (the seek's runtime sets the one picked for it). */
export declare function hiding(npc: Npc, seeks: readonly Seek[], at: At): Npc;
/** Each seek's hiders are NPCs that hide in it. */
export declare function checkSeeks(seeks: readonly Seek[], npcs: readonly Npc[]): void;
/** What an NPC asks of the sibling mods, each refused by name when that mod is not in the game (../data/siblings.ts),
 *  whoever reads the NPCs: a place of its day in one of the campaign's maps (the maps mod makes them; a day in the
 *  game's own maps needs no mod), a talk that sells (the shops mod) or starts a round (the minigames mod), a reaction
 *  to an item shown (the items mod tells the show) or to a carriable brought (the quests mod tells it: either will do). */
export declare function asks(npc: Npc, at: At): void;
/** The characters the game placed, one NPC each: the game's schedule and talk are its schedule file's (every placement
 *  of the actor, and every variant actor that shares the file: names.ts `SHARED_SCHEDULES`), so a second NPC taking the
 *  same file is refused, naming the first. */
export declare function checkTakers(read: readonly {
    file: string;
    npc: Npc;
}[]): void;
/** Whether an NPC's copy in a campaign map is placed there with its day as the game's schedule (declare.ts), as in the
 *  game's own maps: every action of its day there is one a schedule says (a place gone to, its way, its animation; a
 *  path walked). Not when one is held by a flag (`while`: the story's states, a hider's spots, which content.schedule
 *  does not take yet), holds a pose or a face, leaves by a way out or walks a path on its way: the runtime spawns that
 *  NPC there by the hour (present.ts). */
export declare function scheduledIn(npc: Npc, map: string): boolean;
/** Each visible NPC the runtime moves (between places in a campaign map, or from one campaign map to another) has its
 *  look's move for each way it goes: an NPC always walks, never jumps to its next place nor is made again there (the
 *  user's rule, 2026-12-08): in a map it walks to its next place, between maps it walks out by its way toward the
 *  other and in from the way it came. A look without a walk is given one: another look that has it. */
export declare function checkMoves(npcs: readonly Npc[]): void;
/** The NPC's copy in each map of its day, by the map: the content's actor id (`Smith0`: names.ts names it in the game
 *  and for another mod). One copy a map, as the game's schedule is an actor's in one map. */
export declare function copies(npc: Npc): Map<string, string>;
export {};
