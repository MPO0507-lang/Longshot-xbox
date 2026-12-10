import { type Start } from "./start.js";
/** The campaign flag of the beginning: set once the playthrough is at the start's arrival. */
export declare const BEGUN = ":start.begun";
/** Whether the playthrough is past its beginning: taken to the start's arrival, its age and gifts given (or the start
 *  begins nothing of its own). A new game
 *  has no slot until it is first saved: the flag is the playthrough's all the same. False until the flags are read.
 *  With no flags mod in the game nothing keeps the beginning: what waits for it does not wait (true). */
export declare function begun(start: Start): boolean;
