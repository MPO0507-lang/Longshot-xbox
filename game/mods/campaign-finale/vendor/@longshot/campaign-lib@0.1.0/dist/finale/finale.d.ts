import { type Json, type Localized, type Versions } from "../data/read.js";
type Point = readonly [number, number, number];
export type CreditsPage = {
    /** The page's heading ("Made by"). */
    readonly title: Localized;
    /** Its lines, one under the other (names, or a word of thanks). */
    readonly lines: readonly Localized[];
};
export type Finale = {
    readonly id: string;
    /** The campaign map the altar stands in. */
    readonly map: string;
    readonly altar: {
        /** Its brazier, the map's own metres (as an NPC's go). */
        readonly at: Point;
        /** Set once its flame burns (the scene's shot sets it), and once the kindling is over (the scene's seen flag). */
        readonly lit: string;
        readonly kindled: string;
        /** What it is made of, the game's own by name: its brazier cold and lit, the grass round it, its stone's texture. */
        readonly look: {
            readonly cold: string;
            readonly lit: string;
            readonly grass: string;
            readonly stone: string;
        };
    };
    /** Its story, as a title screen tells it. */
    readonly lore: {
        readonly title: Localized;
        readonly text: Localized;
    };
    readonly credits: {
        /** Seconds after the kindling it starts, and each page's seconds. */
        readonly after: number;
        readonly page: number;
        /** Set once they have rolled to their end: they roll once. */
        readonly seen: string;
        readonly pages: readonly CreditsPage[];
    };
};
export declare const FINALE: Versions<Finale>;
export declare function readFinaleFile(file: string, value: Json): Finale;
/** The folder of the campaign's finale, in its data folder (`dataDir(FINALES)`: `data/finale` from the root). */
export declare const FINALES = "finale";
/** The campaign's finale (one at most: its ending), read and checked; null with none. */
export declare function readFinale(read?: (file: string) => string): Finale | null;
/** A text in `lang`, else English. */
export declare const said: (l: Localized, lang: string) => string;
/** The page shown `t` seconds into the credits, or null once they are over. */
export declare function pageAt(f: Finale, t: number): number | null;
export {};
