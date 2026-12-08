// First-person view, a system mod: the view from Link's eyes, as a cheat (the Cheats tab's row, while Enable cheats is
// on) and as an API other mods call (enable, disable, isEnabled: mod.d.ts). TypeScript over longshot/camera and
// longshot/actors, after docs/modding/camera.md: an override attached to Link at his eye height that looks by the right
// stick, the game's own camera turned with it (drivePlayerFacing) so the left stick walks Link where the view looks,
// the game's right stick at rest meanwhile, and Link's own model hidden (his hair reaches past any near plane).
//
// With View bobbing on, the eye is on his head as the walk moves it instead: a small hidden actor bound to his Head bone
// (an anchor), which the override follows. Until the anchor is made (a spawn takes a second), and whenever it goes (a
// map change takes it), the eye is on Link at eye height, so the view never leaves first person for it.
//
// Each holder is a request: the player's row is one, each mod that called enable() another, until it calls disable()
// or stops. The view is on while any request stands, in play and through a map's load (the game draws its own view
// while Link is not in play, and the override is his again in the next map); a cutscene or the title screen gives the
// camera back. While Link aims (an item button or ZR held: the slingshot, the bow), the game has its camera and the
// stick, and the view comes back once he lets go. The camera's claim is held only while the view is on, so a photo mode
// or another camera mod can hold it otherwise; while another mod holds it the requests wait.

import { has } from "longshot";
import type { Actor, CameraOverride, Subscription } from "longshot";
import { attach, died, list, remove, removed, setVisible, spawn } from "longshot/actors";
import camera from "longshot/camera";
import game, { mapLoading, update } from "longshot/game";
import { pad } from "longshot/input";
import log from "longshot/log";
import { caller, running } from "longshot/mods";
import settings, { changed, readChanged } from "longshot/settings";

/** The Cheats mod's Enable cheats row, read only (null while that mod does not run). */
const TOOLS = "system/cheats:debug_tools";
/** The player's own request, the row's. */
const PLAYER = "";
/** The anchor: an equipment actor, which the game binds in Link's hand itself, hidden (docs/modding/camera.md). A pot
 *  (the recipe's) breaks on his head in the game, and shows its Pick Up prompt meanwhile. */
const ANCHOR = "Weapon_DekuStick";
/** The eye from Link's feet, in metres, with no bobbing: where his head's bone is when he stands still, a little up. */
const STEADY_EYE = { x: 0, y: 1.05, z: 0.1 };
/** The eye from the anchor on his head bone, with bobbing. */
const HEAD_EYE = { x: 0, y: 0.15, z: 0.1 };
/** Frames an item button is held before it is an aim (a tap uses the item, and the view stays). */
const AIM_HOLD = 6;
/** Frames after the aim's buttons are let go before the view comes back (the shot, the game's camera settling). */
const AIM_AFTER = 15;
/** Frames before a start that failed (no Link yet, the camera another mod's) is tried again. */
const RETRY = 30;
/** Frames between the checks for callers that stopped. */
const CHECK_EVERY = 60;

const requests = new Set<string>();

/** The camera and the stick, while the view is drawn. */
let view: { override: CameraOverride; stick: Subscription; on: string | null } | null = null;
/** The anchor on Link's head (View bobbing), once made; `following` once the view is on it. */
let anchor: { key: string; actor: Actor; held: Subscription[]; following: boolean } | null = null;
let spawning = false;
/** Link as hidden (his key and actor), to show him again. */
let hidden: { key: string; actor: Actor } | null = null;
let frame = 0;
let retryAt = 0;
/** The aim: frames its buttons were held, frames since they were let go, and whether the game has the camera for it. */
let aimHeld = 0;
let aimGone = AIM_AFTER;
let aiming = false;
/** While Link aims: a view at his eyes that looks where the game's aim camera looks (the game has the stick and the
 *  mouse, and aims with them), so the shot goes where the view looks. */
let aimView: CameraOverride | null = null;

/** Play, paused, a map's load or an event (a door, a transition, a cutscene): the view is kept, on Link wherever he
 *  is (the game draws its own view while he is not in play); the title screen is the game's. */
const wanted = () => {
  const mode = game.state()?.mode;
  return requests.size > 0 && (mode === "play" || mode === "paused" || mode === "loading" || mode === "movie");
};
const bobbing = () => settings.get("first_person_bobbing") === true;

/** Whether the view is on now (wanted, and not given to the game's aim). */
export function isEnabled(): boolean {
  return view !== null;
}

/** Asks for the first-person view, for the calling mod. It is on, in play, while any mod's request (or the player's
 *  row) stands; a second call from the same mod changes nothing. The answer says whether it is on now (false while
 *  another mod holds the camera, before Link is in play, or while he aims). */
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

/** The override on Link at eye height, and the right stick taken: false when another mod holds the camera. */
function takeView(): boolean {
  const link = list({ type: "Player", limit: 1 })[0];
  let override: CameraOverride;
  try {
    override = camera.override({ attach: "player", look: "input", offset: STEADY_EYE,
      ...(has("camera.override.near") ? { near: 0.2 } : {}),
      ...(has("camera.override.drivePlayerFacing") ? { drivePlayerFacing: true } : {}) });
  } catch (err) {
    log.info(`first person: the camera is not free (${err})`);
    return false;
  }
  // (the rig reads the right stick before any filter; the game's camera gets it at rest)
  const stick = pad.intercept((draft) => {
    draft.right.x = 0;
    draft.right.y = 0;
  });
  view = { override, stick, on: null };
  if (link)
    onLink(link);
  if (anchor)
    anchor.following = false;
  log.info("first person: on");
  return true;
}

/** The eye on Link (this map's: a map change makes him again) at eye height. */
function onLink(link: { key: string; actor: Actor }) {
  if (view && view.override.follow(link.actor)) {
    view.override.setOffset(STEADY_EYE);
    view.on = link.key;
  }
}

function giveView(why: string) {
  if (!view)
    return;
  log.info(`first person: off (${why})`);
  view.stick.off();
  view.override.release();
  view = null;
  if (anchor)
    anchor.following = false;
}

/** The anchor gone (a map change, the game took it, it broke): the eye back on Link, and a new one made next. */
function dropAnchor() {
  if (!anchor)
    return;
  for (const h of anchor.held)
    h.off();
  const was = anchor;
  anchor = null;
  remove(was.key);
  if (was.following && view) {
    // (a view that followed the anchor is the game's once it goes: made again on Link)
    giveView("the anchor went");
    takeView();
  }
}

async function spawnAnchor(link: { actor: Actor; position: { x: number; y: number; z: number } }) {
  spawning = true;
  try {
    const key = await spawn({ type: ANCHOR, position: link.position });
    const made = key ? list({ key })[0] : undefined;
    if (!key || !made)
      return;
    // (hidden when it has a model: one without is not drawn anyway)
    setVisible(made.actor, false);
    // (the requests, the row or the map may have changed while it spawned)
    if (!view || !bobbing() || !attach(made.actor, link.actor, { bone: "Head", mode: "position" })) {
      remove(key);
      return;
    }
    const gone = () => {
      log.info("first person: the anchor went");
      dropAnchor();
    };
    anchor = { key, actor: made.actor, held: [died.on(gone, { key }), removed.on(gone, { key })], following: false };
  } finally {
    spawning = false;
  }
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

/** The aim's view: taken once, then turned each frame to the game's own camera's direction (camera.state's
 *  gamePosition to gameTarget, which the game builds under the override). */
function aimAlong() {
  const s = camera.state();
  const from = has("camera.state.gamePosition") ? s?.gamePosition : null;
  const to = has("camera.state.gameTarget") ? s?.gameTarget : null;
  if (!aimView) {
    const link = list({ type: "Player", limit: 1 })[0];
    if (!link || !from)
      return;
    try {
      aimView = camera.override({ attach: "player", look: "fixed", offset: STEADY_EYE,
        ...(has("camera.override.near") ? { near: 0.2 } : {}) });
    } catch (err) {
      log.info(`first person: the camera is not free to aim (${err})`);
      return;
    }
    aimView.follow(link.actor);
    aimView.setOffset(STEADY_EYE);
  }
  if (from && to) {
    const [x, y, z] = [to.x - from.x, to.y - from.y, to.z - from.z];
    const deg = 180 / Math.PI;
    aimView.setAngles(Math.atan2(x, z) * deg, Math.max(-80, Math.min(80, Math.atan2(y, Math.hypot(x, z)) * deg)));
  }
}

function endAim() {
  aimView?.release();
  aimView = null;
}

function showLink() {
  if (hidden)
    setVisible(hidden.actor, true);
  hidden = null;
}

/** Each frame, and at each change: the view, the anchor and Link as the requests, the mode and the aim want them. */
function tick() {
  if (!wanted()) {
    endAim();
    giveView("no request, or the title screen");
    dropAnchor();
    showLink();
    return;
  }
  if (aiming) {
    giveView("Link aims");
    aimAlong();
    return;
  }
  endAim();
  const link = list({ type: "Player", limit: 1 })[0];
  if (!link?.position)
    return;   // (a load: the override stays, and the game draws its own view until Link is back)
  if (!view) {
    // (another mod's override holds the camera: tried again a little later)
    if (frame < retryAt || camera.state()?.overridden)
      return;
    if (!takeView()) {
      retryAt = frame + RETRY;
      return;
    }
  }
  const v = view;
  if (!v)
    return;
  // (Link hidden, again in each map: his model is a new one there)
  if (hidden?.key !== link.key) {
    showLink();
    if (setVisible(link.actor, false))
      hidden = { key: link.key, actor: link.actor };
  }
  if (!bobbing()) {
    dropAnchor();   // (which may make the view again: read it after)
    if (view && view.on !== link.key)
      onLink(link);
    return;
  }
  if (!anchor) {
    if (v.on !== link.key && v.on !== null)
      onLink(link);
    if (!spawning)
      spawnAnchor({ actor: link.actor, position: link.position }).catch((err) => log.warn(`first person: ${err}`));
    return;
  }
  if (!anchor.following && v.override.follow(anchor.actor)) {
    v.override.setOffset(HEAD_EYE);
    anchor.following = true;
    v.on = anchor.key;
  }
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

// (the map takes the anchor with it: the eye on Link through the load, and a new anchor in the next map)
mapLoading.on(() => dropAnchor());

// (each frame: the aim read, a start that found no Link or no free camera tried again, a stopped caller's request gone)
update.on(() => {
  if (++frame % CHECK_EVERY === 0)
    for (const id of requests)
      if (id !== PLAYER && !running(id))
        requests.delete(id);
  readAim();
  tick();
});
