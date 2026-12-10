/** The copy has the playthrough's flags (false for the first frames, and after a load until the submod says). */
export declare function flagsReady(): boolean;
/** A flag's value: the campaign's own by `:id`, else the game's by its name; 0 for one never set or not known. */
export declare function getFlag(name: string): number;
/** One of the campaign's own flags set (`:id`, to a whole number of 32 bits), kept when the game saves. False when
 *  there is no playthrough to keep it in (the title screen), or its flags are not read yet. A new game has no slot
 *  until its first save: its flags are the playthrough's all the same. A name or a value the flags submod does not
 *  keep throws here, as it is set (it would be refused there a frame later, and lost at the next load).
 *  This, not the flags submod's export `set`, is how a mod sets a flag: the export takes one on the title screen too
 *  (call it only after checking the game's mode yourself). */
export declare function setFlag(name: string, value: number): boolean;
