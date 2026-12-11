// Where a tier's mesh is drawn: on the game's item it stands for, turned and moved by the item's `mount`. Turns are the
// game's yaw, pitch and roll (R = Ry(yaw) Rx(-pitch) Rz(roll), as Longshot's rotation_to_angles reads them back), so
// the mesh's turn is the item's times the mount's, and its place the item's plus the mount's offset in the item's axes.

import type { Item, Mount } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";

type Vec3 = { readonly x: number; readonly y: number; readonly z: number };
type Rotation = { readonly yaw: number; readonly pitch: number; readonly roll: number };
/** A 3x3 matrix, row by row. */
type M = readonly number[];

const RAD = Math.PI / 180;

function mul(a: M, b: M): number[] {
  const out: number[] = [];
  for (let r = 0; r < 3; r++)
    for (let c = 0; c < 3; c++) out.push(a[r * 3] * b[c] + a[r * 3 + 1] * b[3 + c] + a[r * 3 + 2] * b[6 + c]);
  return out;
}

const ry = (d: number): M => [
  Math.cos(d * RAD),
  0,
  Math.sin(d * RAD),
  0,
  1,
  0,
  -Math.sin(d * RAD),
  0,
  Math.cos(d * RAD),
];
const rx = (d: number): M => [
  1,
  0,
  0,
  0,
  Math.cos(d * RAD),
  -Math.sin(d * RAD),
  0,
  Math.sin(d * RAD),
  Math.cos(d * RAD),
];
const rz = (d: number): M => [
  Math.cos(d * RAD),
  -Math.sin(d * RAD),
  0,
  Math.sin(d * RAD),
  Math.cos(d * RAD),
  0,
  0,
  0,
  1,
];

/** The matrix of the game's yaw, pitch and roll. */
export const matrixOf = (r: Rotation): M => mul(mul(ry(r.yaw), rx(-r.pitch)), rz(r.roll));

/** The game's yaw, pitch and roll of a turn's matrix. */
export function anglesOf(m: M): Rotation {
  const s = Math.max(-1, Math.min(1, m[5]));
  if (Math.abs(s) > 0.99999) return { yaw: Math.atan2(-m[6], m[0]) / RAD, pitch: Math.asin(s) / RAD, roll: 0 };
  return { yaw: Math.atan2(m[2], m[8]) / RAD, pitch: Math.asin(s) / RAD, roll: Math.atan2(m[3], m[4]) / RAD };
}

/** A bone as `actors.pose` gives it: its parent's index, its turn and place in its parent's space. */
export type Bone = {
  readonly alias: string | null;
  readonly parent: number;
  readonly rotation: Rotation;
  readonly translation: Vec3;
};

/** The mesh's place and turn on a bone of a skeleton (by its alias: Link's `head`), in the skeleton's actor's own
 *  space (its origin at his feet): the bone's chain composed from the root down, then the mount on the bone. Undefined
 *  when the skeleton has no such bone. (Scale is left out: Link's bones have none.) */
export function onBone(
  bones: readonly Bone[],
  alias: string,
  mount: Mount,
): { at: Vec3; rotation: Rotation } | undefined {
  let i = bones.findIndex((b) => b.alias === alias);
  if (i < 0) return undefined;
  const chain: Bone[] = [];
  for (let n = 0; i >= 0 && n < bones.length; n++, i = bones[i].parent) chain.unshift(bones[i]);
  let m: M = [1, 0, 0, 0, 1, 0, 0, 0, 1];
  let t = { x: 0, y: 0, z: 0 };
  for (const b of chain) {
    const { x, y, z } = b.translation;
    t = {
      x: t.x + m[0] * x + m[1] * y + m[2] * z,
      y: t.y + m[3] * x + m[4] * y + m[5] * z,
      z: t.z + m[6] * x + m[7] * y + m[8] * z,
    };
    m = mul(m, matrixOf(b.rotation));
  }
  return mounted(t, anglesOf(m), mount);
}

/** The mesh's place and turn on an item at `at`, turned `rotation`. */
export function mounted(at: Vec3, rotation: Rotation, mount: Mount): { at: Vec3; rotation: Rotation } {
  const r = matrixOf(rotation);
  const [ox, oy, oz] = mount.offset;
  return {
    at: {
      x: at.x + r[0] * ox + r[1] * oy + r[2] * oz,
      y: at.y + r[3] * ox + r[4] * oy + r[5] * oz,
      z: at.z + r[6] * ox + r[7] * oy + r[8] * oz,
    },
    rotation: anglesOf(mul(r, matrixOf(mount))),
  };
}

/** Where an item is on Link: in his hand, or sheathed on his back. */
export type Place = "drawn" | "sheathed";

/** A place on Link, in the world: his feet's place and turn. */
type Body = { readonly position: Vec3; readonly rotation: Rotation };

const NONE: Mount = { yaw: 0, pitch: 0, roll: 0, offset: [0, 0, 0] };

/** Where the game's item (at `item`) is on Link (`link`, his skeleton `bones`): drawn while the point the item's
 *  `mount` puts the mesh's origin at, its grip, is within the sheathed place's `within` metres of his `hand` bone, else
 *  sheathed. Drawn for an item with no sheathed place, and while his bones are not known (no pose). */
export function placeOf(it: Item, item: Body, link: Body, bones: readonly Bone[] | null | undefined): Place {
  const sh = it.sheathed;
  if (!sh || !bones) return "drawn";
  const hand = onBone(bones, sh.hand, NONE);
  if (!hand) return "drawn";
  const h = mounted(link.position, link.rotation, { ...NONE, offset: [hand.at.x, hand.at.y, hand.at.z] }).at;
  const g = mounted(item.position, item.rotation, it.mount).at;
  return Math.hypot(g.x - h.x, g.y - h.y, g.z - h.z) <= sh.within ? "drawn" : "sheathed";
}

/** The item's mount in a place: its sheathed place's there, else its own. */
export const mountFor = (it: Item, place: Place): Mount =>
  place === "sheathed" && it.sheathed ? it.sheathed.mount : it.mount;
