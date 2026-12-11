// The NPCs' content part: each NPC is the game's plain character (BASE) with its look's body (BODY), one copy in every
// map of its day, placed where its day starts there, walking that map's part of its day (the game's own schedule: a
// rail and its places), and talking through its dialog's own talk (the dialogs submod's game/mods/campaign-dialogs/src/declare.ts makes it,
// by the row's name: shared/names.ts `talkRow`). A map of the campaign's own is one of the game's maps too (the maps
// submod's, by its game name): the copy is placed in it as in the game's, its places and drawn paths where the map lies
// in the game (the maps' places, set by content.ts before this runs).

import { has } from "longshot";
import { actor, patch, path, place, schedule, text } from "longshot/content";
import type { ContentPatchPlacementOp, ContentSchedule, ContentScheduleAction } from "longshot/content";

import { campaignMap, mapGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { placed, turnOf, walkPathOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { copies, scheduledIn } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { BASE, SHOW_DONOR } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import type { Action, Npc, Point } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { ownDay } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";

/** An EventSetting row as the game names an event to play (`Work/Event/EventSetting/<row>...`). */
const eventSetting = (row: string): string => `Work/Event/EventSetting/${row}.engine__event__EventSettingParam.gyml`;

/** A path an NPC walks round (closed) or there and back. */
type Round = { readonly points: readonly Point[]; readonly closed: boolean };

const clock = (h: number): string => `${Math.floor(h)}:${String(Math.round((h % 1) * 60)).padStart(2, "0")}`;

/** What an NPC takes of its look: its body (model, animations, skeleton and the effects bound to it, its physical
 *  size, its voice, how it moves and is seen). Each of the game's characters has these. */
export const BODY = [
  "ModelInfoRef",
  "AnimationRef",
  "ASRef",
  "BSARef",
  "BlackboardRef",
  "ActorPositionCalculatorRef",
  "ELinkRef",
  "SLinkRef",
  "PhysicsRef",
  "VoiceRef",
  "NpcMovementInfoRef",
  "PathFindingRef",
  "PerceptionEmitterRef",
  "PerceptionReceiverRef",
  "AttentionSenderRef",
] as const;

/** Each NPC's copies (one a map of its day): the base character with its look's body, its talk the dialog's
 *  (`talks`: the EventSetting row by NPC, made by the campaign's dialogs). */
export function declareNpcs(
  npcs: readonly Npc[],
  talks: { readonly [npc: string]: string } = {},
  shows: { readonly [npc: string]: string } = {},
): { [npc: string]: { [map: string]: string } } {
  const made: { [npc: string]: { [map: string]: string } } = {};
  for (const npc of npcs) {
    made[npc.id] = {};
    // (a character the game placed: no copy; what its file states is declared by declareTaken)
    if (npc.takes) continue;
    const talk = talks[npc.id];
    // (shown an item it answers, the game plays its show's event: the entry the game's own character who wants one has,
    // the guard's (Zelda's Letter's type), its event the NPC's show row)
    const show = shows[npc.id];
    const gameParams = show
      ? {
          ShowItemReplaceEventParam: {
            from: SHOW_DONOR,
            set: { "ShowItemReplaceEventParamList/0/EventName": eventSetting(show) },
          },
        }
      : undefined;
    for (const [map, id] of copies(npc)) {
      const acts = npc.day.filter((a) => a.map === map);
      const copy = actor({
        id,
        from: BASE,
        add: BODY.map((ref) => ({ ref, from: npc.look })),
        ...(talk ? { talk } : {}),
        ...(gameParams ? { gameParams } : {}),
      });
      made[npc.id][map] = copy;
      // (a campaign map: its game name, its points where it lies in the game and its headings turned with it; a walk
      // there may be a path drawn in the map, by name)
      const own = campaignMap(map);
      // (one the schedule cannot say yet: the copy alone, which the runtime spawns there)
      if (own && !scheduledIn(npc, map)) continue;
      const game = own ? mapGameName(map) : map;
      const at = (p: Point): Point => (own ? placed(map, p) : p);
      const face = (deg: number): number => (own ? deg + turnOf(map) : deg);
      const round = (a: Action): Round | null => {
        if ("walk" in a) return { points: a.walk, closed: a.closed };
        if ("path" in a) {
          const drawn = own ? walkPathOf(map, a.path) : null;
          if (!drawn)
            throw new Error(`data/npcs/${npc.id}: its day walks the path "${a.path}", which ${map} does not draw`);
          return drawn;
        }
        return null;
      };
      const first = acts[0];
      const firstRound = round(first);
      const placement = place({
        id: `${id}At`,
        map: game,
        age: npc.age,
        layer: "static",
        actor: copy,
        position: at("go" in first ? first.go : firstRound!.points[0]),
      });
      const walker = acts.map(round).find((r) => r !== null) ?? null;
      const rail = walker
        ? path({ id: `${id}Path`, map: game, age: npc.age, points: walker.points.map(at), closed: walker.closed })
        : null;
      const actions: ContentScheduleAction[] = acts.map((a) => {
        const when = acts.length > 1 ? { at: clock(a.at) } : {};
        if (!("go" in a)) return { ...when, gait: a.gait, walk: rail! };
        return {
          ...when,
          gait: a.gait,
          go: at(a.go),
          ...(a.face !== undefined ? { face: face(a.face) } : {}),
          ...(a.animation ? { animation: a.animation } : {}),
        };
      });
      schedule({ actor: copy, placement, map: game, age: npc.age, actions });
    }
  }
  return made;
}

/** Longshot's feature that keeps a game character's own talk on a day of the mod's (its places numbered as its game
 *  day's, and `keepTalk`: the schedule refused, by name, where its talk would not answer). */
export const KEEP_TALK = "content.schedule.keepTalk";
/** Longshot's feature that copies a game character's own talk to the places and the walk of a day of the mod's that
 *  its game day has no words for (its talk's flow patched): its own words everywhere, nothing refused. */
export const COPY_TALK = "content.schedule.copyTalk";

/** The game's message file of its characters' names, and a character's label in it. */
const NAMES = "ActorMsg/Npc.msbt";
export const nameLabel = (actor: string): string => `${actor}_Name`;

/** A taken character's placements changed, as one placement patch of its map's static file (where the game places its
 *  characters and their places and rails): its own placement moved and turned (`place`), a place of its game day moved
 *  (`changes`' `anchor`), its placement made to follow a new rail (`changes`' `rail`: `rail` is that path's id, made by
 *  the caller). Null when its file states none of these. */
export function takenPlacements(
  npc: Npc,
  rail: string | null,
): { target: string; description: string; placements: ContentPatchPlacementOp[] } | null {
  const t = npc.takes;
  if (!t) return null;
  const ops: ContentPatchPlacementOp[] = [];
  const move = (hash: string, m: { go: Point; face?: number }): void => {
    ops.push({ op: "set", hash: `0x${hash}`, path: "Translate", value: [...m.go] });
    if (m.face !== undefined)
      ops.push({ op: "set", hash: `0x${hash}`, path: "Rotate", value: [0, (m.face * Math.PI) / 180, 0] });
  };
  if (npc.place) move(t.placement, npc.place);
  for (const c of npc.changes ?? []) {
    if ("anchor" in c) move(c.anchor, c);
    else if (rail !== null) ops.push({ op: "set", hash: `0x${t.placement}`, rail });
  }
  if (!ops.length) return null;
  const age = npc.age === "child" ? "Child" : "Adult";
  return {
    target: `Banc/${t.map}/${t.map}_${age}_Static.bcett.byml.zs`,
    description: `the campaign's NPC ${npc.id}: ${t.actor}'s placements in ${t.map}`,
    placements: ops,
  };
}

/** The characters the game placed, taken where they stand: what each one's file states is changed and nothing else of
 *  it. No actor and no placement is made. Its name, when given: the game's own label of it. Its placement moved
 *  (`place`), a place of its game day moved and its walked path made anew (`changes`): a placement patch of its map's
 *  static file (`takenPlacements`). Its day, when given: the
 *  game's schedule of its actor at its placement, the whole day (in every state of the story). Its talk is its
 *  dialog's, bound by the mod that makes the talks (the dialogs mod); `talked` says which of them have one bound in
 *  this game. A day with no talk of ours keeps the character's own talk: Longshot copies it to the places and the walk
 *  its game day has no words for (`content.schedule.copyTalk`); on a Longshot without the copy, `keepTalk` refuses the
 *  day, naming the places, where the game's talk would not answer; on a Longshot that cannot keep it either, the day
 *  is refused here.
 *  Gives the taken characters declared, by NPC: `{ name, day }`, what was changed. */
export function declareTaken(
  npcs: readonly Npc[],
  talked: (npc: string) => boolean = () => false,
): { [npc: string]: { name: boolean; day: boolean; placements: number } } {
  const made: { [npc: string]: { name: boolean; day: boolean; placements: number } } = {};
  for (const npc of npcs) {
    const t = npc.takes;
    if (!t) continue;
    const file = `data/npcs/${npc.id}/npc.json`;
    const day = !ownDay(npc);
    if (npc.renamed) text({ file: NAMES, label: nameLabel(t.actor), text: npc.name });
    // (its placement, its game day's places, its game day's path: a placement patch, only what its file states)
    const walked = npc.changes?.find((c) => "rail" in c);
    const railed =
      walked && "rail" in walked
        ? path({ id: `${taken(npc.id)}Rail`, map: t.map, age: npc.age, points: walked.rail, closed: walked.closed })
        : null;
    const moved = takenPlacements(npc, railed);
    if (moved) patch(moved);
    made[npc.id] = { name: !!npc.renamed, day, placements: moved?.placements.length ?? 0 };
    if (!day) continue;
    const keep = !talked(npc.id);
    // (its own talk copied where its game day has no words: nothing to refuse, so no keepTalk, which would take the
    // mod's whole content down for one character Longshot cannot copy; that one is said in its schedule patch's description)
    const copied = keep && has(COPY_TALK);
    if (keep && !copied && !has(KEEP_TALK)) {
      throw new Error(
        `${file}: a "day" for ${t.actor} needs a dialog (data/npcs/${npc.id}/dialog.json, with the dialogs mod): on this Longshot its own talk would be silent at the places of a day that is not the game's (no ${KEEP_TALK})`,
      );
    }
    const walker = npc.day.find((a) => "walk" in a);
    const rail =
      walker && "walk" in walker
        ? path({ id: `${taken(npc.id)}Path`, map: t.map, age: npc.age, points: walker.walk, closed: walker.closed })
        : null;
    const actions: ContentScheduleAction[] = npc.day.map((a) => {
      const when = npc.day.length > 1 ? { at: clock(a.at) } : {};
      if ("go" in a)
        return {
          ...when,
          gait: a.gait,
          go: a.go,
          ...(a.face !== undefined ? { face: a.face } : {}),
          ...(a.animation ? { animation: a.animation } : {}),
        };
      return { ...when, gait: a.gait, walk: rail! };
    });
    // (`keepTalk`: a field of the Longshot that has the feature; its types may be an older one's)
    const def = {
      actor: t.actor,
      placement: t.placement,
      map: t.map,
      age: npc.age,
      actions,
      ...(keep && !copied ? { keepTalk: true } : {}),
    };
    schedule(def as ContentSchedule);
  }
  return made;
}

/** A taken character's content id: its NPC's id, as a path's id takes it (a letter, then letters and digits). */
const taken = (id: string): string =>
  `T${id.replace(/(^|-)([a-z0-9])/g, (_, _d, c: string) => c.toUpperCase())}`.slice(0, 20);
