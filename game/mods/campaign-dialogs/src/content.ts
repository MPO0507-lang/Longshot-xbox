// The dialogs' content module: the campaign's dialogs read (each checked against its NPC and the quests' steps it
// names) and each NPC's talk made an event flow of this mod's (declare.ts), with a keeper's sale in it (sale.ts), a
// minigame host's fee checked at a yes, a round's prize given in its host's talk as it is won (`when.won`), and a
// quest's step in the game's quest log moved on by its talk.

import * as log from "longshot/log";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame, there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readItems, tierGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readMinigames } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import { readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { readNpcs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { challengeName, challengeValue, logged } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import { readShops, saleOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { readDialogs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import { type LogStep, declareDialogs } from "./declare.ts";

anchoredAtData();
// (each sibling is optional: what is off without it is said once here, its data is not read, and a dialog or an NPC
// that asks for it is refused by name as it is read)
const items = there(MODS.items, "a talk that gives, or asks for, an item of the campaign's") ? readItems() : [];
// (the items are made by the items submod: their game names, as it makes them)
const made: { readonly [tier: string]: string } = Object.fromEntries(items.flatMap((it) => it.tiers.map((t) => [t.id, tierGameName(it, t)] as const)));
const shops = there(MODS.shops, "a keeper's sale in its talk") ? readShops(items) : [];
const minigames = there(MODS.minigames, "a round started from a talk, a prize told in one") ? readMinigames(items) : [];
const npcs = there(MODS.npcs, "the talks (each is an NPC's of the campaign's)") ? readNpcs({ shops, minigames, seeks: inGame(MODS.minigames) ? readSeeks() : [] }) : [];
const quests = there(MODS.quests, "a quest's step done in a talk") ? readQuests({ items, npcs }) : [];
const dialogs = readDialogs({ npcs, quests, items });
// (a question's yes checks Link has the fee of its NPC's minigame)
const fees = Object.fromEntries(npcs.flatMap((n) => {
  const g = n.talk?.minigame ? minigames.find((m) => m.id === n.talk!.minigame) : undefined;
  return g ? [[n.id, g.fee] as const] : [];
}));
// (a quest's step in the game's quest log, the quests submod's challenge: its talk moves it on)
const logSteps = new Map<string, LogStep>(quests.filter(logged).flatMap((q) =>
  q.steps.map((s, i) => [`${q.id}/${s.id}`, { challenge: challengeName(q), step: challengeValue(q, i + 1) }] as const)));
// (a keeper sells in its talk, the game's way: sale.ts; the shops submod gives what was bought)
const sales = Object.fromEntries(npcs.flatMap((n) => {
  const s = n.talk?.shop ? shops.findIndex((x) => x.id === n.talk!.shop) : -1;
  return s >= 0 ? [[n.id, saleOf(items, shops, s)] as const] : [];
}));
// (a minigame's prizes, which its host's talk gives as a round is won: each `when.won` trigger's prize checked there)
const prizes = Object.fromEntries(minigames.map((g) => [g.id, g.prizes] as const));
for (const d of dialogs) {
  for (const t of d.triggers) {
    if (t.when.won === undefined || t.when.prize === undefined) continue;
    const n = prizes[t.when.won]?.length ?? 0;
    if (t.when.prize > n) throw new Error(`data/npcs/${d.npc}/dialog.json: ${t.id}'s when.prize ${t.when.prize}: "${t.when.won}" has ${n} prize${n === 1 ? "" : "s"}`);
  }
}
const talks = declareDialogs(dialogs, fees, (step) => logSteps.get(step), sales, (item) => made[item] ?? item, prizes);
log.info(`dialogs: ${dialogs.length} dialogs read; ${Object.keys(talks).length} NPCs' talks made`);
