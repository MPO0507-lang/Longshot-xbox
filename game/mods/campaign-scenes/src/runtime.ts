// The scenes in play (game/mods/campaign-scenes/docs/scene.md): a scene whose flag is set while Link is in its map, and not yet seen, starts
// after its `after` seconds; the camera is the mod's (camera.override) and the game reads no controller (a pad filter
// that cancels it) until its last shot is over, then both go back to the game and its `seen` flag is set. A map loading
// in the middle (or the play leaving: the menu, a load) stops it unseen: it plays again the next time. A shot may put
// Link somewhere and pose him (his body's state held through the shot: the game's own plays of it cancelled by a rule
// meanwhile, the rule gone with the shot) and set a flag as it starts (the altar's flame lit mid-scene). A scene the run
// skips (`skips`: the hidden setting `skip`, LONGSHOT_SET alone) starts when it would and ends at once as it would
// have: its flags set, Link put where it leaves him, its `seen` flag set; no camera, sound or held controller.
// The player skips one the game's own way: the game's skip prompt over it as it starts (`openSkip`: Longshot's
// game.skipPrompt), unless it says `"skippable": false`; heard, the scene ends at the next frame the same way (a
// cinematic's timeline events still to come done), the camera and controller given back at once.

import {
  animSlots,
  clearAnimationRules,
  info,
  play,
  setAnimationRules,
  setPosition,
  setRotation,
} from "longshot/actors";
import camera from "longshot/camera";
import { mapLoading, state as gameState, update } from "longshot/game";
import { pad } from "longshot/input";
import * as log from "longshot/log";
import type { Actor, CameraOverride, Subscription, Vec3 } from "longshot";

import type { Cinematic } from "../vendor/@longshot/campaign-lib@0.1.0/dist/cinematics/cinematic.js";
import type { OpenSkipPrompt, SkipPrompt } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/skip.js";
import {
  type Playing as CinePlaying,
  playCinematic,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/cinematics/player.js";
import { placed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { campaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { flagsKept, flagsReady, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { type Point, type Scene, lengthOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/scene.js";

/** A point of a scene's data in the game: in a map of the campaign's, lifted and moved to where the maps mod laid that
 *  map (`placed`); in a map of the game's own, the game's own place as written. */
const inMapOf = (map: string, p: readonly [number, number, number]): readonly [number, number, number] =>
  campaignMap(map) ? placed(map, [...p] as [number, number, number]) : p;

/** Seconds between looks for a scene to start. */
const EVERY = 0.25;

export type SceneHooks = {
  /** The campaign map Link is in (its id), if one. */
  readonly here: () => string | undefined;
  /** The actor of a campaign NPC spawned where Link is, if it is. */
  readonly actorOf: (npc: string) => Actor | undefined;
  /** Its key in the actors' list (an animation rule's `key`), if it is. */
  readonly keyOf?: (npc: string) => string | undefined;
  /** Link's actor, if the game lists him. */
  readonly link: () => Actor | undefined;
  /** A scene's cinematic, read (its `cinematic` file), if it has one. */
  readonly cinematicOf?: (scene: Scene) => Cinematic | undefined;
  /** A tier of the campaign's items' mesh (its file in the data folder), for a cinematic's prop. */
  readonly meshOf?: (tier: string) => string | undefined;
  /** An item's look on Link staged (the items submod's export), for a cinematic's look events. */
  readonly stageLook?: (item: string, want: { hidden?: boolean; effects?: number; over?: number }) => void;
  /** Whether this run skips the scene (only what stays after it done). */
  readonly skips?: (scene: Scene) => boolean;
  /** The game's skip prompt over a scene as it starts (Longshot's game.skipPrompt; a double in the tests): none, the
   *  scene plays unskippable. */
  readonly openSkip?: OpenSkipPrompt;
  /** One of the game's events started by its name, its starter an actor's key (else Link): Longshot's game.playEvent.
   *  None: a scene of a game event does not play, said once. */
  readonly playEvent?: (name: string, starter?: string) => Promise<{ played: boolean; why?: string }>;
};

type View = { eye: Vec3; look: Vec3 };
type Playing = {
  scene: Scene;
  t: number;
  shot: number;
  /** The shots' camera (null when a cinematic plays: the camera is its). */
  view: CameraOverride | null;
  /** The scene's cinematic playing, if it has one. */
  cine: CinePlaying | null;
  hold: Subscription;
  from: View;
  to: View;
  /** The shot's NPC play still to be made (its actor spawned a few frames late). */
  play: { id: string; state: string } | null;
  /** The shot's NPC going somewhere: from where it stood as it was found, to `to` (the game's metres), by `end`. */
  walk: { id: string; from: Vec3 | null; to: Vec3; start: number; end: number } | null;
  /** The shot's Link still to be put and posed (the game's metres), and whether his body's plays are ruled now. */
  link: { play?: string; at?: Vec3; face?: number } | null;
  /** The rules held now (Link's body, the shot's NPC's body), as a text to tell a change. */
  ruled: string;
  /** Whether Link's body is held in the shot's pose. */
  linkHeld: boolean;
  /** The NPC whose body is held in the shot's state (its key): the game's own plays of it (its waiting) cancelled, so
   *  its run plays through the shot, not a frame. */
  npcHeld: string | null;
  /** Skipped by the run, or by the player: only what stays after it. */
  skipped: boolean;
  /** The game's skip prompt shown over it, and its `skipped` listened to. */
  prompt: SkipPrompt | null;
  promptHeard: { off(): void } | null;
  /** The player skipped it (heard from the prompt): ended at the next frame. */
  wantSkip: boolean;
};

const v = (p: readonly [number, number, number]): Vec3 => ({ x: p[0], y: p[1], z: p[2] });
const mix = (a: Vec3, b: Vec3, k: number): Vec3 => ({
  x: a.x + (b.x - a.x) * k,
  y: a.y + (b.y - a.y) * k,
  z: a.z + (b.z - a.z) * k,
});
/** Eased at both ends. */
const ease = (k: number): number => k * k * (3 - 2 * k);

/** The view a shot asks for, in the game's metres: its eye and look, or the shot before's. */
function viewOf(scene: Scene, shot: number): View {
  let eye: Point | undefined;
  let look: Point | undefined;
  for (let i = shot; i >= 0 && (!eye || !look); i--) {
    eye ??= scene.shots[i].eye;
    look ??= scene.shots[i].look;
  }
  return { eye: v(inMapOf(scene.map, eye!)), look: v(inMapOf(scene.map, look!)) };
}

/** Shot `i`'s NPC going somewhere, begun at `t`. */
function walkOf(scene: Scene, i: number, t: number): Playing["walk"] {
  const shot = scene.shots[i];
  return shot.to && shot.npc
    ? { id: shot.npc.id, from: null, to: v(inMapOf(scene.map, shot.to)), start: t, end: t + shot.for }
    : null;
}

/** Shot `i`'s Link: where (the game's metres) and how he stands, his pose. */
function linkOf(scene: Scene, i: number): Playing["link"] {
  const l = scene.shots[i].link;
  if (!l) return null;
  return {
    ...(l.play ? { play: l.play } : {}),
    ...(l.at ? { at: v(inMapOf(scene.map, l.at)) } : {}),
    ...(l.face !== undefined ? { face: l.face } : {}),
  };
}

/** Link's body held in the shot's pose and the shot's NPC's in its state (the game's plays of them cancelled), or
 *  given back. */
function rule(p: Playing): void {
  const rules = [
    ...(p.linkHeld ? [{ type: "Player", slot: animSlots.body, cancel: true }] : []),
    ...(p.npcHeld ? [{ key: p.npcHeld, slot: animSlots.body, cancel: true }] : []),
  ];
  const now = JSON.stringify(rules);
  if (now === p.ruled) return;
  try {
    if (rules.length && !setAnimationRules(rules))
      log.warn(`scenes: ${p.scene.id}: the game has no hook for a held pose: it plays for a frame`);
    if (!rules.length) clearAnimationRules();
    p.ruled = now;
  } catch (e) {
    log.warn(`scenes: ${p.scene.id}: bodies ${rules.length ? "not held" : "not given back"}: ${String(e)}`);
  }
}

/** Shot `i`'s flag set as it starts, and Link's pose ruled for it. */
function shotStarts(p: Playing, i: number): void {
  const shot = p.scene.shots[i];
  if (shot.sets) {
    setFlag(`:${shot.sets}`, 1);
    log.info(`scenes: ${p.scene.id}: ${shot.sets} set`);
  }
  p.linkHeld = !!shot.link?.play;
  // (a shot without its NPC's state gives its body back)
  if (!shot.npc?.play) p.npcHeld = null;
  rule(p);
}

/** The game reads no controller until every button is up (at most `UP_MAX` frames). */
const UP_MAX = 120;
function holdUntilUp(): void {
  let frames = 0;
  const h = pad.intercept((d) => {
    if (++frames <= UP_MAX && Object.values(d.buttons).some((b) => b === true)) d.cancel();
    else h.off();
  });
}

export function startScenes(scenes: readonly Scene[], hooks: SceneHooks): void {
  if (!scenes.length) return;
  let playing: Playing | null = null;
  let wait = 0;
  /** A scene whose flag was seen set: it starts once `after` has gone by, Link still in its map. */
  let due: { scene: Scene; in: number } | null = null;
  /** Scenes that faulted while playing: not started again this session. */
  const broken = new Set<string>();

  const stop = (seen: boolean) => {
    if (!playing) return;
    const p = playing;
    playing = null;
    try {
      p.view?.release();
    } catch {
      // (released already: the mod's claim taken back by the game)
    }
    try {
      p.cine?.stop();
    } catch (e) {
      log.warn(`scenes: ${p.scene.id}: its cinematic's end: ${String(e)}`);
    }
    p.hold.off();
    // (skipped by the player: the controller kept from the game until the skip's press is let go, so that press
    // does nothing after the scene, as the game's own skip takes it)
    if (p.wantSkip) holdUntilUp();
    try {
      p.promptHeard?.off();
      p.prompt?.close();
    } catch {
      // (gone already: the game took it away)
    }
    p.promptHeard = null;
    p.prompt = null;
    p.linkHeld = false;
    p.npcHeld = null;
    rule(p);
    if (seen) setFlag(`:${p.scene.seen}`, 1);
    log.info(
      `scenes: ${p.scene.id} ${seen ? `${p.skipped ? "skipped" : "played"}, ${p.scene.seen} set` : "stopped before its end: it plays again"}`,
    );
  };

  /** What a scene of shots leaves after it: each shot's flag, Link where the last that puts him does. */
  const afterShots = (scene: Scene) => {
    for (const shot of scene.shots)
      if (shot.sets) {
        setFlag(`:${shot.sets}`, 1);
        log.info(`scenes: ${scene.id}: ${shot.sets} set`);
      }
    const at = [...scene.shots.keys()]
      .reverse()
      .map((i) => linkOf(scene, i))
      .find((l) => l?.at || l?.face !== undefined);
    const actor = at ? hooks.link() : undefined;
    if (at && actor) {
      if (at.at && !setPosition(actor, at.at)) log.warn(`scenes: ${scene.id}: Link not put at his place`);
      if (at.face !== undefined && !setRotation(actor, { yaw: at.face, pitch: 0, roll: 0 }))
        log.warn(`scenes: ${scene.id}: Link not turned`);
    }
  };
  /** A skipped scene of shots ended as its shots would leave it, then seen. */
  const skipShots = (scene: Scene) => {
    afterShots(scene);
    setFlag(`:${scene.seen}`, 1);
    log.info(`scenes: ${scene.id} skipped, ${scene.seen} set`);
  };
  /** The game's skip prompt shown over a scene starting (unless it says it is not skippable). */
  const openPrompt = (p: Playing) => {
    if (!p.scene.skippable || !hooks.openSkip) return;
    try {
      const prompt = hooks.openSkip();
      if (!prompt) return;
      p.prompt = prompt;
      p.promptHeard = prompt.skipped.on(() => {
        p.wantSkip = true;
      });
    } catch (e) {
      log.warn(`scenes: ${p.scene.id}: the skip prompt not shown: ${String(e)}`);
    }
  };

  /** Scenes whose start failed, said once each. */
  const failed = new Set<string>();
  /** A scene begun; one whose start fails half way gives back what it took (the camera, the controller: held, the
   *  game would read no button again). It is looked for again at the next look: a start fails for a passing reason
   *  too, another mod holding the camera as the scene comes due. */
  const begin = (scene: Scene) => {
    const taken: { view: CameraOverride | null; hold: Subscription | null } = { view: null, hold: null };
    try {
      start(scene, taken);
    } catch (e) {
      if (!failed.has(scene.id))
        log.error(`scenes: ${scene.id} could not start (tried again while its flag is set): ${String(e)}`);
      failed.add(scene.id);
      if (playing?.scene === scene) return stop(false);
      try {
        taken.view?.release();
      } catch {
        // (released already)
      }
      taken.hold?.off();
    }
  };
  /** Scenes of a game event asked of the game, not answered yet. */
  const asking = new Set<string>();
  /** A scene of one of the game's events: asked of the game by its name (its starter the NPC's actor where Link is,
   *  else Link); seen once the game takes it. Not taken (its starter gone, the game would not start it), it is asked
   *  again at the next look while its flag is set, said once. */
  const startEvent = (scene: Scene, skip: boolean) => {
    const e = scene.event!;
    if (skip) {
      setFlag(`:${scene.seen}`, 1);
      log.info(`scenes: ${scene.id} skipped, ${scene.seen} set`);
      return;
    }
    if (asking.has(scene.id)) return;
    const once = (why: string) => {
      if (failed.has(scene.id)) return;
      failed.add(scene.id);
      log.warn(
        `scenes: ${scene.id}: the game's event ${e.name} not played (${why}): asked again while its flag is set`,
      );
    };
    if (!hooks.playEvent) {
      log.warn(
        `scenes: ${scene.id}: this Longshot starts none of the game's events (game.playEvent): ${e.name} not played`,
      );
      broken.add(scene.id);
      return;
    }
    const starter = e.starter !== undefined ? hooks.keyOf?.(e.starter) : undefined;
    if (e.starter !== undefined && !starter) return once(`its starter ${e.starter} is not here`);
    asking.add(scene.id);
    log.info(`scenes: ${scene.id} starts the game's event ${e.name}${e.starter ? ` (${e.starter} its starter)` : ""}`);
    hooks.playEvent(e.name, starter).then(
      (r) => {
        asking.delete(scene.id);
        if (!r.played) return once(r.why ?? "the game did not take it");
        setFlag(`:${scene.seen}`, 1);
        log.info(`scenes: ${scene.id} played the game's event ${e.name}, ${scene.seen} set`);
      },
      (err: unknown) => {
        asking.delete(scene.id);
        once(String(err));
      },
    );
  };
  const start = (scene: Scene, taken: { view: CameraOverride | null; hold: Subscription | null }) => {
    const skip = hooks.skips?.(scene) === true;
    if (skip) log.info(`scenes: ${scene.id} skipped by the run: what stays after it done`);
    if (scene.event) return startEvent(scene, skip);
    if (skip && !scene.cinematic) return skipShots(scene);
    const cine = scene.cinematic ? hooks.cinematicOf?.(scene) : undefined;
    if (scene.cinematic) {
      if (!cine) {
        log.warn(`scenes: ${scene.id}: its cinematic ${scene.cinematic.file} was not read`);
        broken.add(scene.id);
        return;
      }
      const dir = scene.cinematic.file.slice(0, scene.cinematic.file.lastIndexOf("/") + 1);
      const o = scene.cinematic.origin;
      const hold = (taken.hold = pad.intercept((d) => d.cancel()));
      playing = {
        scene,
        t: 0,
        shot: 0,
        view: null,
        hold,
        from: { eye: v([0, 0, 0]), look: v([0, 0, 1]) },
        to: { eye: v([0, 0, 0]), look: v([0, 0, 1]) },
        play: null,
        walk: null,
        link: null,
        ruled: "[]",
        linkHeld: false,
        npcHeld: null,
        skipped: skip,
        prompt: null,
        promptHeard: null,
        wantSkip: false,
        cine: playCinematic(cine, {
          skip,
          origin: { at: v(inMapOf(scene.map, o.at)), face: o.face },
          file: (name) => dir + name,
          link: hooks.link,
          // (one of the campaign's NPCs a cinematic names, where the NPCs mod spawned it; the game's own are the player's)
          npc: (id) => {
            const actor = hooks.actorOf(id);
            const key = hooks.keyOf?.(id);
            return actor && key ? { actor, key } : undefined;
          },
          meshOf: (tier) => hooks.meshOf?.(tier),
          setFlag: (name) => setFlag(`:${name}`, 1),
          ...(hooks.stageLook ? { stageLook: hooks.stageLook } : {}),
          log: (line) => log.info(`scenes: ${scene.id}: ${line}`),
        }),
      };
      if (!skip) {
        log.info(`scenes: ${scene.id} starts (its cinematic, ${cine.length.toFixed(1)} s)`);
        openPrompt(playing);
      }
      return;
    }
    const first = scene.shots[0];
    const to = viewOf(scene, 0);
    const view = (taken.view = camera.override(first.glide ? { blendSeconds: Math.min(5, first.for) } : {}));
    view.setPosition(to.eye);
    view.setTarget(to.look);
    const hold = (taken.hold = pad.intercept((d) => d.cancel()));
    playing = {
      scene,
      t: 0,
      shot: 0,
      view,
      cine: null,
      hold,
      from: to,
      to,
      play: first.npc ? { id: first.npc.id, state: first.npc.play } : null,
      walk: walkOf(scene, 0, 0),
      link: linkOf(scene, 0),
      ruled: "[]",
      linkHeld: false,
      npcHeld: null,
      skipped: false,
      prompt: null,
      promptHeard: null,
      wantSkip: false,
    };
    openPrompt(playing);
    log.info(`scenes: ${scene.id} starts (${scene.shots.length} shots, ${lengthOf(scene).toFixed(1)} s)`);
    shotStarts(playing, 0);
  };

  /** The shot `i` begun: its view (cut, or glided to from where the view is), its NPC's play. */
  const enter = (p: Playing, i: number) => {
    const shot = p.scene.shots[i];
    const was = p.to;
    p.shot = i;
    p.from = was;
    p.to = viewOf(p.scene, i);
    if (!shot.glide) {
      p.view?.setPosition(p.to.eye);
      p.view?.setTarget(p.to.look);
    }
    p.play = shot.npc ? { id: shot.npc.id, state: shot.npc.play } : null;
    p.walk = walkOf(p.scene, i, p.t);
    p.link = linkOf(p.scene, i);
    shotStarts(p, i);
  };

  /** The shot's Link put and posed, once his actor is there (still to do while it is not). */
  const putLink = (p: Playing) => {
    const l = p.link;
    const actor = l ? hooks.link() : undefined;
    if (!l || !actor) return;
    p.link = null;
    try {
      // (his character controller moved there, as the game's own events move him)
      if (l.at && !setPosition(actor, l.at)) log.warn(`scenes: ${p.scene.id}: Link not put at his place`);
      if (l.face !== undefined && !setRotation(actor, { yaw: l.face, pitch: 0, roll: 0 }))
        log.warn(`scenes: ${p.scene.id}: Link not turned`);
      if (l.play && !play(actor, animSlots.body, l.play))
        log.warn(`scenes: ${p.scene.id}: Link has no state ${l.play}`);
    } catch (e) {
      log.warn(`scenes: ${p.scene.id}: Link's ${l.play ?? "place"}: ${String(e)}`);
    }
  };

  const frame = (dt: number) => {
    const s = gameState();
    if (playing) {
      const here = hooks.here();
      if (s.mode !== "play" || s.loading || here !== playing.scene.map) {
        log.info(
          `scenes: ${playing.scene.id} let go: ${s.loading ? "a load" : s.mode !== "play" ? `the game in ${s.mode}` : `Link in ${here ?? "no map of ours"}`}`,
        );
        return stop(false);
      }
      const p = playing;
      // (the player's skip: what stays after it done, as a run's skip does; a cinematic's own skip ends it next frame)
      if (p.wantSkip && !p.skipped) {
        p.skipped = true;
        log.info(`scenes: ${p.scene.id} skipped by the player`);
        if (p.cine) p.cine.skip();
        else {
          afterShots(p.scene);
          return stop(true);
        }
      }
      p.t += dt;
      if (p.cine) {
        if (!p.cine.frame(dt)) stop(true);
        return;
      }
      // (the shot it is in now: the time past every shot before)
      let start = 0;
      let i = 0;
      while (i < p.scene.shots.length && p.t >= start + p.scene.shots[i].for) start += p.scene.shots[i++].for;
      // (every shot begun in its turn: a long frame may pass a short shot whole, and what it sets, or where it puts
      //  Link, must not be lost; in a frame of its usual length this is the one shot entered, as it comes)
      for (let k = p.shot + 1; k <= Math.min(i, p.scene.shots.length - 1); k++) {
        putLink(p);
        enter(p, k);
      }
      if (i >= p.scene.shots.length) {
        putLink(p);
        return stop(true);
      }
      const shot = p.scene.shots[i];
      // (the first shot's glide is the override's own blend from the game's camera)
      if (shot.glide && i > 0) {
        const k = ease(Math.min(1, (p.t - start) / shot.for));
        p.view?.setPosition(mix(p.from.eye, p.to.eye, k));
        p.view?.setTarget(mix(p.from.look, p.to.look, k));
      }
      if (p.play) {
        const actor = hooks.actorOf(p.play.id);
        if (actor) {
          try {
            if (!play(actor, animSlots.body, p.play.state))
              log.warn(`scenes: ${p.scene.id}: ${p.play.id} has no state ${p.play.state}`);
            p.npcHeld = hooks.keyOf?.(p.play.id) ?? null;
            rule(p);
          } catch (e) {
            log.warn(`scenes: ${p.scene.id}: ${p.play.id}'s ${p.play.state}: ${String(e)}`);
          }
          p.play = null;
        }
      }
      putLink(p);
      if (p.walk) {
        const w = p.walk;
        const actor = hooks.actorOf(w.id);
        const at = actor ? info(actor)?.position : null;
        if (actor && at) {
          // (from the frame it is found, its actor made a few frames into the shot: it sets off from where it stands
          //  then, never put part of the way at once)
          if (!w.from) {
            w.from = at;
            w.start = p.t;
          }
          // (a straight line, at the pace that brings it there as the shot ends)
          const k = Math.min(1, (p.t - w.start) / Math.max(0.01, w.end - w.start));
          const next = mix(w.from, w.to, k);
          setPosition(actor, { x: next.x, y: Math.max(next.y, at.y), z: next.z });
          const yaw = (Math.atan2(w.to.x - w.from.x, w.to.z - w.from.z) * 180) / Math.PI;
          setRotation(actor, { yaw, pitch: 0, roll: 0 });
        }
      }
      return;
    }
    if (s.mode !== "play" || s.loading) {
      due = null;
      return;
    }
    const map = hooks.here();
    if (due) {
      if (due.scene.map !== map) {
        due = null;
        return;
      }
      due.in -= dt;
      if (due.in <= 0) {
        const scene = due.scene;
        due = null;
        begin(scene);
      }
      return;
    }
    wait -= dt;
    if (wait > 0) return;
    wait = EVERY;
    // (the playthrough's flags not read yet, the first frames and after a load: the copy is no playthrough's, or the one
    //  before's, where a scene seen in this one may be still to play)
    // (no flags mod: nothing keeps a scene seen, so none starts by itself: one on a game flag would play again at each
    //  look)
    if (!flagsReady() || !flagsKept()) return;
    // (`starts` by its full name: the campaign's `:id` or one of the game's, only read)
    const scene = scenes.find(
      (x) => x.map === map && !broken.has(x.id) && getFlag(x.starts) !== 0 && getFlag(`:${x.seen}`) === 0,
    );
    if (scene) due = { scene, in: scene.after };
  };

  mapLoading.on(() => {
    due = null;
    stop(false);
  });
  let faults = 0;
  update.on((e) => {
    try {
      frame(e.dt);
    } catch (err) {
      if (faults++ < 5) log.error(`scenes: ${String(err)}`);
      if (playing) broken.add(playing.scene.id);
      stop(false);
    }
  });
}
