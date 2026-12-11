import { type Kept, type Presence } from "./presence.js";
/** Whether a flag is set now: null while it is a campaign flag and the playthrough's flags are not read yet. */
export declare function flagSet(name: string): boolean | null;
/** Whether a placement is there by its presence now (null: not known yet). */
export declare function presentBy(p: Presence): boolean | null;
/** Keeps `kept` there only while each says so (above). `who` names the mod in its log lines. The mod listens to the
 *  map loads, holds `state.write` (the loading screen), `actors.read`, `actors.remove` and `content.read`. */
export declare function keepPresence(who: string, kept: readonly Kept[]): void;
