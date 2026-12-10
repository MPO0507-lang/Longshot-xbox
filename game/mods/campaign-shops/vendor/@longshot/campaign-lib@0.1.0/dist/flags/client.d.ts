/** The copy has the playthrough's flags (false for the first frames, and after a load until the submod says; with no
 *  flags mod in the game, true at once: the empty copy is all there is). */
export declare function flagsReady(): boolean;
/** A flag's value: the campaign's own by `:id`, else the game's by its name; 0 for one never set or not known. */
export declare function getFlag(name: string): number;
/** Whether the campaign's flags are kept at all: the flags mod is in this game. Without it every flag reads unset and
 *  `setFlag` refuses; a system asks this to say what it then does not keep. */
export declare function flagsKept(): boolean;
/** One of the campaign's own flags set (`:id`, to a whole number of 32 bits), kept when the game saves. False when
 *  there is no playthrough to keep it in (the title screen), its flags are not read yet, or no flags mod is in the game
 *  (said once in the log). A new game has no slot
 *  until its first save: its flags are the playthrough's all the same. A name or a value the flags submod does not
 *  keep throws here, as it is set (it would be refused there a frame later, and lost at the next load).
 *  This, not the flags submod's export `set`, is how a mod sets a flag: the export takes one on the title screen too
 *  (call it only after checking the game's mode yourself). */
export declare function setFlag(name: string, value: number): boolean;
/** One of the game's own flags written (its name, `Event.Something`: a switch 0 or 1, a counter, an enum's value hash),
 *  kept when the game saves, in the campaign's playthrough. The mod holds `state.write`, and writes only a flag a data
 *  file says it writes (each structure's `writesGameFlags`): a story flag can skip or replay the game's events. False
 *  when the game is not in play now (try again later), and when the game refuses it: a name it does not have, a flag
 *  it does not let a mod write, a value outside its range (said once in the log, by name). A campaign flag's name
 *  (`:id`) throws: that is `setFlag`'s. */
export declare function setGameFlag(name: string, value: number): boolean;
/** A flag set, either kind: the campaign's own (`:id`) by `setFlag`, the game's (its name) by `setGameFlag`. A caller
 *  that writes the game's checks first that its file says so. */
export declare const setAnyFlag: (name: string, value: number) => boolean;
/** Told each change of one flag, either kind, with its value now: the campaign's own (`:id`) as the flags submod keeps
 *  it (a set; not a load, which `flagsReady` and a read tell), the game's (its name) as the game's `flagChanged`
 *  sees it (once a frame; the first read tells nothing). A game name the game does not have, or a mod without
 *  `state.read`, is told nothing (said once in the log). `off()` stops it. */
export declare function watchFlag(name: string, listener: (value: number) => void): {
    off(): void;
};
