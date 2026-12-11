type V = {
    readonly x: number;
    readonly z: number;
};
/** One of the map's placements, as `read.placements` gives it: its file's layer too (a schedule's placement, and the
 *  placement patch of `place` and `changes`, are of the static file). */
export type Placed = {
    readonly id: string;
    readonly actor: string;
    readonly layer?: "dynamic" | "static";
    readonly position: readonly [number, number, number];
};
/** The starting files and what to know of them, or why there are none. */
export type Taken = {
    readonly npc: object;
    readonly dialog: object;
    readonly notes: readonly string[];
} | {
    readonly why: string;
};
/** The map's name and the age its file is, from the game's map (`KakarikoVillage_Child`: KakarikoVillage, child); a
 *  map with one file for both ages is named alone, the age the one Link is. */
export declare function mapAndAge(map: string, age: "child" | "adult"): {
    map: string;
    age: "child" | "adult";
};
/** An NPC id made from the actor's name (`Npc_Hylia_012_Child`: `hylia-012-child`), 20 characters at most. */
export declare function idOf(actor: string): string;
/** The files that take the character `actor` standing at `at`, in the game's map `map` (`state().map`), Link being
 *  `age`: its placement, of the map's placements of that actor (`placed`, null: the game has no such map), the one
 *  nearest to where it stands of the map's static file (where a day, a place or a change can be given it); one of
 *  the dynamic file only when the static has none, said in the notes (its name can still be given). */
export declare function takeOne(actor: string, at: V, map: string, age: "child" | "adult", placed: readonly Placed[] | null): Taken;
export {};
