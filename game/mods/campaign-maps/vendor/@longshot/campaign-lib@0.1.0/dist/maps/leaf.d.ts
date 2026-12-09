import type { CampaignMap } from "./read.js";
/** The flag (the maps submod's content flag) a grotto's way out reads: set while Link is in a map whose leaf rises into
 *  an exit. */
export declare const LEAF_LEAVES = "LeafLeaves";
/** Whether a map has a game bean leaf (`Obj_Plant_MagicBeanLeaf_*`) whose rail's last point (where it rises to) is in
 *  one of its exits' boxes. */
export declare function leafLeaves(m: CampaignMap): boolean;
