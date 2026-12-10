import { type Json, type Localized, type Versions } from "../data/read.js";
export type CreditsPage = {
    /** The page's heading ("Made by"). */
    readonly title: Localized;
    /** Its lines, one under the other (names, or a word of thanks). */
    readonly lines: readonly Localized[];
};
/** The credits' colours: a page's heading, its lines, the box behind them. */
/** A colour as the file writes it. */
export type Colour = `#${string}`;
export type CreditsStyle = {
    readonly title: Colour;
    readonly line: Colour;
    readonly box: Colour;
};
/** The colours of credits that name none. */
export declare const STYLE: CreditsStyle;
export type Finale = {
    readonly id: string;
    /** The flag the credits wait for, by its full name: the campaign's (`:AltarKindled`), set by its story at its end, or
     *  one of the game's own (`Event.Something`), only read: nothing of the game's is written. */
    readonly when: string;
    readonly credits: {
        /** Seconds after `when` is set it starts, and each page's seconds. */
        readonly after: number;
        readonly page: number;
        /** Set once they have rolled to their end: they roll once. A campaign flag (`:id`). */
        readonly seen: string;
        readonly pages: readonly CreditsPage[];
        readonly style: CreditsStyle;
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
