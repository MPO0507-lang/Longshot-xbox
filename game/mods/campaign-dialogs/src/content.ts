// The dialogs' content module: the campaign's dialogs read (each checked against its NPC and the quests' steps it
// names) and each NPC's talk made an event flow of this mod's (declare.ts), with a keeper's sale in it (sale.ts), a
// minigame host's fee checked at a yes, a round's prize given in its host's talk as it is won (`when.won`), and a
// quest's step in the game's quest log moved on by its talk.

import { has } from "longshot";
import { changeActor, flag } from "longshot/content";
import * as log from "longshot/log";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame, there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readItems, tierGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readMinigames } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import { readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { readNpcs, readTakenNpcs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { sharingSchedule, showParams } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { challengeName, challengeValue, logged } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import { readShops, saleOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { readDialogs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import { names, underReads } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { BODY_TURN, type LogStep, declareDialogs } from "./declare.ts";
import { lostWithTalk } from "./game-talks.ts";

anchoredAtData();
// (each sibling is optional: what is off without it is said once here, its data is not read, and a dialog or an NPC
// that asks for it is refused by name as it is read)
const items = there(MODS.items, "a talk that gives, or asks for, an item of the campaign's") ? readItems() : [];
// (the items are made by the items submod: their game names, as it makes them)
const made: { readonly [tier: string]: string } = Object.fromEntries(
  items.flatMap((it) => it.tiers.map((t) => [t.id, tierGameName(it, t)] as const)),
);
const shops = there(MODS.shops, "a keeper's sale in its talk") ? readShops(items) : [];
const minigames = there(MODS.minigames, "a round started from a talk, a prize told in one") ? readMinigames(items) : [];
// (without the NPCs mod, the characters of the game's taken (`takes`) still talk: their talk is a patch of their
// schedule file, below; the new characters (`look`) are the NPCs mod's to make)
const npcs = there(MODS.npcs, "the new characters' talks (a character of the game's taken talks all the same)")
  ? readNpcs({ shops, minigames, seeks: inGame(MODS.minigames) ? readSeeks() : [] })
  : readTakenNpcs(undefined, { shops, minigames });
const quests = there(MODS.quests, "a quest's step done in a talk") ? readQuests({ items, npcs }) : [];
// (the maps mod lays the campaign's own maps, where its NPCs talk: the entry asks it where they lie; without it the
// talks are in the game's own maps, said here once like the other siblings)
there(MODS.maps, "talks in the campaign's own maps (where the maps mod laid them)");
const dialogs = readDialogs({ npcs, quests, items });
// (a question's yes checks Link has the fee of its NPC's minigame)
const fees = Object.fromEntries(
  npcs.flatMap((n) => {
    const g = n.talk?.minigame ? minigames.find((m) => m.id === n.talk!.minigame) : undefined;
    return g ? [[n.id, g.fee] as const] : [];
  }),
);
// (a quest's step in the game's quest log, the quests submod's challenge: its talk moves it on)
const logSteps = new Map<string, LogStep>(
  quests
    .filter(logged)
    .flatMap((q) =>
      q.steps.map(
        (s, i) => [`${q.id}/${s.id}`, { challenge: challengeName(q), step: challengeValue(q, i + 1) }] as const,
      ),
    ),
);
// (a keeper sells in its talk, the game's way: sale.ts; the shops submod gives what was bought)
const sales = Object.fromEntries(
  npcs.flatMap((n) => {
    const s = n.talk?.shop ? shops.findIndex((x) => x.id === n.talk!.shop) : -1;
    return s >= 0 ? [[n.id, saleOf(items, shops, s)] as const] : [];
  }),
);
// (a minigame's prizes, which its host's talk gives as a round is won: each `when.won` trigger's prize checked there)
const prizes = Object.fromEntries(minigames.map((g) => [g.id, g.prizes] as const));
for (const d of dialogs) {
  for (const t of d.triggers) {
    if (t.when.won === undefined || t.when.prize === undefined) continue;
    const n = prizes[t.when.won]?.length ?? 0;
    if (t.when.prize > n)
      throw new Error(
        `data/npcs/${d.npc}/dialog.json: ${t.id}'s when.prize ${t.when.prize}: "${t.when.won}" has ${n} prize${n === 1 ? "" : "s"}`,
      );
  }
}
// (a character of the game's taken: its talk turns it to Link first unless its dialog says not)
const taken = new Map(npcs.flatMap((n) => (n.takes ? [[n.id, n.takes.actor] as const] : [])));
const turning = new Set(dialogs.filter((d) => taken.has(d.npc) && d.turn !== false).map((d) => d.npc));
// (its whole body, where this Longshot's flow patches take the game's vectors; else its head and shoulders, said once)
const body = has(BODY_TURN);
if (turning.size && !body)
  log.warn(
    `dialogs: this Longshot turns a taken character's head to Link, not its body (no ${BODY_TURN}): ${[...turning].join(", ")}`,
  );
const talks = declareDialogs(
  dialogs,
  fees,
  (step) => logSteps.get(step),
  sales,
  (item) => made[item] ?? item,
  prizes,
  turning,
  body,
);
// (and its talk given it where the game placed it: the row in place of its own talk in its schedule file, every
// state of the story's that has one; the actors sharing that file get it too, said here. A dialog that answers an item
// shown (`when.shown`) gives it its show as well: its ShowItemReplaceEventParam in place of its own, every one of it,
// everywhere; a dialog with no `when.shown` leaves the game's show as it is. A dialog said under a flag (`while`): the
// talk given it only while the flag is set, its own whole game talk (a keeper's shop) while it is clear: Longshot's
// changeActor `when`, the campaign's flag stood for by a content flag of this mod's kept equal to it in play, main.tsx)
let bound = 0;
for (const [i, d] of dialogs.entries()) {
  const actor = taken.get(d.npc);
  if (actor === undefined || talks[d.npc] === undefined) continue;
  if (!has("content.changeActor.talk")) {
    log.warn(
      `dialogs: this Longshot cannot give a character of the game's a talk (no content.changeActor.talk): ${d.npc}'s dialog (${actor}) is not said`,
    );
    continue;
  }
  if (d.while !== undefined && !has("content.changeActor.when")) {
    log.warn(
      `dialogs: this Longshot cannot give a talk under a flag (no content.changeActor.when): ${d.npc}'s dialog (${actor}) is not said, its game talk kept`,
    );
    continue;
  }
  if (d.while?.startsWith(":")) flag({ id: names.under(i), kind: "bool" });
  const shows = d.triggers.some((t) => t.when.shown !== undefined);
  // (`when`: a field of the Longshot that has the feature; its types may be an older one's)
  const def = {
    actor,
    talk: talks[d.npc],
    ...(d.while !== undefined ? { when: underReads(d, i) } : {}),
    ...(shows ? { gameParams: showParams(d.npc) } : {}),
  };
  changeActor(def as Parameters<typeof changeActor>[0]);
  if (d.while !== undefined)
    log.info(`dialogs: ${d.npc}'s dialog is said while ${d.while} is set; ${actor}'s own game talk while it is clear`);
  if (shows)
    log.info(
      `dialogs: ${d.npc} answers ${d.triggers.find((t) => t.when.shown !== undefined)!.when.shown} shown in place of ${actor}'s own show`,
    );
  bound++;
  const others = sharingSchedule(actor).slice(1);
  if (others.length)
    log.info(`dialogs: ${d.npc}'s talk is ${others.join(", ")}'s too (${actor}'s schedule file is theirs)`);
  // (a character whose game talk is more than words, a shop keeper, or one sharing its schedule file: what that talk
  // started is lost with it, said; under a flag it is kept while the flag is clear, nothing lost for good)
  if (d.while !== undefined) continue;
  for (const a of [actor, ...others]) {
    const lost = lostWithTalk(d.npc, a);
    if (lost) log.warn(lost);
  }
}
log.info(
  `dialogs: ${dialogs.length} dialogs read; ${Object.keys(talks).length} NPCs' talks made${bound ? `, ${bound} of the game's characters given theirs` : ""}`,
);
