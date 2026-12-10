import type { Vec3 } from "./map.js";
import type { CampaignMap } from "./read.js";
/** The game's chests: their actors' names (Obj_TBox_A_01, the lens chest Obj_TBox_GlassTruth_A_01, ...). */
export declare const CHEST: RegExp;
/** A chest of a campaign map kept opened: its map, its index in the layout's actors, its game actor, where it stands
 *  in its map (the layout's, not yet moved to its place), the campaign flag set once it is opened, the id of the opened
 *  copy of its actor, and whether it is there by a flag of its own (`presence`: then the runtime takes it away). */
export type Chest = {
    readonly map: string;
    readonly index: number;
    readonly actor: string;
    readonly position: Vec3;
    readonly flag: string;
    readonly opened: string;
    readonly own: boolean;
};
/** A chest's flag: `Opened` and 8 hex digits of its map and its place (to the centimetre), so a chest keeps its flag
 *  while other actors are added to its map or taken out; moved, it is a new chest. */
export declare const chestFlag: (map: string, at: Vec3) => string;
/** The chest actors used, each once, in the maps' order. */
export declare function chestKinds(maps: readonly CampaignMap[]): string[];
/** Every chest of the maps with a saved done flag (`flag`): the ones kept opened. */
export declare function chestsOf(maps: readonly CampaignMap[]): Chest[];
/** The game name of a content actor of the maps submod copied from `from`: its kind's prefix (`Obj`), the submod's
 *  word, its id (content.actor's naming: `Obj_M2af290fe_OpenedChest1`). */
export declare const openedGameName: (from: string, id: string) => string;
/** The opened copy's change: the chest's blackboard `IsOpened` (the first of its bool table's, the game's
 *  TreasureBox table that Obj_TBox_A_01's and the lens chest's inherit) starting true. */
export declare const OPENED_COMPONENTS: {
    readonly Blackboard: {
        readonly "BlackboardParamTables/0/BlackboardParamBoolArray/0/InitVal": true;
    };
};
