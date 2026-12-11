// The game's characters whose own talk is more than words (a shop keeper's opens his shop), from the data list beside
// this file (game-talks.json): a dialog of ours replaces such a character's whole talk event, so what that talk
// started is gone while the campaign is played. Not refused: the mapmaker may mean it (a keeper who says other words
// for a while); said in the log, naming the character and what is lost, and how to keep it: the dialog said under a
// flag (`while`), the game's talk answering while the flag is clear.

import list from "./game-talks.json" with { type: "json" };

/** What a character's game talk does beside its words: what it is (`a shop keeper`) and what a talk of ours loses. */
export type GameTalk = { readonly is: string; readonly loses: string };

/** A game name's pattern (`*` any letters and digits, the rest as written) as a regular expression. */
const pattern = (p: string): string =>
  p
    .split("*")
    .map((x) => x.replace(/[.+?^${}()|[\]\\]/g, "\\$&"))
    .join("[A-Za-z0-9_]*");

/** The list's entries, each one's `actors` patterns one regular expression. */
const RULES = (
  list as {
    readonly talks: readonly { readonly actors: readonly string[]; readonly is: string; readonly loses: string }[];
  }
).talks.map((t) => ({
  re: new RegExp(`^(?:${t.actors.map(pattern).join("|")})$`),
  is: t.is,
  loses: t.loses,
}));

/** The game actor's talk beyond words, or null when the list knows none (its talk is taken as words alone). */
export function moreThanWords(actor: string): GameTalk | null {
  const r = RULES.find((x) => x.re.test(actor));
  return r ? { is: r.is, loses: r.loses } : null;
}

/** The warning said at the start for a taken character `npc` (the game's `actor`) given a talk of ours, or null. Not
 *  said for a dialog under a flag (`while`): the game's talk is kept while the flag is clear. */
export function lostWithTalk(npc: string, actor: string): string | null {
  const t = moreThanWords(actor);
  if (!t) return null;
  // (the game's log keeps a line's first 255 characters: short words, the names in full)
  return `dialogs: ${npc} (${actor}) is ${t.is}: our dialog replaces its whole game talk, so ${t.loses} is lost while the campaign is played; to keep it, say the dialog under a flag ("while")`;
}
