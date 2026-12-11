export declare const HUD_MOD: "system/campaign-hud";
/** The hud submod's export. */
export type HudLib = {
    show(id: string, text: string | null): Promise<void>;
};
/** How many frames a line is sent again while the HUD is not there (10 s). */
export declare const TRIES = 600;
/** A mod's lines and their way to a HUD: `hud` the HUD's exports (null while it is not there), `next` the next frame,
 *  `on` whether the game has a HUD at all. `hudLine` is the one over the hud submod; a test makes its own. */
export type LineSender = {
    /** The line `id` now: `text`, or none (null). Only a change is sent. */
    line(id: string, text: string | null): void;
    /** The HUD did not answer through a whole run of tries: taken as not there, until it answers. */
    readonly absent: boolean;
    /** Done when no sending is under way. */
    settled(): Promise<void>;
};
export declare function lineSender(hud: () => Promise<HudLib | null>, next: () => Promise<void>, on: () => boolean): LineSender;
/** The line `id` on the HUD now: `text`, or none (null). Called every frame is fine: only a change is sent. */
export declare function hudLine(id: string, text: string | null): void;
