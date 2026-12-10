import type { Actor, Vec3 } from "longshot";
import type { Cinematic } from "./cinematic.js";
export type CinematicHooks = {
    /** Where the origin is in the game (metres) and which way it faces (degrees about y, 0 facing +z). */
    readonly origin: {
        readonly at: Vec3;
        readonly face: number;
    };
    /** A file of the cinematic's folder, as the playing mod reads it (`scenes/altar-kindled/strike.wav`). */
    readonly file: (name: string) => string;
    /** Link's actor, if the game lists him. */
    readonly link: () => Actor | undefined;
    /** An item's mesh (its file, as the playing mod reads it), for a prop. */
    readonly meshOf: (item: string) => string | undefined;
    /** A flag set by the timeline. */
    readonly setFlag: (name: string) => void;
    /** One of the campaign's NPCs where Link is, by its id: its actor and its key (the actors' list's), if it is there. A
     *  character of the game's own is found by the player itself (its actor's name, the nearest to the origin). */
    readonly npc?: (id: string) => {
        readonly actor: Actor;
        readonly key: string;
    } | undefined;
    /** An item's look on Link staged (hidden, its effects scaled over `over` seconds); given back at the end. */
    readonly stageLook?: (item: string, want: {
        hidden?: boolean;
        effects?: number;
        over?: number;
    }) => void;
    readonly log: (line: string) => void;
    /** Skipped: only what stays after it (Link's place, its flags, its looks given back), in its first frames. */
    readonly skip?: boolean;
};
export type Playing = {
    /** Plays `dt` seconds more; false once it is over (then stopped). */
    frame(dt: number): boolean;
    /** Stops it: the camera given back, everything it drew taken away, Link's body and the looks given back; before its
     *  end, its sounds still heard stopped too. */
    stop(): void;
    /** Skipped from here (the player's skip): the next frame ends it as it would have ended, its events not yet done
     *  (all but its sounds) done in their order. */
    skip(): void;
};
/** A cinematic started: the camera taken now; each `frame` plays on. A start that fails gives the camera back. */
/** How far from a cinematic's origin a character of the game's it names is looked for, in metres. */
export declare const NPC_NEAR = 60;
export declare function playCinematic(c: Cinematic, hooks: CinematicHooks): Playing;
