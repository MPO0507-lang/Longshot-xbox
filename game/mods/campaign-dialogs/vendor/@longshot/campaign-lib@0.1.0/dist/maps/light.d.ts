import { type At, type Json } from "../data/read.js";
/** A light as gfx.world.setLight takes it. */
export type Light = {
    readonly elevation: number;
    readonly azimuth: number;
    readonly color: string;
    readonly strength: number;
    readonly ambient: string;
    readonly ambientStrength: number;
};
/** A key of a map's light: the light at its hour. */
export type LightKey = Light & {
    readonly hour: number;
};
/** A lamp of a map (a Point light of its Blender scene: game/mods/campaign-maps/tools/export_map.py): where in the scene (the game's axes), its
 *  colour, its strength at 1 m and the metres it reaches; lit only while its campaign flag says so, with `presence`. */
export type Lamp = {
    readonly name: string;
    readonly position: readonly [number, number, number];
    readonly color: string;
    readonly strength: number;
    readonly range: number;
    readonly presence?: {
        readonly flag: string;
        readonly not?: true;
        readonly game?: true;
    };
    /** Lit only from the first hour to the second by the game's clock (across midnight when the first is later: a
     *  lantern's `[18, 6]`, lit at dusk, out in the morning); left out, at every hour. */
    readonly hours?: readonly [number, number];
};
/** A lamp as gfx.world.setLamps takes it. */
export type LampAt = {
    readonly at: {
        x: number;
        y: number;
        z: number;
    };
    readonly color: string;
    readonly strength: number;
    readonly range: number;
};
/** How many lamps a mod lights at once (Longshot's setLamps: 8): the nearest to Link. */
export declare const LAMPS = 8;
/** The default's numbers (Longshot's: white from above a little to the side, 0.55 over a white ambient 0.45). */
export declare const DEFAULT_LIGHT: Light;
/** map.json's `light` read: 1 to 24 keys, by their hour (no two at the same hour). */
export declare function readLight(v: Json, at: At): readonly LightKey[];
/** A scene node's `lamp` read (its place the node's). */
export declare function readLamp(name: string, position: readonly [number, number, number], v: Json, at: At, presence?: Lamp["presence"]): Lamp;
/** Whether `hour` (0 to 24) is within `[from, to)`, across midnight when `from` is later. */
export declare function within(hours: readonly [number, number], hour: number): boolean;
/** Whether a lamp is lit at `hour` by its hours (no hours: lit at every hour; its presence is the runtime's). */
export declare const litAt: (lamp: Lamp, hour: number) => boolean;
/** The lamps lit now: those whose presence holds (`lit`), placed in the game (`place`), the `LAMPS` nearest `near`. */
export declare function lampsNear(lamps: readonly {
    lamp: Lamp;
    at: readonly [number, number, number];
}[], near: {
    x: number;
    y: number;
    z: number;
} | null, lit: (l: Lamp) => boolean): LampAt[];
/** The light at `hour` (0 to 24): its keys' around it mixed by the hour's share between them (round the clock: the
 *  last key's runs into the first's), rounded (a quarter degree, a hundredth) so the same light comes out the same. */
export declare function lightAt(keys: readonly LightKey[], hour: number): Light;
