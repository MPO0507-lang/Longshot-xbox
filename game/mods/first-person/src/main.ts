// First-person view, a system mod: the view from Link's eyes, as a cheat (the Cheats tab's row, while Enable cheats is
// on) and as an API other mods call (enable, disable, isEnabled: mod.d.ts). TypeScript over longshot/camera: an
// override that follows Link at his eye height and looks by the right stick, the game's own camera turned with it
// (drivePlayerFacing) so the left stick walks Link where the view looks, the game's right stick at rest meanwhile, and
// Link's own model hidden (his hair reaches past any near plane). View bobbing is the mod's own: the eye rises and
// falls with his strides (his head bone sways with every idle and walk animation, which jerks a view on it).
//
// Each holder is a request: the player's row is one, each mod that called enable() another, until it calls disable()
// or stops. The view is on while any request stands, in play, through a map's load and through events (the game draws
// its own view while Link is not in play, and the view is on him again in the next map); the title screen gives the
// camera back. While Link aims (an item button held, or ZR: the slingshot, the bow), the game has the stick and the
// mouse and aims with them; the view stays at his eyes and turns as the game's aim camera turns. The camera's claim is
// held only while the view is on, so a photo mode or another camera mod can hold it otherwise; while another mod holds
// it the requests wait.

import { has } from "longshot";
import type { Actor, CameraOverride, Subscription } from "longshot";
import { list, setVisible } from "longshot/actors";
import camera from "longshot/camera";
import game, { update } from "longshot/game";
import { pad } from "longshot/input";
import { ray } from "longshot/world";
import log from "longshot/log";
import { caller, running } from "longshot/mods";
import settings, { changed, readChanged } from "longshot/settings";

/** The Cheats mod's Enable cheats row, read only (null while that mod does not run). */
const TOOLS = "system/cheats:debug_tools";
/** The player's own request, the row's. */
const PLAYER = "";
/** The eye over Link's feet, in metres: where his head's bone is when he stands still, a little up. */
const EYE_HEIGHT = 1.05;
/** Degrees Link turns in a frame that are a spin on the spot (a tap's turn; the view's own turning, which turns him
 *  as he walks, is far slower), and the frames the eye holds still after one. */
const SPIN = 10;
const HOLD = 4;
/** View bobbing: metres up and down at a run; radians of the stride a metre walked; a frame's step at a
 *  run (in metres), for the bob's full size. */
const BOB_HEIGHT = 0.04;
const BOB_PER_METRE = 4.5;
const BOB_RUN = 0.09;
/** Frames an item button is held before it is an aim (a tap uses the item, and the view stays). */
const AIM_HOLD = 6;
/** Frames after the aim's buttons are let go before the view comes back (the shot, the game's camera settling). */
const AIM_AFTER = 15;
/** How far along the game's aim camera a ray looks for what it aims at, in metres. */
const AIM_REACH = 60;
/** Frames before a start that failed (no Link yet, the camera another mod's) is tried again. */
const RETRY = 30;
/** Frames between the checks for callers that stopped. */
const CHECK_EVERY = 60;
/** The field of view in first person, in degrees: fixed, a quarter wider than the game's own at rest (50); the game's
 *  widens to 55 and back as Link turns and starts to move, which in first person reads as the view zooming at each
 *  tap. */
const FOV = 62.5;

const requests = new Set<string>();

/** A view on Link: the override, the stick's filter (none while aiming), and which Link it follows and how. */
interface View {
  override: CameraOverride;
  stick: Subscription | null;
  /** The aim's view: turned by the mod to the game's aim, the player's facing left to the game. */
  aim: boolean;
}

/** The view while it is drawn. */
let view: View | null = null;
/** Link as hidden (his key and actor), to show him again. */
let hidden: { key: string; actor: Actor } | null = null;
let frame = 0;
let retryAt = 0;
/** The aim: frames its buttons were held, frames since they were let go, and whether Link aims. */
let aimHeld = 0;
let aimGone = AIM_AFTER;
let aiming = false;
/** Where the view looked last, to carry across the swap between the stick's view and the aim's. */
let lastLook = { yaw: 0, pitch: 0 };

/** Play, paused, a map's load or an event (a door, a transition, a cutscene): the view is kept, on Link wherever he
 *  is (the game draws its own view while he is not in play); the title screen is the game's. */
const wanted = () => {
  const mode = game.state()?.mode;
  return requests.size > 0 && (mode === "play" || mode === "paused" || mode === "loading" || mode === "movie");
};
/** View bobbing, the row. */
const bobbing = () => settings.get("first_person_bobbing") === true;

/** Whether the view is on now. */
export function isEnabled(): boolean {
  return view !== null;
}

/** Asks for the first-person view, for the calling mod. It is on, in play, while any mod's request (or the player's
 *  row) stands; a second call from the same mod changes nothing. The answer says whether it is on now (false while
 *  another mod holds the camera, or before Link is in play). */
export function enable(): boolean {
  requests.add(caller() ?? PLAYER);
  tick();
  return isEnabled();
}

/** Takes the calling mod's request back. The view goes once no request stands. The answer says whether it is still
 *  on (another mod's request, or the player's row). */
export function disable(): boolean {
  requests.delete(caller() ?? PLAYER);
  tick();
  return isEnabled();
}

/** The right stick kept from the game's camera (the rig reads it before any filter). */
const keepStick = () => pad.intercept((draft) => {
  draft.right.x = 0;
  draft.right.y = 0;
});

/** The override taken: looking by the stick and turning Link with it, or for an aim, turned by the mod with Link's
 *  facing the game's (its aim camera turns him). False when another mod holds the camera. */
function takeView(forAim = false): boolean {
  try {
    const override = camera.override({ attach: "world", look: forAim ? "fixed" : "input", fov: FOV,
      ...(has("camera.override.near") ? { near: 0.2 } : {}),
      ...(!forAim && has("camera.override.drivePlayerFacing") ? { drivePlayerFacing: true } : {}) });
    view = { override, stick: forAim ? null : keepStick(), aim: forAim };
  } catch (err) {
    // (a load or a scene's start refuses a new override for a few frames: tried again at the next; another mod's
    //  camera a little later)
    const context = (err as Error)?.name === "ContextError";
    retryAt = frame + (context ? 1 : RETRY);
    if (!context)
      log.info(`first person: the camera is not free (${err})`);
    return false;
  }
  log.info("first person: on");
  return true;
}

function giveView(why: string) {
  if (!view)
    return;
  log.info(`first person: off (${why})`);
  view.stick?.off();
  view.override.release();
  view = null;
}

/** View bobbing, made by the mod rather than read from his head (whose idle and walk animations sway it): while
 *  Link moves, the eye rises and falls twice a stride, more the faster he goes, and settles
 *  back to level when he stops. */
let bob = { phase: 0, size: 0, speed: 0, last: null as { x: number; z: number } | null, floor: NaN,
  at: null as { x: number; z: number } | null, yaw: NaN, hold: 0, catching: false,
  step: { x: 0, z: 0 } };

/** The eye placed each frame, in the world, over Link's feet: exactly there, with no lag, except while he spins on the
 *  spot (a tap's turn, which shuffles his feet about ten centimetres and back), when it holds still, and catches up
 *  within a few frames after; its height over his feet's, which jitter a few centimetres as he walks, smoothed a
 *  little; and the bob. */
function placeEye(v: View, feet: { x: number; y: number; z: number }, yaw: number) {
  bob.step = bob.last ? { x: feet.x - bob.last.x, z: feet.z - bob.last.z } : { x: 0, z: 0 };
  const moved = Math.hypot(bob.step.x, bob.step.z);
  bob.last = { x: feet.x, z: feet.z };
  const spun = Number.isNaN(bob.yaw) ? 0 : Math.abs(((yaw - bob.yaw + 540) % 360) - 180);
  bob.yaw = yaw;
  bob.hold = spun > SPIN ? HOLD : Math.max(0, bob.hold - 1);
  // (a frame's step of more than a metre is a teleport or a map change: everything starts again there)
  const jump = moved > 1;
  if (jump || !bob.at || !(Math.abs(feet.y - bob.floor) < 0.5)) {
    bob.at = { x: feet.x, z: feet.z };
    bob.floor = feet.y;
  }
  // (the view is drawn after Link's frame, a step on from where the mod reads him: the eye a step ahead, so it is
  //  on him with no lag)
  const ahead = jump ? feet : { x: feet.x + bob.step.x, y: feet.y, z: feet.z + bob.step.z };
  if (bob.hold > 0)
    bob.catching = true;
  else if (bob.catching) {
    // (after a spin: to where his feet went, over a few frames)
    bob.at = { x: bob.at.x + (ahead.x - bob.at.x) * 0.3, z: bob.at.z + (ahead.z - bob.at.z) * 0.3 };
    bob.catching = Math.hypot(ahead.x - bob.at.x, ahead.z - bob.at.z) > 0.005;
  }
  else
    bob.at = { x: ahead.x, z: ahead.z };
  bob.floor += (feet.y - bob.floor) * 0.5;
  // (the speed smoothed, as one frame's step is uneven)
  bob.speed += ((jump ? 0 : moved) - bob.speed) * 0.1;
  const want = bobbing() && !v.aim ? Math.min(bob.speed / BOB_RUN, 1) : 0;
  bob.size += (want - bob.size) * 0.05;
  if (bob.size < 0.001 && want === 0)
    bob.size = 0;
  bob.phase = (bob.phase + bob.speed * BOB_PER_METRE) % (4 * Math.PI);
  // (a smooth wave, down at each footfall, up and down only)
  const dip = (1 - Math.cos(2 * bob.phase)) * 0.5 * BOB_HEIGHT * bob.size;
  v.override.setPosition({ x: bob.at.x, y: bob.floor + EYE_HEIGHT - dip, z: bob.at.z });
}

/** The aim's buttons: an item button held a little while, or ZR (the aim's own). */
function readAim() {
  if (!has("input.pad.state"))
    return;
  const b = pad.state().buttons;
  if (b.zr || b.x || b.y) {
    aimHeld++;
    aimGone = 0;
  }
  else {
    aimHeld = 0;
    aimGone++;
  }
  if (!aiming && (b.zr || aimHeld >= AIM_HOLD))
    aiming = true;
  else if (aiming && aimGone >= AIM_AFTER)
    aiming = false;
}

/** Where the game's aim lands, as the last ray along its aim camera's middle found it; one ray at a time. */
let aimPoint: { x: number; y: number; z: number } | null = null;
let aimRay = false;

/** While Link aims: the stick and the mouse the game's (it aims with them), and the view, from his eyes, looks at what
 *  the game's aim camera has in the middle of its picture, where the shot goes (the camera is behind and above him,
 *  so its own direction is not his): a ray along that camera's middle (camera.state's gamePosition to gameTarget, built
 *  under the override) finds the point, a frame late; until one has, a point far along it. */
function aim(v: View, feet: { x: number; y: number; z: number }) {
  const s = camera.state();
  const from = has("camera.state.gamePosition") ? s?.gamePosition : null;
  const to = has("camera.state.gameTarget") ? s?.gameTarget : null;
  if (!from || !to)
    return;
  const d = [to.x - from.x, to.y - from.y, to.z - from.z];
  const len = Math.hypot(d[0], d[1], d[2]);
  if (!(len > 1e-6))
    return;
  const far = { x: from.x + d[0] / len * AIM_REACH, y: from.y + d[1] / len * AIM_REACH, z: from.z + d[2] / len * AIM_REACH };
  if (!aimRay && has("world.ray")) {
    aimRay = true;
    ray(from, far).then((hit) => {
      aimPoint = hit?.hit ? hit.position : far;
    }).catch(() => {}).finally(() => {
      aimRay = false;
    });
  }
  const p = aimPoint ?? far;
  const eye = { x: feet.x, y: feet.y + EYE_HEIGHT, z: feet.z };
  const [x, y, z] = [p.x - eye.x, p.y - eye.y, p.z - eye.z];
  const deg = 180 / Math.PI;
  v.override.setAngles(Math.atan2(x, z) * deg, Math.max(-80, Math.min(80, Math.atan2(y, Math.hypot(x, z)) * deg)));
}

function showLink() {
  if (hidden)
    setVisible(hidden.actor, true);
  hidden = null;
}

/** Each frame, and at each change: the view and Link as the requests, the mode and the aim want them. */
function tick() {
  if (!wanted()) {
    giveView("no request, or the title screen");
    showLink();
    return;
  }
  // (taken as soon as the game lets it, before Link is in play: the view is on him from his first frame)
  if (!view) {
    if (frame < retryAt || camera.state()?.overridden || !takeView(aiming))
      return;
  }
  const link = list({ type: "Player", limit: 1 })[0];
  if (!link?.position)
    return;   // (a load: the view stays, and the game draws its own until Link is back)
  // (the aim's view in place of the stick's, and back: the way it looks carried across)
  if (view && view.aim !== aiming) {
    lastLook = view.override.angles();
    giveView(aiming ? "to the aim's view" : "the aim over");
    if (!takeView(aiming))
      return;
    if (!aiming) {
      aimPoint = null;
      view!.override.setAngles(lastLook.yaw, lastLook.pitch);
    }
  }
  const v = view!;
  // (Link hidden, again in each map: his model is a new one there)
  if (hidden?.key !== link.key) {
    showLink();
    if (setVisible(link.actor, false))
      hidden = { key: link.key, actor: link.actor };
  }
  placeEye(v, link.position, link.rotation?.yaw ?? 0);
  if (view?.aim)   // (onLink may have made the view again)
    aim(view, link.position);
}

/** The player's row: a request while it is on and Enable cheats is too. */
function readRow() {
  const tools = settings.get(TOOLS as never) === true;
  if (tools && settings.get("first_person") === true)
    requests.add(PLAYER);
  else
    requests.delete(PLAYER);
  tick();
}

readRow();
changed.on("first_person", readRow);
changed.on("first_person_bobbing", () => tick());
readChanged.on(({ mod, id }) => {
  if (`${mod}:${id}` === TOOLS)
    readRow();
});

// (each frame: the aim read, a start that found no Link or no free camera tried again, a stopped caller's request gone)
update.on(() => {
  if (++frame % CHECK_EVERY === 0)
    for (const id of requests)
      if (id !== PLAYER && !running(id))
        requests.delete(id);
  readAim();
  tick();
});
