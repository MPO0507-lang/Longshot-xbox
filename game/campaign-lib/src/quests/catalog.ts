// The quests' catalog: the campaign's data/quests read through the data API, each step's NPC and items checked
// against the campaign's NPCs and items, and each carriable's route against what the runtime can play (handed by one
// step, brought to one, that one an NPC of the campaign's).

import files from "../data/files.ts";

import { At, type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import type { Item } from "../items/item.ts";
import type { Npc } from "../npcs/npc.ts";
import type { Carriable } from "./carriable.ts";
import { type Quest, readQuestFile } from "./quest.ts";
import { MODS } from "../data/mods.ts";

/** The quests' folder of the campaign's data (`dataDir(QUESTS)`: `data/quests` from the campaign). */
export const QUESTS = "quests";
/** The quests submod's id (its export: nothing; its content: the quests' challenges in the game's quest log). */
export const QUESTS_MOD = MODS.quests;

/** The campaign's quests, read and checked. `read` and `list` are the campaign's files (a test hands its own). */
export function readQuests(
  known: { items: readonly Item[]; npcs: readonly Npc[]; carriables?: readonly Carriable[] },
  read: (file: string) => string = files.textSync,
  list: (dir: string) => readonly string[] = files.list,
): Quest[] {
  const tiers = new Set(known.items.flatMap((it) => it.tiers.map((t) => t.id)));
  const carriables = new Set((known.carriables ?? []).map((c) => c.id));
  const npcs = new Set(known.npcs.map((n) => n.id));
  const ids = new Map<string, string>();
  const out: Quest[] = [];
  /** The step that hands each carriable, and the one it is brought to: one of each (the runtime follows one route). */
  const handed = new Map<string, string>();
  const wanted = new Map<string, string>();
  for (const file of assetFiles(list, dataDir(QUESTS), "quest")) {
    const q = readQuestFile(file, parsed(file, read(file)));
    const other = ids.get(q.id);
    if (other) new At(file).field("id").fail(`the id "${q.id}" is ${other}'s too`);
    ids.set(q.id, file);
    q.steps.forEach((s, i) => {
      const at = new At(file).field("steps").index(i);
      if (s.npc !== null && /^[a-z]/.test(s.npc) && !npcs.has(s.npc)) at.field("npc").fail(`no NPC "${s.npc}" in data/npcs`);
      for (const name of [...Object.keys(s.needs.items), ...s.gives.flatMap((g) => (g.item ? [g.item] : []))])
        if (/^[a-z]/.test(name) && !tiers.has(name)) at.fail(`"${name}" is no tier of the campaign's items`);
      for (const c of [...s.hands, ...s.needs.brought]) if (known.carriables && !carriables.has(c)) at.fail(`"${c}" is no carriable of the campaign's (data/carriables)`);
      // (brought to an NPC the runtime finds in the map: one of the campaign's, not a character of the game's)
      if (s.needs.brought.length && (s.npc === null || !/^[a-z]/.test(s.npc))) at.field("needs").field("brought").fail(`is brought to an NPC of the campaign's (data/npcs): "${s.npc ?? ""}" is not one`);
      const here = `${q.id}/${s.id}`;
      for (const c of s.hands) {
        if (handed.has(c)) at.field("hands").fail(`"${c}" is handed by ${handed.get(c)} already: one step hands a carriable`);
        handed.set(c, here);
      }
      for (const c of s.needs.brought) {
        if (wanted.has(c)) at.field("needs").field("brought").fail(`"${c}" is brought to ${wanted.get(c)} already: one step wants a carriable`);
        wanted.set(c, here);
      }
    });
    out.push(q);
  }
  return out;
}

/** The campaign flag that keeps how many of a quest's steps are done. */
export const progressFlag = (q: Quest): string => `:quest.${q.id}`;
