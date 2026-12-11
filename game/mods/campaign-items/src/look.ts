// The items' looks: a tier with a `mesh` (a Blender export of the campaign's, in the item's folder) is drawn in place of
// the game's model of its item, wherever the game puts that item (in Link's hand, in its sheath on his back): the game's
// actor of the tier is found among the actors, hidden, and the tier's mesh made to follow it (gfx's `follow`: placed
// and turned with the actor as the frame is drawn, the item's `mount` its offset and turn on it), so it stays in Link's
// hand through a swing (placed from the script's update, it trailed the hand by a frame: drawn beside the fist).
//
// The game's model stays in the game (its hits, its sounds): the content shrinks it to nothing (its ModelInfo's scale,
// content.ts), and the actor is hidden as well while it is sheathed (the game shows it again while it is swung).

import actors from "longshot/actors";
import gfx from "longshot/gfx";
import { update } from "longshot/game";
import inventory from "longshot/items";
import log from "longshot/log";
import player from "longshot/player";

import { isTierOf, own } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";

export { isTierOf };
import type { Item, Mount, Tier } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { modelOf } from "./models.ts";
import { type Place, anglesOf, matrixOf, mountFor, onBone, placeOf } from "./mount.ts";
import { staged } from "./stage.ts";

type Model = Awaited<ReturnType<typeof gfx.model>>;
type Shape = ReturnType<typeof gfx.world.model>;

/** A tier's mesh: its own, else its item's. */
export const meshOf = (it: Item, t: Tier): string | undefined => t.mesh ?? it.mesh;

/** Which tier of the item an actor of the game is drawn as: the last tier Link holds whose `actor` it is (a tier the
 *  game's hands hold by another actor: the game's slingshot drawn as the Frost Slingshot once he has it), else the
 *  tier it is (its own actor); -1 for none. */
export function tierOf(it: Item, file: string, held: (t: Tier) => boolean): number {
  for (let i = it.tiers.length - 1; i >= 0; i--) if (it.tiers[i].actor === file && held(it.tiers[i])) return i;
  return it.tiers.findIndex((t) => isTierOf(it, file, t));
}

/** Where a mesh file is, from the mod's folder (the reader made it so: the item's folder and its file). */
const fileOf = (_it: Item, mesh: string): string => mesh;
/** How many frames old a pose of Link's may be to tell where a sheathed look is (each read costs 1 to 3 ms). */
const POSE_AGE = 3;

/** A look drawn over one of the game's actors. `borrowed`: the actor is another item's than the tier's own (the
 *  tier's `actor`: the game's slingshot under the Frost Slingshot), hidden for the look and shown again after it. */
type Shown = {
  item: string;
  tier: number;
  key: string;
  up: boolean;
  place: Place;
  mount: Mount;
  shape: Shape;
  borrowed: boolean;
};

/** How many of the actors near Link are looked at, the nearest first: what he holds is on him. */
export const NEAR_MOST = 64;

/** The mount each look is drawn by now, by its actor's key: what burns on a blade (flames.ts) sits by the same. */
const mounts = new Map<string, Mount>();

/** The mount the look over this actor (its key) is drawn by now: the item's in that place, as fitted; undefined
 *  while no look is drawn over it. */
export const mountShown = (key: string): Mount | undefined => mounts.get(key);

/** Mounts set while the game runs (`tune`, the debug's way to fit a look by eye), by item and place: they stand in for
 *  the data's until the game restarts. */
const tuned = new Map<string, Partial<Record<Place, Mount>>>();

/** Sets an item's mount in one place while the game runs (null: the data's again); the looks take it next frame. */
export function tune(id: string, place: Place, mount: Mount | null): void {
  const t = { ...tuned.get(id) };
  if (mount) t[place] = mount;
  else delete t[place];
  tuned.set(id, t);
}

/** The item as the looks draw it: its mounts as tuned, else as its data has them. */
export function asTuned(it: Item): Item {
  const t = tuned.get(it.id);
  if (!t) return it;
  return {
    ...it,
    mount: t.drawn ?? it.mount,
    ...(it.sheathed ? { sheathed: { ...it.sheathed, mount: t.sheathed ?? it.sheathed.mount } } : {}),
  };
}

/** Whether an item's actor is held up over Link's head, as the game's item-get scene holds what he got: upright (no
 *  pitch, no roll), 1.1 to 2 m over his feet, right above him. A sheathed or swung item is never so (measured in the
 *  game: the Ember Blade's get at 1.48 m, pitch and roll 0; sheathed, pitch -56). */
export function heldUp(
  a: { position: { x: number; y: number; z: number } | null; rotation?: { pitch: number; roll: number } | null },
  link: { x: number; y: number; z: number },
): boolean {
  const r = a.rotation;
  if (!a.position || !r || Math.abs(r.pitch) > 3 || Math.abs(r.roll) > 3) return false;
  const dy = a.position.y - link.y;
  return dy > 1.1 && dy < 2 && Math.hypot(a.position.x - link.x, a.position.z - link.z) < 0.4;
}

/** The looks' runtime: every tier's mesh read once, then drawn each frame over the game's item it stands for. `lying()`:
 *  the pickups that give a tier (the pickups system tells them: `lieAs`), by the game's item lying in a map
 *  (`Obj_<word>_StarIron`), the tier's id: its mesh drawn over them too, wherever they lie. */
export async function startLooks(
  items: readonly Item[],
  lying: () => { readonly [file: string]: string } = () => ({}),
): Promise<void> {
  const worn = items.filter((it) => it.tiers.some((t) => meshOf(it, t)));
  if (!worn.length) return;
  const models = new Map<string, Model>();
  for (const it of worn) {
    for (const t of it.tiers) {
      const m = meshOf(it, t);
      if (!m || models.has(fileOf(it, m))) continue;
      try {
        models.set(fileOf(it, m), await modelOf(fileOf(it, m)));
      } catch (e) {
        log.error(`${it.id}: its mesh ${m} could not be read: ${String(e)}`);
      }
    }
  }
  const shown = new Map<string, Shown>();
  // (Link's pose, as last read, and how many frames ago: reading it is one of the API's dearest calls (1 to 3 ms), and
  // the game stops a mod past 5 ms in a frame)
  let pose: ReturnType<typeof actors.pose> | undefined;
  let poseAge = 0;
  /** A look let go. Its actor, when it was another item's hidden for it and is still there, is shown again (not while
   *  a scene has the item hidden: nothing of it shows on Link then). */
  const letGo = (s: Shown, list: readonly { key: string; actor: Parameters<typeof actors.setVisible>[0] }[]): void => {
    s.shape.release();
    shown.delete(s.key);
    mounts.delete(s.key);
    if (!s.borrowed || staged(s.item).hidden) return;
    const a = list.find((x) => x.key === s.key);
    if (a) actors.setVisible(a.actor, true);
  };
  update.on(() => {
    poseAge++;
    const p = player.state()?.position;
    if (!p) {
      // (no Link: the title screen, a load. Nothing to draw on: every look let go, not kept until he is back)
      for (const s of [...shown.values()]) letGo(s, []);
      return;
    }

    // (the items Link holds are on him: the actors near him, of the item's kind of name; each one its own mesh, as the
    // item can be in two places at once: sheathed on his back while the item-get holds another up. The nearest first:
    // in the order they appeared, what he holds comes last, after a crowded place's own actors, and past the most)
    const list = [
      ...actors.list({ near: { position: p, within: 4 }, nearest: true, limit: NEAR_MOST }),
      ...Object.keys(lying()).flatMap((type) => actors.list({ type, limit: 4 })),
    ];
    const seen = new Set<string>();
    // (a look on one of Link's bones, a mask on his head: placed each frame from his pose, read this frame; a sheathed
    // place told by his hand: from a pose up to POSE_AGE frames old, as the look follows the item's actor meanwhile)
    const link = list.find((a) => String(a.file).startsWith("Player_"));
    const linkBones = (fresh: boolean) => {
      if (pose === undefined || poseAge > (fresh ? 0 : POSE_AGE)) {
        pose = link ? actors.pose(link.actor) : null;
        poseAge = 0;
      }
      return pose;
    };
    for (const each of worn) {
      // (a scene has it elsewhere, the blade laid on the altar's wood: no look on Link meanwhile)
      if (staged(each.id).hidden) continue;
      const it = asTuned(each);
      for (const a of list) {
        // (an actor whose place the game could not read this frame: nothing to draw on)
        if (!a.position) continue;
        const lies = it.tiers.findIndex((t) => lying()[String(a.file)] === t.id);
        const k = lies >= 0 ? lies : tierOf(it, String(a.file), (t) => (inventory.held(own(t)) ?? 0) > 0);
        if (k < 0 || seen.has(a.key)) continue;
        const mesh = meshOf(it, it.tiers[k]);
        const model = mesh ? models.get(fileOf(it, mesh)) : undefined;
        if (!model) continue;
        seen.add(a.key);
        const up = heldUp(a, p);
        // (in Link's hand or sheathed on his back: each place its mount, told by the grip's distance to his hand)
        const place: Place =
          !up && it.sheathed && a.position && a.rotation && link?.position && link.rotation
            ? placeOf(
                it,
                { position: a.position, rotation: a.rotation },
                { position: link.position, rotation: link.rotation },
                linkBones(false),
              )
            : "drawn";
        const mount = mountFor(it, place);
        const was = shown.get(a.key);
        if (!was || was.tier !== k || was.up !== up || was.place !== place || was.mount !== mount) {
          if (it.sheathed && was?.place !== place) log.info(`items: ${it.tiers[k].id} ${place}`);
          was?.shape.release();
          // (held up in the item-get: as it is modelled, upright; else on the game's item by its place's mount)
          const [x, y, z] = up ? [0, 0, 0] : mount.offset;
          const shape = gfx.world.model(
            model,
            { x, y, z },
            { ...(up ? {} : anglesOf(matrixOf(mount))), occlude: "hide" },
          );
          shape.follow(a.actor);
          const borrowed =
            lies < 0 && it.tiers[k].actor === String(a.file) && !isTierOf(it, String(a.file), it.tiers[k]);
          shown.set(a.key, { item: each.id, tier: k, key: a.key, up, place, mount, shape, borrowed });
          mounts.set(a.key, mount);
        }
        // (worn: the item's actor stands at Link's feet, turned as he is; the look goes on his bone, from his pose)
        const b = it.bone && !up ? linkBones(true) : null;
        const placed = b ? onBone(b, it.bone!, it.mount) : undefined;
        if (placed) {
          const s = shown.get(a.key)!.shape;
          s.moveTo(placed.at);
          s.setRotation(placed.rotation);
        }
        if (a.visible) actors.setVisible(a.actor, false);
      }
    }
    for (const [key, s] of [...shown]) if (!seen.has(key)) letGo(s, list);
  });
}
