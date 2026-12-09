import { type Json, type Localized, type Versions } from "../data/read.js";
export type Vec3 = {
    readonly x: number;
    readonly y: number;
    readonly z: number;
};
/** One thing set out: the game's actor by its name, where it goes. */
export type Target = {
    readonly actor: string;
    readonly at: Vec3;
};
/** How the host sets the targets out (a dive's: Nessa throws the rupees into her pool): the camera on it all from `eye`
 *  to `look` (measured as the targets are), the host playing `play` (one of its graph's states), each target thrown
 *  from its hands `every` seconds, flying `flight` seconds to its place (to over it at the height `land`, the water's
 *  surface: the water stops it there and it sinks onto its place), the clock started once they have all sunk. */
export type Throw = {
    readonly eye: Vec3;
    readonly look: Vec3;
    readonly play?: string;
    readonly every: number;
    readonly flight: number;
    readonly land?: number;
};
/** What a win gives: an item (a campaign tier by its id or the game's item by its name) and/or rupees. */
export type Prize = {
    readonly item?: string;
    readonly count: number;
    readonly rupees: number;
};
export type Minigame = {
    readonly id: string;
    readonly name: Localized;
    readonly kind: "dive";
    /** Who runs it: an NPC of the campaign by its id, or the game's own actor by its name. */
    readonly host?: string;
    readonly map?: string;
    /** Rupees a round costs. */
    readonly fee: number;
    /** Seconds a round lasts (of play: a menu or a pause stops the clock). */
    readonly time: number;
    /** What `targets[].at` is measured from: the map's origin, or where Link stands as the round starts. */
    readonly origin: "map" | "player";
    readonly targets: readonly Target[];
    /** What each win gives, in order: the first win `prizes[0]`, the second `prizes[1]`; the last one for every win after. */
    readonly prizes: readonly Prize[];
    /** Flags that must be set for it to be played. */
    readonly requires: readonly string[];
    /** The host throws the targets out as a round starts (else they are set out at their places at once). */
    readonly throw?: Throw;
    /** The round's music, a file of its folder (`minigames/<id>/round.ogg` as read): it plays in the map's music's place
     *  from the clock's start to the round's end, as the game's own minigames play theirs. */
    readonly music?: string;
    /** The sound of a win, a file of its folder: played once as the round is won, as the game's own minigames do. */
    readonly win?: string;
    /** The sound of a loss (time out, Link gone): played once as the round is lost. */
    readonly lose?: string;
};
export declare const MINIGAME: Versions<Minigame>;
export declare function readMinigameFile(file: string, value: Json): Minigame;
