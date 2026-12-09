export declare const HUD_MOD: "system/campaign-hud";
/** The hud submod's export. */
export type HudLib = {
    show(id: string, text: string | null): Promise<void>;
};
/** How many frames a line is sent again while the HUD is not there (10 s). */
export declare const TRIES = 600;
/** The line `id` on the HUD now: `text`, or none (null). Called every frame is fine: only a change is sent. */
export declare function hudLine(id: string, text: string | null): void;
