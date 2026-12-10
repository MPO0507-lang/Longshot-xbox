// The quests' catalog: the campaign's data/quests read through the data API, each step's NPC and items checked
// against the campaign's NPCs and items, and each carriable's route against what the runtime can play (handed by one
// step, brought to one, that one an NPC of the campaign's).

import files from "../data/files.ts";

import { At, type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import { wants } from "../data/siblings.ts";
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
      // (what a step asks of a sibling mod, refused by name when that mod is not in the game: a step done with a new
      // NPC of the campaign's (its "look": the NPCs mod makes them; a step done by itself, or with a character of the
      // game's taken (its npc.json's "takes"), which a reader hands here without the NPCs mod, needs none), a tier of
      // the campaign's it takes, asks for or gives (the items mod makes them; the game's own items and rupees need
      // none))
      if (s.npc !== null && !npcs.has(s.npc)) wants(at.field("npc"), MODS.npcs, `a step done with the NPC "${s.npc}" (a step with no npc, done by itself, or with a character of the game's taken, its npc.json's "takes", needs no NPCs mod)`);
      // (a campaign map is the maps mod's to make: with none in the game no one is ever in it, and the step asks)
      if (s.needs.map !== undefined && /^[a-z]/.test(s.needs.map)) wants(at.field("needs").field("map"), MODS.maps, `the campaign map "${s.needs.map}" reached (a map of the game's own, KakarikoVillage, needs no maps mod)`);
      for (const name of Object.keys(s.needs.items)) if (/^[a-z]/.test(name)) wants(at.field("needs").field("items").field(name), MODS.items, `the tier "${name}" (an item of the game's own, Item_Bottle, needs no items mod)`);
      s.gives.forEach((g, k) => {
        if (g.item && /^[a-z]/.test(g.item)) wants(at.field("gives").index(k).field("item"), MODS.items, `the tier "${g.item}" (a gift of the game's own, Item_Heart, or rupees, needs no items mod)`);
      });
      if (s.npc !== null && !npcs.has(s.npc)) at.field("npc").fail(`no NPC "${s.npc}" in data/npcs`);
      for (const name of [...Object.keys(s.needs.items), ...s.gives.flatMap((g) => (g.item ? [g.item] : []))])
        if (/^[a-z]/.test(name) && !tiers.has(name)) at.fail(`"${name}" is no tier of the campaign's items`);
      for (const c of [...s.hands, ...s.needs.brought]) if (known.carriables && !carriables.has(c)) at.fail(`"${c}" is no carriable of the campaign's (data/carriables)`);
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
