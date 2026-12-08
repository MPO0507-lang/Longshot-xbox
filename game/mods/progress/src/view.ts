// The Progress and Collectibles pages' rows, from the catalog and the values (longshot/progress-host): pure, so the tests
// check them with a catalog of their own. A row's key says what it changes: "g:<group>" a whole part of the story or
// a side quest, "f:<flag>" one flag (a switch, a count, a chapter's step, a chest's or a collectible's flag).

import type { ChecklistItem } from "longshot/ui/kit";
import type { ProgressHostArea, ProgressHostCatalog, ProgressHostGroup, ProgressHostValues } from "longshot/progress-host";

/** A text in the player's language (longshot/i18n's t). */
export type Tr = (text: string) => string;

/** A group's states, by the values' number: 0 not done, 1 part done, 2 done. */
export const STATES = ["Not done", "Part done", "Done"] as const;

/** The slots of system/menu the pages fill. */
export const SLOTS = { progress: "progress", collectibles: "collectibles" } as const;

/** A row's key: a whole group's, or a flag's. */
export const groupKey = (g: number) => `g:${g}`;
export const flagKey = (f: number) => `f:${f}`;

/** What a row's key changes. */
export function keyOf(key: string): { group: number } | { flag: number } | null {
  const n = Number(key.slice(2));
  if (!Number.isInteger(n) || n < 0)
    return null;
  return key.startsWith("g:") ? { group: n } : key.startsWith("f:") ? { flag: n } : null;
}

/** A flag's game name in words: its parts (by `_` and `.`) apart, each split where a capital starts a word
 *  (`ForestTemple_IsInBattle`: "Forest Temple · Is In Battle"). */
export function readable(name: string): string {
  const parts = name.split(/[._]+/).filter((p) => p.length > 0)
    .map((p) => p.replace(/([a-z0-9])([A-Z])/g, "$1 $2").replace(/([A-Z]+)([A-Z][a-z])/g, "$1 $2"));
  return parts.length ? parts.join(" · ") : name;
}

/** A named flag's row: its name in words, the game's own as its help. */
function namedRow(cat: ProgressHostCatalog, values: ProgressHostValues | null, f: number, tr: Tr): ChecklistItem {
  const name = cat.flags[f]!.name;
  return flagRow(cat, values, f, readable(name), tr, name);
}

/** A group's title: the game's own name of it in the player's language (a dungeon's), else its label translated. */
export const groupTitle = (g: ProgressHostGroup, tr: Tr) => g.name || tr(g.label);

/** A group's state as its title's value. */
export function stateText(state: number | undefined, tr: Tr): string {
  return state !== undefined && state >= 0 && state < STATES.length ? tr(STATES[state]!) : "";
}

/** The whole part done (true) or not done (false) for a pick of its row: Done or Not done as picked; Part done, which is
 *  never set, the other way from where it is (so stepping by one from either end reaches the other). */
export function wholePick(state: number, picked: number): boolean {
  if (picked === 2)
    return true;
  if (picked === 0)
    return false;
  return state !== 2;
}

/** The most UTF-8 bytes a pick's option may take (longshot/ui's options) and a row's label (its name). */
export const OPTION_BYTES = 128;
export const LABEL_BYTES = 256;

/** A text cut to at most `max` UTF-8 bytes, at a character, ending in "…" when cut (the quest log's sentences can be
 *  longer than a pick's option may be: the UI refuses the whole row then). */
export function fit(text: string, max: number): string {
  // (one pass: where the text stops fitting whole (`end`), and where a cut leaving room for the 3 bytes of "…" ends)
  let bytes = 0;
  let room = 0;
  let end = 0;
  for (const ch of text) {
    const c = ch.codePointAt(0)!;
    bytes += c < 0x80 ? 1 : c < 0x800 ? 2 : c < 0x10000 ? 3 : 4;
    if (bytes > max)
      return `${text.slice(0, room).trimEnd()}…`;
    end += ch.length;
    if (bytes <= max - 3)
      room = end;
  }
  return text;
}

/** A flag's row: a chapter's steps to pick from, a count, or a switch; not known (no save, or a placement the save has
 *  not met yet) it is shown off and cannot be changed. */
function flagRow(cat: ProgressHostCatalog, values: ProgressHostValues | null, f: number, label: string, tr: Tr,
  help?: string): ChecklistItem {
  const flag = cat.flags[f]!;
  label = fit(label, LABEL_BYTES);
  const v = values?.flags[f] ?? null;
  const unknown = v === null;
  const why = unknown ? tr("Not in this save yet: load a save, or visit its area first.") : undefined;
  if (flag.chapter !== undefined) {
    const ch = cat.chapters[flag.chapter]!;
    const step = Math.max(0, Math.min(ch.steps.length - 1, v ?? 0));
    const at = ch.steps[step];
    const option = (s: { done?: string; name: string }, i: number) => fit(`${i}. ${s.done || s.name}`, OPTION_BYTES);
    // (its help: the step it is at in full (an option may be cut), then what comes next)
    const said = [at?.done, at?.next].filter((x) => x).join(" ");
    return { key: flagKey(f), kind: "level", label, value: step, disabled: unknown,
      levels: ch.steps.map(option), help: why ?? (said || help) };
  }
  if (flag.kind === "int")
    return { key: flagKey(f), kind: "count", label, value: v ?? 0, min: 0, max: 999, disabled: unknown, help: why ?? help };
  return { key: flagKey(f), kind: "check", label, value: v === 1, disabled: unknown, help: why ?? help };
}

/** What a chest gives, in the player's language where the game names it. */
export function chestLabel(cat: ProgressHostCatalog, c: number, tr: Tr): string {
  const chest = cat.chests[c]!;
  const item = cat.items[chest.item] ?? (chest.item.replace(/^(TBox_|Item_)/, "").replace(/_/g, " ") || tr("Chest"));
  return `${tr("Chest")}: ${item}`;
}

/** A group's rows: the whole part (Not done, Part done, Done), each chapter's step, its switches and chests; then, in a
 *  section of their own, its other flags (where Link is in its maps, a room's switches, a fight), set only by hand. */
export function groupSections(cat: ProgressHostCatalog, values: ProgressHostValues | null, g: number, tr: Tr):
  { title?: string; id?: string; items: ChecklistItem[] }[] {
  const group = cat.groups[g]!;
  const state = values?.groups[g] ?? -1;
  const items: ChecklistItem[] = [{
    key: groupKey(g), kind: "level", label: tr("All of it"), value: Math.max(0, state), disabled: values === null,
    levels: STATES.map((s) => tr(s)),
    help: tr("Done: its chapters on to where it ends, its switches set, its chests that matter opened and what it gives given (the items while the Debug tools are on). Not done: back to before it."),
  }];
  for (const s of group.steps) {
    const ch = cat.chapters[s.chapter]!;
    items.push(flagRow(cat, values, ch.flag, ch.title || readable(cat.flags[ch.flag]!.name), tr));
  }
  for (const f of group.flags)
    items.push(namedRow(cat, values, f, tr));
  for (const c of [...group.chests, ...group.opens]) {
    const chest = cat.chests[c]!;
    items.push(flagRow(cat, values, chest.flag, chestLabel(cat, c, tr), tr,
      chest.matters ? tr("A chest the story needs: opened when the part is done.") : undefined));
  }
  const shown = group.shown.map((f) => namedRow(cat, values, f, tr));
  return [{ items }, { title: tr("Other flags"), id: `progress:shown:${group.key}`, items: shown }];
}

/** How many of each kind there are and how many are done: Gold Skulltulas, pieces of heart, chests. */
export function totals(cat: ProgressHostCatalog, values: ProgressHostValues | null) {
  const out = { skulltula: [0, 0], heart: [0, 0], chest: [0, 0] };
  const done = (f: number) => (values?.flags[f] ?? 0) === 1;
  for (const a of cat.areas) {
    for (const p of a.placed) {
      out[p.kind][1]!++;
      if (done(p.flag))
        out[p.kind][0]!++;
    }
    for (const c of a.chests) {
      out.chest[1]!++;
      if (done(cat.chests[c]!.flag))
        out.chest[0]!++;
    }
  }
  return out;
}

/** How many of an area's Gold Skulltulas, pieces of heart and chests are done, of how many: its title's value, counted
 *  without making its rows (they are made only while it is open). */
export function areaCount(cat: ProgressHostCatalog, values: ProgressHostValues | null, a: ProgressHostArea):
  [number, number] {
  const done = (f: number) => (values?.flags[f] ?? 0) === 1;
  let n = 0;
  for (const p of a.placed)
    n += done(p.flag) ? 1 : 0;
  for (const c of a.chests)
    n += done(cat.chests[c]!.flag) ? 1 : 0;
  return [n, a.placed.length + a.chests.length];
}

/** An area's rows: its Gold Skulltulas, its pieces of heart (each numbered, its map named where the area has several),
 *  its chests; and how many of them are done, for its title's value. */
export function areaRows(cat: ProgressHostCatalog, values: ProgressHostValues | null, a: ProgressHostArea, tr: Tr):
  { items: ChecklistItem[]; done: number } {
  const items: ChecklistItem[] = [];
  const maps = new Set(a.placed.map((p) => p.map)).size > 1;
  const n = { skulltula: 0, heart: 0 };
  for (const p of a.placed) {
    const what = p.kind === "skulltula" ? tr("Gold Skulltula") : tr("Piece of heart");
    const label = `${what} ${++n[p.kind]}${maps ? ` (${p.map})` : ""}`;
    items.push(flagRow(cat, values, p.flag, label, tr));
  }
  for (const c of a.chests)
    items.push(flagRow(cat, values, cat.chests[c]!.flag, chestLabel(cat, c, tr), tr));
  const done = items.filter((i) => i.kind === "check" && i.value).length;
  return { items, done };
}
