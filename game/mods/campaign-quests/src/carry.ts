// The carriables at runtime (game/mods/campaign-quests/docs/carriable.md): a carriable is out once the step that `hands` it is done
// and until it is brought. Out, while Link is in its map, it is the game's own liftable actor (`by`: the game's cucco)
// spawned there, hidden each frame (the game shows it again), its look drawn on it (gfx `follow`), so the game's own
// Pick Up, lift, carry over his head, glide with it, put down and throw are the cucco's. Lying away from Link, it is
// held still (`actors.freeze`: a cucco would wander off), let go within `wakes` of him (Pick Up) and while carried.
// It lies at his feet when its step is done with him there, else at its `home`; where he put it down while he stays;
// at its home again after a load, in another map, once it fell `lost` metres below where it left his hands (into a
// pit: carried down, it is not falling), or once the game took its actor away. Lifted by Link since it was made, then
// put down or landed within `within` metres of the NPC of the step that needs it brought, while that step is next:
// brought (`:brought.<id>` set, the event `brought` told: the NPCs react as to an item shown), its actor and look
// taken away. One only handed, or lying at its home, by that very NPC is not brought until he has carried it: the
// errand is his to run. An actor the game does not make is asked for again, at its home, a few times a visit.

import * as actors from "longshot/actors";
import gfx from "longshot/gfx";
import { state, update } from "longshot/game";
import * as log from "longshot/log";
import { event } from "longshot/mods";
import player from "longshot/player";

import { flagsReady, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { mapGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { placed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import type { Npc } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { copyHere } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { type Carriable, broughtFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/carriable.js";
import type { Quest, Step } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import { progressFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/catalog.js";

type Vec = { x: number; y: number; z: number };

/** What `brought` carries: as the items submod's `shown` (the NPCs' reactions hear both). */
export type Brought = { readonly item: string; readonly tier: string; readonly at: Vec };

/** How far before Link it lies when handed to him (metres): at his feet, where the game's Pick Up shows. */
export const AT_FEET = 0.8;
/** Seconds before an actor the game did not make is asked for again, and how many times in one visit of its map. */
export const AGAIN = 2;
export const TRIES = 3;
/** Frames an actor may be out of the game's list, with no word of its end, before it is taken as gone. */
const GONE = 120;

/** Where a carriable is: out or not, and the steps that hand it and need it brought. */
export type Route = {
  readonly c: Carriable;
  readonly hands: { readonly q: Quest; readonly k: number } | null;
  readonly brings: { readonly q: Quest; readonly step: Step } | null;
};

/** Each carriable's route through the quests: the step that hands it, the one it is brought to. */
export function routes(carriables: readonly Carriable[], quests: readonly Quest[]): Route[] {
  return carriables.map((c) => {
    let hands: Route["hands"] = null;
    let brings: Route["brings"] = null;
    for (const q of quests) {
      q.steps.forEach((s, k) => {
        if (s.hands.includes(c.id)) hands = { q, k };
        if (s.needs.brought.includes(c.id)) brings = { q, step: s };
      });
    }
    return { c, hands, brings };
  });
}

/** Whether it is out now: handed (or handed by no step), not brought yet, and its quest not past the step it is
 *  brought to (done without it: gone past, or its progress set by hand). */
export const isOut = (r: Route, f: Flags = CAMPAIGN_FLAGS): boolean =>
  f.get(broughtFlag(r.c.id)) === 0 &&
  (!r.hands || f.get(progressFlag(r.hands.q)) > r.hands.k) &&
  (!r.brings || f.get(progressFlag(r.brings.q)) <= r.brings.q.steps.indexOf(r.brings.step));

/** Whether the step it is brought to is next now. */
export const bringable = (r: Route, f: Flags = CAMPAIGN_FLAGS): boolean =>
  !!r.brings && r.brings.q.steps[f.get(progressFlag(r.brings.q))] === r.brings.step;

/** Before Link, at his feet. */
export function feetOf(p: Vec, yaw: number): Vec {
  const a = (yaw * Math.PI) / 180;
  return { x: p.x + Math.sin(a) * AT_FEET, y: p.y, z: p.z + Math.cos(a) * AT_FEET };
}

/** Whether a carriable lying at `at` is brought to the NPC standing at `by`: only one Link has lifted since it was
 *  made (handed at his feet, or lying at its home, beside that NPC, it is not brought yet), within `within` of it. */
export const broughtTo = (lifted: boolean, at: Vec, by: Vec | null | undefined, within: number): boolean =>
  lifted && !!by && Math.hypot(by.x - at.x, by.z - at.z) <= within;

/** Whether a carriable at height `y` is lost: fallen more than `lost` below where it left Link's hands (`from`; null:
 *  never lifted). In his hands (`held`) it is not falling, wherever he carries it. */
export const lostBelow = (held: boolean, y: number, from: number | null, lost: number): boolean =>
  !held && from !== null && y < from - lost;

/** A carriable brought, lying at `at` by its NPC: its flag set, the event told (`emit`), its actor taken away
 *  (`letGo`). Gives whether it was: a write the flags refuse (no flags mod, no playthrough) brings nothing, and it lies
 *  there, tried again at the next look. */
export function bringIt(
  r: Route,
  at: Vec,
  flags: Flags,
  then: { emit(b: Brought): void; letGo(why: string): void },
): boolean {
  if (!flags.set(broughtFlag(r.c.id), 1)) return false;
  log.info(`quests: ${r.c.id} brought to ${r.brings!.step.npc}`);
  then.emit({ item: r.c.id, tier: r.c.id, at });
  then.letGo("brought");
  return true;
}

type Live = {
  key: string | null;
  asked: boolean;
  /** Each ask's number: an answer to an ask let go since is dropped. */
  gen: number;
  /** Asks the game did not make, this visit of its map; seconds before the next. */
  tries: number;
  wait: number;
  /** Frames its actor has been out of the game's list. */
  missing: number;
  /** Lifted by Link since it was made. */
  lifted: boolean;
  shape: ReturnType<typeof gfx.world.model> | null;
  /** Its look asked for (drawn once its model is read). */
  drawing: boolean;
  carried: boolean;
  frozen: boolean;
  /** Where it left Link's hands, or is in them (its fall is measured from there). */
  liftedAt: number | null;
  /** Out when last seen in play (handed now: at his feet); null before (a save loaded with it out: at its home). */
  wasOut: boolean | null;
};

/** Where an NPC's body is now, in Link's map (the NPCs submod's copy of it), or null. */
export type NpcHere = (npc: Npc) => { readonly position?: Vec | null } | null;
/** The playthrough's flags as carry reads and writes them (the flags submod's, through its client). */
export type Flags = { ready(): boolean; get(name: string): number; set(name: string, value: number): boolean };
const CAMPAIGN_FLAGS: Flags = { ready: flagsReady, get: getFlag, set: setFlag };

/** The carriables played: `here` and `flags` are the NPCs' and the playthrough's (a test hands its own). */
export function startCarry(
  carriables: readonly Carriable[],
  quests: readonly Quest[],
  npcs: readonly Npc[],
  { here = copyHere as NpcHere, flags = CAMPAIGN_FLAGS }: { here?: NpcHere; flags?: Flags } = {},
): void {
  const rs = routes(carriables, quests);
  if (!rs.length) return;
  const brought = event<Brought>("brought");
  const models = new Map<string, Promise<Awaited<ReturnType<typeof gfx.model>> | null>>();
  const live = new Map<string, Live>(
    rs.map((r) => [
      r.c.id,
      {
        key: null,
        asked: false,
        gen: 0,
        tries: 0,
        wait: 0,
        missing: 0,
        lifted: false,
        shape: null,
        drawing: false,
        carried: false,
        frozen: false,
        liftedAt: null,
        wasOut: null,
      },
    ]),
  );
  for (const r of rs)
    log.info(
      `quests: ${r.c.id} carried as the game's ${r.c.by}${r.hands ? `, handed in ${r.hands.q.id}/${r.hands.q.steps[r.hands.k].id}` : ""}${r.brings ? `, brought to ${r.brings.step.npc} in ${r.brings.q.id}/${r.brings.step.id}` : ""}`,
    );

  const modelOf = (c: Carriable) => {
    let m = models.get(c.id);
    if (!m)
      models.set(
        c.id,
        (m = gfx.model(c.mesh).catch((e: unknown) => (log.warn(`quests: ${c.mesh}: ${String(e)}`), null))),
      );
    return m;
  };
  const letGo = (r: Route, why: string) => {
    const l = live.get(r.c.id)!;
    l.shape?.release();
    l.shape = null;
    if (l.key) {
      const a = actors.list({ key: l.key })[0];
      if (a) actors.remove(l.key);
      log.info(`quests: ${r.c.id} taken away (${why})`);
    }
    l.key = null;
    l.asked = false;
    // (an ask still on its way is answered to no one)
    l.gen += 1;
    l.missing = 0;
    l.lifted = false;
    l.carried = false;
    l.frozen = false;
    l.liftedAt = null;
  };
  // (its look drawn on its actor, once the model is read)
  const draw = (r: Route, key: string, actor: Parameters<ReturnType<typeof gfx.world.model>["follow"]>[0]) => {
    const l = live.get(r.c.id)!;
    l.drawing = true;
    void modelOf(r.c).then((model) => {
      l.drawing = false;
      if (!model || l.key !== key || l.shape) return;
      l.shape = gfx.world.model(
        model,
        { x: r.c.offset[0], y: r.c.offset[1], z: r.c.offset[2] },
        { scale: r.c.scale, occlude: "hide" },
      );
      l.shape.follow(actor);
      log.info(`quests: ${r.c.id}'s look drawn on its ${r.c.by} (scale ${r.c.scale})`);
    });
  };
  const spawnAt = (r: Route, at: Vec, why: string) => {
    const l = live.get(r.c.id)!;
    l.asked = true;
    const gen = ++l.gen;
    // (not made: asked again in a moment, at its home, a few times a visit of its map)
    const failed = (said: string): void => {
      log.warn(said);
      if (l.gen !== gen) return;
      l.asked = false;
      l.tries += 1;
      l.wait = AGAIN;
    };
    let asked: Promise<string | null>;
    try {
      asked = actors.spawn({ type: r.c.by, position: at });
    } catch (e) {
      return failed(`quests: ${r.c.by} for ${r.c.id} not asked for: ${String(e)}`);
    }
    void asked.then(
      (key) => {
        // (let go since it was asked for: a load, another map, no longer out)
        if (l.gen !== gen) return void (key && actors.remove(key));
        if (!key) return failed(`quests: the game made no ${r.c.by} for ${r.c.id}`);
        l.key = key;
        l.tries = 0;
        log.info(`quests: ${r.c.id} lies ${why} (${[at.x, at.y, at.z].map((v) => v.toFixed(1)).join(",")})`);
      },
      (e: unknown) => failed(`quests: ${r.c.by} for ${r.c.id} not made: ${String(e)}`),
    );
  };
  const bring = (r: Route, at: Vec) =>
    bringIt(r, at, flags, { emit: (b) => brought.emit(b), letGo: (why) => letGo(r, why) });

  const mine = (key: string) => rs.find((r) => live.get(r.c.id)!.key === key);
  actors.lifted.on((e) => {
    const r = mine(e.key);
    if (!r) return;
    const l = live.get(r.c.id)!;
    l.carried = true;
    l.lifted = true;
    // (its fall is measured from where it was lifted: its own height then)
    l.liftedAt = actors.list({ key: e.key })[0]?.position?.y ?? e.position?.y ?? null;
    log.info(`quests: ${r.c.id} lifted`);
  });
  actors.thrown.on((e) => {
    const r = mine(e.key);
    if (r) log.info(`quests: ${r.c.id} thrown`);
  });
  actors.dropped.on((e) => {
    const r = mine(e.key);
    if (r) log.info(`quests: ${r.c.id} ${e.how === "put" ? "put down" : "dropped"}`);
  });
  actors.removed.on((e) => {
    const r = mine(e.key);
    if (!r) return;
    // (the game took it: it lies at its home again, next frame)
    const l = live.get(r.c.id)!;
    l.shape?.release();
    l.shape = null;
    l.key = null;
    l.asked = false;
    l.gen += 1;
    l.missing = 0;
    l.lifted = false;
    l.carried = false;
    l.frozen = false;
    // (made again at its home: its fall is no longer measured from where the one gone was lifted)
    l.liftedAt = null;
    log.info(`quests: ${r.c.id}'s ${r.c.by} gone: back home`);
  });

  update.on((e) => {
    const s = state();
    // (a load takes the actors with their map: home again at the next visit. It may be another playthrough's: what
    // was out before it says nothing of a hand-over now, so one out after it lies at its home, never at Link's feet)
    if (s.loading) {
      for (const r of rs) {
        const l = live.get(r.c.id)!;
        if (l.key || l.asked) letGo(r, "a load");
        l.wasOut = null;
        l.tries = 0;
        l.wait = 0;
      }
      return;
    }
    if (s.mode !== "play") return;
    // (the playthrough's flags not read yet (its first frames, a load): nothing is known out; a step done before then is
    // no hand-over, so it lies at its home)
    if (!flags.ready()) {
      for (const r of rs) live.get(r.c.id)!.wasOut = null;
      return;
    }
    const me = player.state()?.position;
    if (!me) return;
    for (const r of rs) {
      const l = live.get(r.c.id)!;
      const out = isOut(r, flags);
      const handedNow = out && l.wasOut === false;
      l.wasOut = out;
      if (!out) {
        if (l.key || l.asked) letGo(r, "not out");
        l.tries = 0;
        continue;
      }
      // (another map of the game: its cucco went with the last one)
      const inHome = s.map === mapGameName(r.c.home.map);
      if (!inHome) {
        if (l.key || l.asked) letGo(r, "another map");
        l.tries = 0;
        continue;
      }
      if (!l.key) {
        if (l.asked) continue;
        // (the game did not make it: asked again in a moment, a few times a visit)
        if (l.wait > 0) {
          l.wait -= e.dt;
          continue;
        }
        if (l.tries >= TRIES) continue;
        // (before him, the way he faces: the game's Player actor has his facing)
        if (handedNow)
          spawnAt(
            r,
            feetOf(me, actors.list({ type: "Player", limit: 4 }).find((a) => a.rotation)?.rotation?.yaw ?? 0),
            "at Link's feet",
          );
        else {
          const h = placed(r.c.home.map, r.c.home.at);
          spawnAt(r, { x: h[0], y: h[1], z: h[2] }, "at its home");
        }
        continue;
      }
      const a = actors.list({ key: l.key })[0];
      if (!a) {
        // (out of the game's list with no word of its end, for good: back home, as one the game took away)
        if (++l.missing > GONE) {
          log.info(`quests: ${r.c.id}'s ${r.c.by} is no longer in the game: back home`);
          letGo(r, "gone");
        }
        continue;
      }
      l.missing = 0;
      // (hidden each frame: the game shows it again, its look drawn on it)
      if (a.visible !== false) actors.setVisible(a.actor, false);
      if (!l.shape && !l.drawing) draw(r, l.key, a.actor);
      // (in his hands it is not falling, wherever he carries it: its fall is measured from where it leaves them)
      const held = a.lift === "carried" || a.lift === "lifting";
      if (held && a.position) l.liftedAt = a.position.y;
      // (fallen far below where it left his hands, thrown or still falling: lost, home again)
      if (a.position && lostBelow(held, a.position.y, l.liftedAt, r.c.lost)) {
        letGo(r, "lost below");
        continue;
      }
      const lying =
        a.lift === "free" || a.lift === "putDown" || a.lift === "putAway" || a.lift === null || a.lift === undefined;
      if (!lying) {
        l.carried = a.lift === "carried" || a.lift === "lifting";
        if (l.frozen) l.frozen = !actors.freeze(a.actor, false);
        continue;
      }
      l.carried = false;
      if (!a.position) continue;
      // (put down or landed by the NPC it is brought to, while that step is next)
      if (l.lifted && bringable(r, flags)) {
        const npc = npcs.find((n) => n.id === r.brings!.step.npc);
        const by = npc ? here(npc) : null;
        if (broughtTo(l.lifted, a.position, by?.position, r.c.within)) {
          bring(r, a.position);
          continue;
        }
      }
      // (lying: held still while Link is not by it, a cucco would wander; let go by him, so Pick Up lifts it)
      const near = Math.hypot(me.x - a.position.x, me.z - a.position.z) <= r.c.wakes;
      if (near && l.frozen) l.frozen = !actors.freeze(a.actor, false);
      else if (!near && !l.frozen) l.frozen = actors.freeze(a.actor, true);
    }
  });
}
