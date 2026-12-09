import { type At, type Json } from "../data/read.js";
/** What a step gives: an item (`count`) or rupees. */
export type Gift = {
    readonly item?: string;
    readonly count: number;
    readonly rupees: number;
};
export declare function itemName(v: Json, at: At): string;
export declare function readGift(v: Json, at: At): Gift;
