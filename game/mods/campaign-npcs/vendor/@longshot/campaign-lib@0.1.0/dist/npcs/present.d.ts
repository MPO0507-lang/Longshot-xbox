import { type Action, type Npc } from "./npc.js";
type V = {
    x: number;
    y: number;
    z: number;
};
/** An NPC in the map Link is in, its copy there in the game: its key in the actors' list, and its spot (in a campaign
 *  map, where its day puts it now; in a map of the game's, where its copy stands). */
export type Present = {
    readonly npc: Npc;
    readonly at: V;
    readonly key: string | null;
};
/** Where the NPC's day puts it now, when that is the campaign map Link is in: the place and its facing (a walk: its
 *  path's first point), its copy's id, the pose it holds there. Positions are the map's own, lifted and moved to its
 *  place among the maps it is joined to (the maps' places: `setPlaces` once they are read), its facing turned as the
 *  map is there (as declare.ts turns a scheduled copy's). */
export declare function spotNow(npc: Npc, hour: number, map: string | null): Spot | null;
/** Where an NPC's action puts it in Link's map: its place (a walk: its path's first point) and facing, its copy's id,
 *  the pose it holds there, and a walk's round (its points placed, closed or there and back). */
export type Spot = {
    at: V;
    yaw: number;
    copy: string;
    action: Action;
    pose?: string;
    rate?: number;
    expression?: string;
    round?: {
        points: V[];
        closed: boolean;
    };
    /** A path drawn in the map it walks along on its way here (the action's `by`), placed. */
    via?: V[];
};
/** How near its place an NPC's copy stands once it has got there (metres, in the ground's plane): farther, it is on
 *  its way (`goingNow`). */
export declare const ARRIVED = 0.5;
/** The action of its day the NPC is on its way to, by its id, in the campaign map Link is in: walking to its place
 *  (its copy not there yet), or walking its round (a `walk` path, with its look's move); null when it stands at its
 *  place, has no id there, or is not here. A dialog's `going` reads it (game/mods/campaign-dialogs/docs/dialog.md). */
export declare function goingNow(npc: Npc): string | null;
/** The NPCs in the map Link is in now, each whose copy the game lists there: in a campaign map, the copy the NPCs
 *  submod spawned or the game keeps by its schedule; in a map of the game's, the copy scheduled there, while the NPC's
 *  day has it in that map (an NPC stood in one of the game's maps talks, hosts and is found as in the campaign's own).
 *  Awake ones only: the game keeps a copy far from Link asleep, out of its list. */
export declare function presentNow(npcs: readonly Npc[]): Present[];
/** Whether the game's map (`state().map`: `KakarikoVillage_Child`) is the file a taken character is placed in: its
 *  map, of its age (a map with one file for both ages is named alone). */
export declare const takenIn: (npc: Npc, game: string | null) => boolean;
/** A taken character as the game lists it in the map Link is in: the actor of its file there, or of a variant that
 *  shares its schedule file (`sharingSchedule`: its day and talk are theirs too, the Kokiri keeper's `_ShortStock`);
 *  the nearest to Link when the map places more than one (the list names no placement), or null (another map, the
 *  other age, asleep far from Link, or gone by the game's own story). */
export declare function takenHere(npc: Npc): import("longshot").ActorInfo | null;
/** The NPC's copy in the map Link is in (a game map's, scheduled there, or a campaign map's, spawned), as listed this
 *  frame, or null: of its copies there (joined campaign maps are one game map), its action's map's first. */
export declare function copyHere(npc: Npc): import("longshot").ActorInfo | null;
/** Where the NPC is at this hour, by its day: the map and what it does there; `map` null when no action of its day
 *  holds (nowhere); null with no clock. */
export declare function whereNow(npc: Npc): {
    map: string | null;
    doing: string;
} | null;
export {};
