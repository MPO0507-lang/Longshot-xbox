// The HUD's lines, kept: each a mod's (the mod that called `show`), by that mod's own id for it, in the order they
// came. Two mods that both say a line "clock" each have theirs, and neither changes or takes away the other's. A mod
// that has stopped (turned off, stopped by its faults) can no longer take its lines away: they go at the next change.

/** At most this many lines at once (the corner's height), each at most this long (one line, never wrapped). */
export const MOST_LINES = 8;
export const LONGEST = 80;

export type Line = { readonly key: string; readonly mod: string; readonly text: string };

/** By mod and id, in the order they came. */
const lines = new Map<string, Line>();

/** A line's text as it is drawn: one line (its line breaks spaces), cut at LONGEST; null for none. */
export function lineText(text: unknown): string | null {
  if (text === null || text === undefined) return null;
  const t = String(text)
    .replace(/\s*[\r\n]+\s*/g, " ")
    .trim();
  if (t === "") return null;
  return t.length > LONGEST ? `${t.slice(0, LONGEST - 1)}…` : t;
}

/** The lines now, in the order they came. */
export const linesNow = (): Line[] => [...lines.values()];

/** `mod`'s line `id` set to `text` (null, or no text: taken away), and the lines of the mods no longer running
 *  (`running`) taken away. Answers "changed" when what is drawn changed, "same" when not, and "full" for a new line
 *  past MOST_LINES (not shown). */
export function setLine(
  mod: string,
  id: string,
  text: unknown,
  running: (mod: string) => boolean = () => true,
): "changed" | "same" | "full" {
  let changed = false;
  for (const [key, line] of lines) {
    if (line.mod === "" || running(line.mod)) continue;
    lines.delete(key);
    changed = true;
  }
  const key = `${mod}\n${String(id)}`;
  const want = lineText(text);
  if (want === null) return lines.delete(key) || changed ? "changed" : "same";
  if (lines.get(key)?.text === want) return changed ? "changed" : "same";
  if (!lines.has(key) && lines.size >= MOST_LINES) return "full";
  lines.set(key, { key, mod, text: want });
  return "changed";
}

/** Every line taken away (the tests'). */
export const clearLines = (): void => lines.clear();
