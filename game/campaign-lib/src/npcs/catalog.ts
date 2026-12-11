// The NPCs' catalog: the campaign's data/npcs read through the data API, a hider's day given its seek's spots, what
// each talk names checked against the shops and minigames (when the reader is given them: the campaign's), and the ids
// the NPCs submod's content part gives each NPC's copies (names.ts: their names in the game). Shared code.

import files from "../data/files.ts";

import { MODS } from "../data/mods.ts";
import { At, type Json, assetFiles, dataDir, parsed } from "../data/read.ts";
import { inGame, missing, wants } from "../data/siblings.ts";
import { gameId } from "../items/catalog.ts";
import { type Action, type Npc, mapsOf, readNpcFile } from "./npc.ts";
import { sharingSchedule } from "./names.ts";
import { type Seek, hideFlag } from "../minigames/seek.ts";
import { campaignMap } from "../maps/names.ts";

/** The folder of the campaign's NPCs, in its data folder (`dataDir(NPCS)` reads it). */
export const NPCS = "npcs";

const npcFiles = (): string[] => assetFiles(files.list, dataDir(NPCS), "npc");

/** What the NPCs are checked against: a talk's shop and minigame (each checked when given: the NPCs submod has not the
 *  minigames, the campaign checks them), the seeks they hide in. */
/** The id of a hider's actions at its seek's spots (all of them). */
export const HIDE = "hide";

type Known = { readonly shops?: readonly { id: string; way?: string }[]; readonly minigames?: readonly { id: string }[]; readonly seeks?: readonly Seek[] };

export function readNpcs(known: Known, read: (file: string) => string = files.textSync): Npc[] {
  const read2 = npcFiles().map((file) => ({ file, npc: readNpcFile(file, parsed(file, read(file))) }));
  return checked(read2.map((r) => ({ file: r.file, npc: hiding(r.npc, known.seeks ?? [], new At(r.file)) })), known);
}

/** The same, spread over frames (`tick` awaited between files: the runtime's start, a few ms a frame at most). */
export async function readNpcsSpread(known: Known, read: (file: string) => string, tick: () => Promise<void>): Promise<Npc[]> {
  const out: { file: string; npc: Npc }[] = [];
  const names = npcFiles();
  for (const file of names) {
    await tick();
    out.push({ file, npc: hiding(readNpcFile(file, parsed(file, read(file))), known.seeks ?? [], new At(file)) });
  }
  await tick();
  return checked(out, known);
}

/** The characters of the game's the campaign takes (npc/3 `takes`), read alone: what a mod that talks through them
 *  reads when the NPCs mod is not in the game (the dialogs: a taken character's talk is a patch of its schedule, which
 *  no NPCs mod makes). The new characters (`look`) are left out unread: they are the NPCs mod's. Checked as
 *  `readNpcs` checks them (one NPC a schedule file, what each asks of the siblings, and a talk's shop and minigame
 *  against `known`'s, when given: the dialogs mod gives its). */
export function readTakenNpcs(read: (file: string) => string = files.textSync, known: Known = {}): Npc[] {
  return checked(takenOf(npcFiles(), read), known);
}

/** The same, spread over frames (`tick` awaited between files). */
export async function readTakenNpcsSpread(read: (file: string) => string, tick: () => Promise<void>, known: Known = {}): Promise<Npc[]> {
  const out: { file: string; npc: Npc }[] = [];
  for (const file of npcFiles()) {
    await tick();
    out.push(...takenOf([file], read));
  }
  await tick();
  return checked(out, known);
}

/** The files of `names` that take a character, read (a `look` file not read at all: its errors are the NPCs mod's). */
function takenOf(names: readonly string[], read: (file: string) => string): { file: string; npc: Npc }[] {
  return names.flatMap((file) => {
    const j = parsed(file, read(file));
    const takes = j !== null && typeof j === "object" && !Array.isArray(j) && (j as { readonly [k: string]: Json }).takes !== undefined;
    return takes ? [{ file, npc: readNpcFile(file, j) }] : [];
  });
}

/** A hider's day with its seek's spots: one action a spot (at the day's start, the last of the day: it wins over its
 *  own place while held), each held while its spot's flag is set (the seek's runtime sets the one picked for it). */
export function hiding(npc: Npc, seeks: readonly Seek[], at: At): Npc {
  if (!npc.hide) return npc;
  // (a seek is the minigames mod's to play: with none in the game no spot is ever picked, and the day asks)
  wants(at.field("day"), MODS.minigames, `a day that hides in the seek "${npc.hide}"`);
  const s = seeks.find((x) => x.id === npc.hide);
  if (!s) return at.field("day").fail(`hides in "${npc.hide}": no such seek in data/seeks`);
  if (!s.hiders.some((h) => h.npc === npc.id)) at.field("day").fail(`hides in "${s.id}", which does not name it among its hiders`);
  // (each named `hide`: a dialog's `at` or `going` names them all)
  const spots: Action[] = s.spots.map((p, k) => ({ id: HIDE, at: 0, map: p.map, gait: s.gait, go: p.at, face: p.face, while: { flag: hideFlag(s.id, npc.id, k) } }));
  return { ...npc, day: [...npc.day, ...spots] };
}

/** Each seek's hiders are NPCs that hide in it. */
export function checkSeeks(seeks: readonly Seek[], npcs: readonly Npc[]): void {
  for (const s of seeks) {
    s.hiders.forEach((h, i) => {
      const n = npcs.find((x) => x.id === h.npc);
      if (!n) return new At(`${dataDir("seeks")}/${s.id}/seek.json`).field("hiders").index(i).field("npc").fail(`no NPC "${h.npc}" in data/npcs`);
      if (n.hide !== s.id) new At(`${dataDir("seeks")}/${s.id}/seek.json`).field("hiders").index(i).field("npc").fail(`${h.npc}'s day does not hide in "${s.id}"`);
    });
  }
}

/** What an NPC asks of the sibling mods, each refused by name when that mod is not in the game (../data/siblings.ts),
 *  whoever reads the NPCs: a place of its day in one of the campaign's maps (the maps mod makes them; a day in the
 *  game's own maps needs no mod), a talk that sells (the shops mod) or starts a round (the minigames mod), a reaction
 *  to an item shown (the items mod tells the show) or to a carriable brought (the quests mod tells it: either will do). */
export function asks(npc: Npc, at: At): void {
  const inOwn = npc.day.findIndex((a) => campaignMap(a.map));
  if (inOwn >= 0) wants(at.field("day"), MODS.maps, `a place of its day in the campaign map "${npc.day[inOwn].map}" (a day in the game's own maps, KakarikoVillage, needs no maps mod)`);
  if (npc.talk?.shop) wants(at.field("talk").field("shop"), MODS.shops, `a talk that sells the shop "${npc.talk.shop}"`);
  if (npc.talk?.minigame) wants(at.field("talk").field("minigame"), MODS.minigames, `a talk that starts the minigame "${npc.talk.minigame}"`);
  (npc.reacts ?? []).forEach((r, i) => {
    const to = at.field("reacts").index(i).field("to");
    // (what it reacts to is an item or a tier of the campaign's, shown (the items mod tells the show), or a carriable,
    // brought (the quests mod tells it): this reader has neither catalog, so either mod will do)
    if (!inGame(MODS.items) && !inGame(MODS.quests)) to.fail(`${missing(MODS.items, `a reaction to "${r.to}" shown or brought`)}, nor the quests mod (${MODS.quests}), which tells a carriable brought`);
  });
}

/** The characters the game placed, one NPC each: the game's schedule and talk are its schedule file's (every placement
 *  of the actor, and every variant actor that shares the file: names.ts `SHARED_SCHEDULES`), so a second NPC taking the
 *  same file is refused, naming the first. */
export function checkTakers(read: readonly { file: string; npc: Npc }[]): void {
  const takers = new Map<string, { file: string; actor: string }>();
  for (const { file, npc } of read) {
    if (!npc.takes) continue;
    const other = sharingSchedule(npc.takes.actor)
      .map((a) => takers.get(a))
      .find((x) => x !== undefined);
    if (other) {
      const why = other.actor === npc.takes.actor ? `takes ${other.actor} already` : `takes ${other.actor}, whose schedule file is ${npc.takes.actor}'s too`;
      new At(file).field("takes").field("actor").fail(`${other.file} ${why}: a character's day and talk are its schedule file's, one NPC takes it`);
    }
    takers.set(npc.takes.actor, { file, actor: npc.takes.actor });
  }
}

function checked(read: { file: string; npc: Npc }[], known: Known): Npc[] {
  checkTakers(read);
  const ids = new Map<string, string>();
  for (const { file, npc } of read) {
    const other = ids.get(npc.id);
    if (other) new At(file).field("id").fail(`the id "${npc.id}" is ${other}'s too`);
    ids.set(npc.id, file);
    asks(npc, new At(file));
    const t = npc.talk;
    if (t?.shop && known.shops && !known.shops.some((s) => s.id === t.shop)) new At(file).field("talk").field("shop").fail(`no shop "${t.shop}" in data/shops`);
    if (t?.shop && known.shops?.some((s) => s.id === t.shop && s.way !== "talk")) new At(file).field("talk").field("shop").fail(`"${t.shop}" is a ${known.shops.find((s) => s.id === t.shop)!.way === "shelf" ? "shelf" : "game shop"}, sold by the game's own keeper: no talk sells it`);
    if (t?.minigame && known.minigames && !known.minigames.some((g) => g.id === t.minigame)) new At(file).field("talk").field("minigame").fail(`no minigame "${t.minigame}" in data/minigames`);
    const need = (f: string, where: At) => {
      if (!files.exists(f)) where.fail(`${f} is not in the campaign`);
    };
    if (npc.voice) need(npc.voice, new At(file).field("voice"));
    npc.day.forEach((a, i) => {
      if ("go" in a && a.sound) need(a.sound.file, new At(file).field("day").index(i).field("sound").field("file"));
    });
  }
  return read.map((r) => r.npc);
}

/** Whether an NPC's copy in a campaign map is placed there with its day as the game's schedule (declare.ts), as in the
 *  game's own maps: every action of its day there is one a schedule says (a place gone to, its way, its animation; a
 *  path walked). Not when one is held by a flag (`while`: the story's states, a hider's spots, which content.schedule
 *  does not take yet), holds a pose or a face, leaves by a way out or walks a path on its way: the runtime spawns that
 *  NPC there by the hour (present.ts). */
export function scheduledIn(npc: Npc, map: string): boolean {
  const acts = npc.day.filter((a) => a.map === map);
  return acts.length > 0 && acts.every((a) => !a.while && !a.out && !("go" in a && (a.pose || a.expression || a.rate !== undefined || a.by)));
}

/** Each visible NPC the runtime moves (between places in a campaign map, or from one campaign map to another) has its
 *  look's move for each way it goes: an NPC always walks, never jumps to its next place nor is made again there (the
 *  user's rule, 2026-12-08): in a map it walks to its next place, between maps it walks out by its way toward the
 *  other and in from the way it came. A look without a walk is given one: another look that has it. */
export function checkMoves(npcs: readonly Npc[]): void {
  for (const npc of npcs) {
    if (npc.unseen) continue;
    // (the runtime spawns it in these maps; its day in any other map (another campaign map, scheduled there, or one of
    // the game's) it walks out toward, and in from)
    const maps = mapsOf(npc);
    const own = maps.filter((m) => campaignMap(m) && !scheduledIn(npc, m));
    for (const map of own) {
      const acts = npc.day.filter((a) => a.map === map);
      const places = new Set(acts.flatMap((a) => ("go" in a ? [a.go.join(",")] : [])));
      const moving = maps.length > 1 || places.size > 1 || acts.some((a) => !("go" in a) || a.out || a.by);
      const lacking = moving ? acts.find((a) => !npc.moves?.[a.gait]) : undefined;
      if (lacking) {
        new At(`${dataDir(NPCS)}/${npc.id}/npc.json`)
          .field("moves")
          .fail(`goes ${maps.length > 1 ? "between maps and places" : `between its places in ${map}`} by ${lacking.gait}: wants its look's move for it (moves.${lacking.gait}), as an NPC always walks; a look with no ${lacking.gait} is given one: another look that has it`);
      }
    }
  }
}

/** The NPC's copy in each map of its day, by the map: the content's actor id (`Smith0`: names.ts names it in the game
 *  and for another mod). One copy a map, as the game's schedule is an actor's in one map. */
export function copies(npc: Npc): Map<string, string> {
  // (a taken character is the game's own actor where the game placed it: no copy of it is made)
  if (npc.takes) return new Map();
  return new Map(mapsOf(npc).map((map, k) => [map, `${gameId(npc.id)}${k}`]));
}
