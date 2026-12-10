import type { At } from "./read.js";
/** A sibling's short name, as the log and a refusal say it (`shops` of `<owner>/<campaign>.shops`); a mod that is
 *  none of the systems: its id. */
export declare function nameOf(id: string): string;
/** For a test that reads data with no game started (a reader's own test: Longshot's `hasMod` answers for a started
 *  game): these siblings are taken as there, `"all"` every one; `null` asks the game again. Never called by a mod. */
export declare function assumeSiblings(ids: readonly string[] | "all" | null): void;
/** Whether a mod is in this game (it loads in this run), asked without a word in the log. */
export declare function inGame(id: string): boolean;
/** Whether sibling `id` is in this game, asked before `feature` reaches it. When it is not, said once in the log
 *  ("shops is not here: laying a shelf is off") and false: the caller leaves the feature out. */
export declare function there(id: string, feature: string): boolean;
/** A data file asks, at `at`, for something of sibling `id` (`what`: "a keeper's sale", "the tier \"ember-blade-1\""):
 *  with the sibling in the game nothing happens; without it the file is refused, naming the field and the mod to add
 *  ("data/npcs/smith/npc.json at sells: asks for a keeper's sale: the shops mod (<id>) is not in this game"). */
export declare function wants(at: At, id: string, what: string): void;
/** `wants`' message, for a reader that fails its own way. */
export declare const missing: (id: string, what: string) => string;
