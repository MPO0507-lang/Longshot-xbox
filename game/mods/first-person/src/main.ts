// First-person view, a system mod: the view from Link's eyes, as a cheat (the Cheats tab's row, while Enable cheats is
// on) and as an API other mods call (enable, disable, isEnabled: mod.d.ts). TypeScript over longshot/camera: an
// override that follows Link at his eye height and looks by the right stick, the game's own camera turned with it
// (drivePlayerFacing) so the left stick walks Link where the view looks, the game's right stick at rest meanwhile, and
// Link's own model hidden (his hair reaches past any near plane). With View bobbing on, the eye is on his Head bone
// (`follow(link, { bone: "Head" })`), as his walk moves it.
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
/** The eye from Link's feet, in metres, with no bobbing: where his head's bone is when he stands still, a little up. */
const STEADY_EYE = { x: 0, y: 1.05, z: 0.1 };
/** The eye from his Head bone, with bobbing. */
const HEAD_EYE = { x: 0, y: 0.15, z: 0.1 };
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
/** The field of view in first person: a quarter wider than the game's (its own is made for a camera behind Link). */
const FOV_SCALE = 1.25;

const requests = new Set<string>();

/** A view on Link: the override, the stick's filter (none while aiming), and which Link it follows and how. */
interface View {
  override: CameraOverride;
  stick: Subscription | null;
  /** Link's key it follows (a map change makes him again), and whether on his head bone. */
  on: string | null;
  bone: boolean;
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
/** View bobbing: on Link's head bone (a build without bone views keeps the eye level). */
// (the bone view is not placed right in the game yet: its matrices are not world space; level until it is)
const bobbing = () => settings.get("first_person_bobbing") === true && has("camera.follow.bone");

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
    const override = camera.override({ attach: "player", look: forAim ? "fixed" : "input", offset: STEADY_EYE,
      ...(has("camera.override.near") ? { near: 0.2 } : {}),
      ...(!forAim && has("camera.override.drivePlayerFacing") ? { drivePlayerFacing: true } : {}) });
    view = { override, stick: forAim ? null : keepStick(), on: null, bone: false, aim: forAim };
  } catch (err) {
    // (a load or a scene's start refuses a new override for a few frames: tried again at the next; another mod's
    //  camera a little later)
    const context = (err as Error)?.name === "ContextError";
    retryAt = frame + (context ? 1 : RETRY);
    if (!context)
      log.info(`first person: the camera is not free (${err})`);
    return false;
  }
  if (has("camera.setFovScale"))
    camera.setFovScale(FOV_SCALE);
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
  if (has("camera.setFovScale"))
    camera.setFovScale(1);
}

/** The eye on this map's Link: on his head bone with bobbing, else at eye height from his feet. */
function onLink(v: View, link: { key: string; actor: Actor }) {
  const bone = bobbing() && !v.aim;
  if (!bone) {
    // (a view attached to Link is on whichever Link is in play, a new map's too, with no follow: one that followed
    //  his head is made again so)
    if (v.bone) {
      giveView("bobbing off");
      takeView(v.aim);
    }
    return;
  }
  if (v.on === link.key && v.bone)
    return;
  if (!v.override.follow(link.actor, { bone: "Head" }))
    return;
  v.override.setOffset(HEAD_EYE);
  v.on = link.key;
  v.bone = true;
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
  const eye = { x: feet.x, y: feet.y + STEADY_EYE.y, z: feet.z };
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
  onLink(v, link);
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
