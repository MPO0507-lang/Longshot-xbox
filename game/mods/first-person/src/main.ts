// First-person view, a system mod: the view from Link's head, as a cheat (the Cheats tab's row, while Enable cheats is
// on) and as an API other mods call (enable, disable, isEnabled: mod.d.ts). TypeScript over longshot/camera and
// longshot/actors, the recipe of docs/modding/camera.md's "Following an actor, or a bone": a small hidden actor bound to
// Link's Head bone, an override that follows it and looks by the right stick, the game's own camera turned with it
// (drivePlayerFacing) so the left stick walks Link where the view looks, and the game's right stick at rest meanwhile.
//
// Each holder is a request: the player's row is one, each mod that called enable() another, until it calls disable()
// or stops. The view is on while any request stands, in play (a cutscene, a load or the title screen has the game's
// view); a map change takes the anchor with the map, and the view comes back once the next map has loaded. The camera's claim is taken only while the view is on, so a photo mode or
// another camera mod can hold it otherwise; while another mod holds it the requests wait, and the view comes when it is
// free again.

import { has } from "longshot";
import type { Actor, CameraOverride, Subscription } from "longshot";
import { attach, died, list, remove, removed, setVisible, spawn } from "longshot/actors";
import camera from "longshot/camera";
import game, { mapLoaded, mapLoading, update } from "longshot/game";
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
/** The eye from the head bone, in metres: a little up and forward, inside the head, which `near` keeps undrawn. */
const EYE = { x: 0, y: 0.15, z: 0.1 };
/** Without bobbing: the model's Root bone, which no walk moves, raised to where the head is when Link stands still. */
const STEADY = { bone: "Root", offset: { x: 0, y: 0.9, z: 0 }, mode: "position" } as const;
/** With bobbing: the head bone, as the walk moves it. */
const BOBBING = { bone: "Head", mode: "position" } as const;
/** Frames before a start that failed (no Link yet, the camera another mod's) is tried again. */
const RETRY = 30;
/** Frames between the checks for callers that stopped. */
const CHECK_EVERY = 60;
/** The game's own camera this close to Link's eye, in metres, is its aim (a bow, the slingshot): the view steps aside. */
const AIMING = 0.5;
/** Back once the game's camera is this far again: farther than AIMING, so one at the edge does not flicker. */
const AIMED = 0.9;

const requests = new Set<string>();

/** What the view holds while it is on. */
interface On {
  /** The view and the stick's filter: null while the game's own camera aims (its bow, its slingshot). */
  view: { override: CameraOverride; stick: Subscription } | null;
  held: Subscription[];
  anchor: string;
  /** Link, hidden while the view is on (null: he could not be). */
  link: Actor | null;
}

let on: On | null = null;
/** A start under way (the anchor spawns over a few frames). */
let starting = false;
let frame = 0;

const inPlay = () => {
  const mode = game.state()?.mode;
  return mode === "play" || mode === "paused";
};

/** Whether the view is on now. */
export function isEnabled(): boolean {
  return on !== null;
}

/** Asks for the first-person view, for the calling mod. It is on, in play, while any mod's request (or the player's
 *  row) stands; a second call from the same mod changes nothing. The answer says whether it is on now (false while a
 *  map loads, while another mod holds the camera, or for the frames the anchor takes to spawn). */
export function enable(): boolean {
  requests.add(caller() ?? PLAYER);
  sync();
  return isEnabled();
}

/** Takes the calling mod's request back. The view goes once no request stands. The answer says whether it is still
 *  on (another mod's request, or the player's row). */
export function disable(): boolean {
  requests.delete(caller() ?? PLAYER);
  sync();
  return isEnabled();
}

/** The frame before which a start that failed is not tried again. */
let retryAt = 0;

function sync() {
  const want = requests.size > 0 && inPlay();
  if (want && !on && !starting && frame >= retryAt) {
    retryAt = frame + RETRY;
    start().catch((err) => log.warn(`first person: ${err}`));
  }
  else if (!want && on)
    stop();
}

async function start() {
  starting = true;
  try {
    const link = list({ type: "Player", limit: 1 })[0];
    // (another mod's override holds the camera: no anchor spawned for nothing)
    if (!link?.position || camera.state()?.overridden)
      return;
    const key = await spawn({ type: ANCHOR, position: link.position });
    const anchor = key ? list({ key })[0] : undefined;
    if (!key || !anchor)
      return;
    // (the requests may have gone, or the map changed, while it spawned)
    // (hidden when it has a model: one without is not drawn anyway)
    setVisible(anchor.actor, false);
    if (requests.size === 0 || !inPlay() || !attach(anchor.actor, link.actor, settings.get("first_person_bobbing") === true ? BOBBING : STEADY)) {
      remove(key);
      return;
    }
    const view = takeView(anchor.actor);
    if (!view) {
      remove(key);
      return;
    }
    // (Link's own model hidden: his hair reaches past any near plane and fills the view)
    const hid = setVisible(link.actor, false);
    // (the anchor gone, the game took it or it broke: the view off, and made again at the next try)
    const gone = () => {
      log.info("first person: the anchor went");
      stop();
    };
    on = { view, held: [died.on(gone, { key }), removed.on(gone, { key })], anchor: key, link: hid ? link.actor : null };
    retryAt = 0;
    log.info("first person: on");
  } finally {
    starting = false;
  }
  sync();   // (a request that went during the spawn)
}

/** The camera and the right stick taken, the view on the anchor: null when another mod's camera holds the claim. */
function takeView(anchor: Actor): On["view"] {
  let override: CameraOverride;
  try {
    override = camera.override({ look: "input", offset: EYE,
      ...(has("camera.override.near") ? { near: 0.2 } : {}),
      ...(has("camera.override.drivePlayerFacing") ? { drivePlayerFacing: true } : {}) });
  } catch (err) {
    // (another mod's camera holds the claim: tried again at the next check)
    log.info(`first person: the camera is not free (${err})`);
    return null;
  }
  override.follow(anchor);
  // (the rig reads the right stick before any filter; the game's camera gets it at rest)
  const stick = pad.intercept((draft) => {
    draft.right.x = 0;
    draft.right.y = 0;
  });
  return { override, stick };
}

function giveView(view: On["view"]) {
  view?.stick.off();
  view?.override.release();
}

/** The game's aim (a bow, the slingshot) puts its own camera in Link's head: the camera and the stick given back to
 *  it while it aims, so its view and its aiming work, and taken again once its camera is back behind him. The game's
 *  camera is read as it builds it, under the override (`camera.state().gamePosition`). */
function watchAim() {
  if (!on)
    return;
  const eye = has("camera.state.gamePosition") ? camera.state()?.gamePosition : null;
  const anchor = list({ key: on.anchor })[0];
  if (!eye || !anchor?.position)
    return;
  const away = Math.hypot(eye.x - anchor.position.x, eye.y - anchor.position.y, eye.z - anchor.position.z);
  if (on.view && away < AIMING) {
    giveView(on.view);
    on.view = null;
    log.info("first person: the game aims, its view");
  }
  else if (!on.view && away > AIMED) {
    on.view = takeView(anchor.actor);
    if (!on.view)
      stop();
    else
      log.info("first person: the aim over, the view again");
  }
}

function stop() {
  if (!on)
    return;
  for (const h of on.held)
    h.off();
  giveView(on.view);
  if (on.link)
    setVisible(on.link, true);
  remove(on.anchor);
  on = null;
  log.info("first person: off");
}

/** The player's row: a request while it is on and Enable cheats is too. */
function readRow() {
  const tools = settings.get(TOOLS as never) === true;
  if (tools && settings.get("first_person") === true)
    requests.add(PLAYER);
  else
    requests.delete(PLAYER);
  sync();
}

readRow();
changed.on("first_person", readRow);
// (the anchor moves to the other bone: the view made again at once)
changed.on("first_person_bobbing", () => {
  stop();
  retryAt = 0;
  sync();
});
readChanged.on(({ mod, id }) => {
  if (`${mod}:${id}` === TOOLS)
    readRow();
});

// (the map takes the anchor with it; the view comes back on the next)
mapLoading.on(() => stop());
mapLoaded.on(() => sync());

// (each frame: a start that found no Link, or no free camera, tries again; a stopped caller's request goes)
update.on(() => {
  if (++frame % CHECK_EVERY === 0)
    for (const id of requests)
      if (id !== PLAYER && !running(id))
        requests.delete(id);
  watchAim();
  sync();
});
