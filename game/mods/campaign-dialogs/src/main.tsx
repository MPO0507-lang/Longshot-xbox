// The dialogs' runtime: talking to the NPCs of the campaign's maps is the game's own talk (talk.ts: the trigger to say
// picked while Link stands by one, its lines' sounds); what a talk does once its last line closed (the
// quests' steps it said, through the quests' shared runtime; a trigger's count, gifts and flags; a round of its NPC's
// minigame after a yes), and the debug page "Dialogs" (debug.tsx: Talk to each NPC).

import { has } from "longshot";
import { t as text } from "longshot/i18n";
import { list as actorList } from "longshot/actors";
import { flags as gameFlags, state as gameState, playEvent, update } from "longshot/game";
import * as log from "longshot/log";
import { event, registry } from "longshot/mods";
import player from "longshot/player";
import { Scroll, Window, mount, useState } from "longshot/ui";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { reach } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/reach.js";
import { inGame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { flagsReady, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { useMapsLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import { ITEMS, isTierOf, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { addRupees, giveItem, holdsOrBetter } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/purse.js";
import {
  MINIGAMES,
  MINIGAMES_MOD,
  type MinigamesLib,
  type PrizeTeller,
  type PrizeWon,
  prizeFlag,
  readMinigames,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import { SEEKS, readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import {
  NPCS,
  checkSeeks,
  readNpcsSpread,
  readTakenNpcsSpread,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { type Npc, actionAt, readFlagsWith } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { talkRow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { goingNow, presentNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { speak } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/voice.js";
import { QUESTS, readQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";
import { stepsOf, talkForQuests } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/runtime.js";
import { SHOPS, readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { readDialogsSpread } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import type { Prize } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/minigame.js";
import {
  type Moment,
  type Trigger,
  names,
  pick,
  saidFlag,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { TalksPage } from "./debug.tsx";
import { startDialogs } from "./talk.ts";

anchoredAtData();
// (the start spread over frames: with every mod of the campaign starting at once, each step within the 5 ms a
// callback may run)
const read = await loadData([
  dataDir(ITEMS),
  dataDir(SHOPS),
  dataDir(MINIGAMES),
  dataDir(NPCS),
  dataDir(QUESTS),
  dataDir(SEEKS),
]);
await nextFrame();
// (each catalog read when its mod is in the game: the content module said what is off without it)
const items = inGame(MODS.items) ? readItems(read) : [];
// (where each NPC stands is in the maps as the maps submod laid them: set as this mod's places; asked once the maps
// submod has started too, after a frame of this one's)
const mapsLaid = inGame(MODS.maps)
  ? useMapsLaid("a talk in a map of the campaign's").then(
      (l) => void (l ?? log.warn("dialogs: the maps submod laid no map")),
      (e: unknown) => log.warn(`dialogs: the maps not read: ${String(e)}`),
    )
  : Promise.resolve();
await nextFrame();
const shops = inGame(MODS.shops) ? readShops(items, read) : [];
await nextFrame();
const minigames = inGame(MODS.minigames) ? readMinigames(items, read) : [];
const seeks = inGame(MODS.minigames) ? readSeeks(read) : [];
await nextFrame();
// (without the NPCs mod, the characters of the game's taken still talk: content.ts gave them their talk)
const npcs: Npc[] = inGame(MODS.npcs)
  ? await readNpcsSpread({ shops, minigames, seeks }, read, nextFrame)
  : await readTakenNpcsSpread(read, nextFrame, { shops, minigames });
if (inGame(MODS.npcs)) checkSeeks(seeks, npcs);
readFlagsWith((id) => getFlag(`:${id}`) !== 0);
await nextFrame();
const quests = inGame(MODS.quests) ? readQuests({ items, npcs }, read) : [];
await nextFrame();
const dialogs = await readDialogsSpread({ npcs, quests, items }, read, nextFrame);
await nextFrame();

const en = (t: string | { readonly [l: string]: string }): string => (typeof t === "string" ? t : t.en);

/** What a talk to the NPC knows: the steps of its own a talk would do now and the ones still waiting, the flags, the
 *  hour, what Link holds and wears. */
function momentOf(npc: Npc): Moment {
  const { ready, waiting } = stepsOf(items, quests, npc.id);
  // (a step done by itself is waited on by anyone's words: Nessa's prize while the quest waits for the pearl)
  const free = stepsOf(items, quests, null).waiting;
  const hour = gameState().timeOfDay ?? 12;
  return {
    done: ready,
    waiting: [...waiting, ...free],
    flag: (f) => getFlag(f) !== 0,
    count: getFlag,
    hour,
    at: actionAt(npc, hour)?.id ?? null,
    going: goingNow(npc),
    held: (item) => holdsOrBetter(items, item),
    wears: (item) => wornNow().some((file) => wornAs(file, item)),
  };
}

/** The actors standing at Link's feet: what he wears is one (a head armor's actor stands at his root, turned as he is;
 *  the items submod draws a campaign mask's look on his head from it). */
function wornNow(): string[] {
  const p = player.state()?.position;
  return p ? actorList({ near: { position: p, within: 0.3 }, limit: 16 }).map((a) => String(a.file)) : [];
}

/** Whether an actor's file is `item` worn: the game's armor by its name, a campaign tier by its id (the very item the
 *  items submod made of it, by its whole name: an actor of another mod's that only ends alike is not it). */
function wornAs(file: string, item: string): boolean {
  const of = items.find((it) => it.tiers.some((t) => t.id === item));
  return of ? of.tiers.some((t) => t.id === item && isTierOf(of, file, t)) : file === item;
}

/** What a talk that said `said` does: the quests' steps that are the NPC's (when it said one), each trigger's count
 *  (one of `uses`) and what it does (its gifts, its flags), then, after a yes to its question, a round of its NPC's
 *  minigame (a keeper's shop sells in the talk itself: sale.ts).
 *  `paid`: the talk was the game's, which gave its rupees and one of each item itself (declare.ts); the debug page's
 *  gives them here. */
function after(npc: Npc, said: readonly Trigger[], paid = false): void {
  const steps = said.flatMap((t) => (t.when.step !== undefined ? [t.when.step] : []));
  if (steps.length) talkForQuests(items, quests, npc.id, steps);
  const d = dialogs.find((x) => x.npc === npc.id);
  for (const t of said) {
    if (t.uses > 0 && d) setFlag(saidFlag(d, t), getFlag(saidFlag(d, t)) + 1);
    for (const g of t.does.gives) {
      // (the game's talk gave one of each item in its item-get scene: the rest of a count here)
      const given = paid && g.item ? 1 : 0;
      if (g.item && g.count > given) giveItem(items, g.item, g.count - given);
      if (g.rupees && !paid) addRupees(g.rupees);
    }
    for (const f of t.does.set) setFlag(f, 1);
    for (const f of t.does.clear) setFlag(f, 0);
    // (a round's prize its talk gave (`when.won`): no longer owed; the game's talk gave one of its item and its rupees.
    // Said from the debug page instead: the game's talk held for it (`callOver`) is let go, never played now)
    const prize = t.when.won !== undefined ? prizeOf(t) : undefined;
    if (t.when.won !== undefined) setFlag(prizeFlag(t.when.won), 0);
    if (t.when.won !== undefined && !paid) talks.letGo(npc.id);
    if (prize) {
      const given = paid && prize.item ? 1 : 0;
      if (prize.item && prize.count > given) giveItem(items, prize.item, prize.count - given);
      if (prize.rupees && !paid) addRupees(prize.rupees);
    }
  }
  // (a round of the NPC's minigame follows a yes to its question only, not a talk that asks nothing, as a gift's, nor
  // a question on a quest step: a sale, its step's needs its price)
  const t = npc.talk;
  const g = t?.minigame ? minigames.find((m) => m.id === t.minigame) : undefined;
  if (g && said.some((x) => x.ask && x.when.step === undefined)) {
    // (its host throws the targets out, when the minigame says so: the key of the host's actor where Link is, the
    // NPCs submod's copies)
    const host = presentNow(npcs).find((x) => x.npc.id === g.host)?.key ?? null;
    void reach<MinigamesLib>(MINIGAMES_MOD, "a round started from a talk")
      .then((lib) => lib?.startRound(g.id, host) ?? `${MINIGAMES_MOD} is not running`)
      .then(
        (why) => {
          if (why) log.warn(`${g.id}: ${why}`);
        },
        (e: unknown) => log.warn(`${g.id}: ${String(e)}`),
      );
  }
}

/** A talk from the debug page: what the game's talk would say, at once, and what it does; the words. */
function talk(npc: Npc): string {
  speak(npc);
  const d = dialogs.find((x) => x.npc === npc.id);
  const said = d ? pick(d, momentOf(npc)) : [];
  after(npc, said);
  return said.flatMap((t) => t.inquiries.map((q) => en(q.text))).join(" ") || text("nothingSaid");
}

/** An item shown from the debug page: what the NPC's show (the game's, Link holding it up before it) would say and do;
 *  the words. Only the item's own `when.shown` triggers, as the game plays the show only for the type it wants. */
function showTo(npc: Npc, item: string): string {
  const d = dialogs.find((x) => x.npc === npc.id);
  const said = d ? pick(d, momentOf(npc), true).filter((t) => t.when.shown === item) : [];
  after(npc, said);
  return said.flatMap((t) => t.inquiries.map((q) => en(q.text))).join(" ") || text("nothingSaid");
}

/** The items each NPC answers when shown (its dialog's `when.shown`). */
const shownTo = (npc: Npc): readonly string[] => [
  ...new Set(
    (dialogs.find((x) => x.npc === npc.id)?.triggers ?? []).flatMap((t) =>
      t.when.shown !== undefined ? [t.when.shown] : [],
    ),
  ),
];

// (talking to the NPCs of the campaign's own maps, in play: the game's own talk)
const talks = startDialogs(dialogs, npcs, {
  here: () => presentNow(npcs),
  moment: momentOf,
  after: (npc, said) => after(npc, said, true),
});

// (a taken character's dialog said under a campaign flag (`while`): the game's talk flow reads the game's flags alone, so
// this mod's own content flag stands for the campaign's (the content module's `names.under`), kept equal to it while in
// play; a game flag is read by the flow itself)
const unders = dialogs.flatMap((d, i) =>
  d.while?.startsWith(":") ? [{ campaign: d.while, own: `:${names.under(i)}` }] : [],
);
if (unders.length) {
  let look = 0;
  let warned = false;
  update.on((e) => {
    look -= e.dt;
    if (look > 0) return;
    look = 0.25;
    const st = gameState();
    if (st.mode !== "play" || st.loading || !flagsReady()) return;
    try {
      for (const x of unders) {
        const want = getFlag(x.campaign) !== 0 ? 1 : 0;
        if (Number(gameFlags.get(x.own)) !== want) gameFlags.set(x.own, want);
      }
    } catch (err) {
      if (!warned)
        log.warn(`dialogs: the flags the game's characters' dialogs are said under not kept: ${String(err)}`);
      warned = true;
    }
  });
}

/** The prize a `when.won` trigger's talk gives: its minigame's prize of that number. */
function prizeOf(t: Trigger): Prize | undefined {
  const g = minigames.find((m) => m.id === t.when.won);
  return g && t.when.prize !== undefined ? g.prizes[t.when.prize - 1] : undefined;
}

/** The trigger of a host's dialog that tells its minigame's prize `n`, and its host. */
function tellerOf(minigame: string, n: number): { npc: Npc; t: Trigger } | null {
  for (const d of dialogs) {
    const t = d.triggers.find((x) => x.when.won === minigame && x.when.prize === n);
    const npc = t && npcs.find((x) => x.id === d.npc);
    if (t && npc) return { npc, t };
  }
  return null;
}

// (a round won: the host speaks to Link at once, as the game's own minigame hosts do, its trigger for that prize said
// in its talk, the prize given in the game's item-get after its lines (declare.ts). The minigames submod hands the
// prize on only to a prize told here (its registry "tellers"); its talk is played with the host as the starter
// (`game.playEvent`). Not played (a game without it, the host not there, the game not taking it), the prize stays
// owed: the same trigger is said the next time Link talks to the host.)
// (no minigames mod in the game: no round, no prize to tell)
if (inGame(MINIGAMES_MOD))
  try {
    const tellers = registry<PrizeTeller>(`${MINIGAMES_MOD}:tellers`);
    for (const d of dialogs)
      for (const t of d.triggers)
        if (t.when.won !== undefined && t.when.prize !== undefined)
          tellers.add({ minigame: t.when.won, prize: t.when.prize });
  } catch (e) {
    // (the minigames submod not running: its rounds give their prizes themselves)
    log.warn(`dialogs: the minigames' prizes not told: ${String(e)}`);
  }
event<PrizeWon>(`${MINIGAMES_MOD}:won`).on(
  ({ minigame, prize }) =>
    void callOver(minigame, prize).catch((e: unknown) =>
      log.warn(`dialogs: ${minigame}'s prize ${prize}: ${String(e)}`),
    ),
);

async function callOver(minigame: string, n: number): Promise<void> {
  const teller = tellerOf(minigame, n);
  if (!teller) return;
  const { npc, t } = teller;
  if (!has("game.playEvent")) {
    log.info(
      `dialogs: ${npc.id} tells ${minigame}'s prize ${n} when Link talks to it (this game has no game.playEvent)`,
    );
    return;
  }
  const host = presentNow(npcs).find((x) => x.npc.id === npc.id)?.key;
  if (!host) {
    log.info(`dialogs: ${npc.id} is not here: ${minigame}'s prize ${n} waits for Link's talk`);
    return;
  }
  if (!talks.hold(npc.id, t)) {
    log.warn(`dialogs: ${npc.id}'s talk could not take ${t.id}: the prize waits for Link's talk`);
    return;
  }
  // (the say flags written at this frame's end: the event asked for from the next)
  await nextFrame();
  // (the game refusing the ask itself, as its answer that it did not play: the talk let go, the prize waits)
  let answer: { played: boolean; why: string | null };
  try {
    answer = await playEvent(talkRow(npc.id), { starter: host });
  } catch (e) {
    answer = { played: false, why: String(e) };
  }
  const { played, why } = answer;
  if (played) {
    log.info(`dialogs: ${npc.id} speaks to Link: ${t.id} (${minigame}'s prize ${n})`);
    return;
  }
  talks.letGo(npc.id);
  log.warn(`dialogs: ${npc.id}'s talk not played (${why ?? "?"}): ${minigame}'s prize ${n} waits for Link's talk`);
}

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title={text("title")} onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? (
        <Scroll>
          <TalksPage npcs={npcs} talk={talk} show={showTo} shown={shownTo} />
        </Scroll>
      ) : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
void mapsLaid.finally(() => log.info(`dialogs: ${dialogs.length} dialogs; started`));
