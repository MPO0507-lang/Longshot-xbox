// The flags' rules, with no API in them (the tests call them directly): a flag is the campaign's own by `:id`, its value
// a whole number (0 when never set).

/** The flags of a playthrough: name (":id") to value. */
export type Flags = { readonly [name: string]: number };

/** A name the store keeps: ":" then a letter, then letters, digits, "_", "-" and ".", at most 64. */
export const isName = (name: string): boolean => /^:[A-Za-z][A-Za-z0-9_.-]{0,63}$/.test(name);

/** A value the store keeps: a whole number, 32 bits signed (the game's own counters' range). */
export const isValue = (v: number): boolean => Number.isInteger(v) && v >= -0x80000000 && v <= 0x7fffffff;

/** The flags read from the save's data, where each is kept by its id (no ":", as the campaign's root kept them
 *  before this mod): what is not a flags object is none; a stray entry is left out. */
export function flagsOf(v: unknown): Flags {
  if (v === null || typeof v !== "object" || Array.isArray(v)) return {};
  const out: { [name: string]: number } = {};
  for (const [k, x] of Object.entries(v as { [k: string]: unknown })) {
    const name = k.startsWith(":") ? k : `:${k}`;
    if (isName(name) && typeof x === "number" && isValue(x)) out[name] = x;
  }
  return out;
}

/** The flags as the save's data keeps them: by id, no ":". */
export function storedOf(flags: Flags): { [id: string]: number } {
  const out: { [id: string]: number } = {};
  for (const [name, v] of Object.entries(flags)) out[name.slice(1)] = v;
  return out;
}
