// Walk Check: press G and the ground around Link is walked by the game's own collision, and drawn over the scene: green where
// he can walk, yellow where something solid is in the way, red where the ground ends. A yellow mark with nothing drawn at it
// is an invisible wall; a red one in the middle of a floor is a gap in its collision; a door no green reaches cannot be
// walked to. Press G again to clear it. For whoever makes a map (docs/modding/content.md#collision).
//
// A body about as wide and as high as Link is swept from each place to the four beside it (world.capsuleCast), its feet above
// the steps he takes without stopping, then the ground under the place it came to is asked for (world.ray). At most 64 casts
// are made a frame, so a patch of ground takes about a second.

import { has } from "longshot";
import type { RayOptions, ShapeHit, Vec3, WorldShape } from "longshot";
import { mapLoading } from "longshot/game";
import gfx from "longshot/gfx";
import { action } from "longshot/input";
import log from "longshot/log";
import player from "longshot/player";
import { capsuleCast, ray } from "longshot/world";

const REACH = 10;       // places out from Link
const APART = 1;        // metres between two
const RADIUS = 0.3;     // the body's, metres
const HEIGHT = 1.1;     // the body's, above the steps
const STEP = 0.5;       // the highest step, metres
const FALL = 20;        // how far down ground is looked for
const AT_ONCE = 30;     // ways walked together (two casts a way, one after the other: at most 64 a frame)
const MOST = 1900;      // shapes drawn (a mod has 2,000)
const SOLID: RayOptions = { characters: false, water: false };

interface Place { x: number; z: number; at: Vec3 }
interface Way { from: Place; x: number; z: number; to: Vec3 }

const shapes: WorldShape[] = [];
let run = 0;   // the check that is being made: a later one, a map change or a clear ends it
let shown = false;   // a check was started and not cleared since (it may have drawn nothing)

function draw(from: Vec3, to: Vec3, color: string) {
  if (shapes.length < MOST)
    shapes.push(gfx.world.line(from, to, { color, width: 2, occlude: "fade", maxDistance: 80 }));
}

function clear() {
  run++;
  shown = false;
  for (const s of shapes.splice(0))
    s.release();
}

const over = (p: Vec3, h: number): Vec3 => ({ x: p.x, y: p.y + h, z: p.z });

/** One way walked: the place it comes to, what is in the way, or that its ground ends; null when the game was not asked. */
async function walk(way: Way): Promise<{ place: Vec3 } | { wall: ShapeHit } | "ends" | null> {
  const middle = STEP + HEIGHT / 2;
  const wall = await capsuleCast(over(way.from.at, middle), over(way.to, middle), RADIUS, HEIGHT, SOLID);
  if (!wall)
    return null;
  if (wall.hit)
    return { wall };
  const ground = await ray(over(way.to, STEP), over(way.to, -FALL), SOLID);
  return ground && (ground.hit ? { place: ground.position } : "ends");
}

async function check() {
  const start = player.state()?.position;
  if (!start)
    return;
  clear();
  shown = true;
  const mine = run;
  // (the heights of the places reached at each x, z: a mezzanine over a floor is another place, not the same one again)
  const placed = new Map<string, number[]>([["0,0", [start.y]]]);
  const known = (key: string, y: number) => placed.get(key)?.some((h) => Math.abs(h - y) <= STEP) ?? false;
  let reached = 1;
  let todo: Place[] = [{ x: 0, z: 0, at: start }];
  let walls = 0, ends = 0;
  while (todo.length) {
    const ways: Way[] = [];
    for (const from of todo)
      for (const [dx, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]] as const) {
        const x = from.x + dx, z = from.z + dz;
        if (Math.abs(x) > REACH || Math.abs(z) > REACH || known(`${x},${z}`, from.at.y))
          continue;
        ways.push({ from, x, z, to: { x: from.at.x + dx * APART, y: from.at.y, z: from.at.z + dz * APART } });
      }
    todo = [];
    for (let k = 0; k < ways.length; k += AT_ONCE) {
      const some = ways.slice(k, k + AT_ONCE);
      let came: Awaited<ReturnType<typeof walk>>[];
      try {
        came = await Promise.all(some.map(walk));
      } catch (e) {
        // (the game's casts are shared among the mods: a full queue fails one here though this mod is within its own)
        if (run === mine) {
          clear();
          log.warn(`walk check stopped: ${e instanceof Error ? e.message : e}`);
        }
        return;
      }
      if (run !== mine)
        return;
      for (const [i, way] of some.entries()) {
        const c = came[i], from = over(way.from.at, 0.1), key = `${way.x},${way.z}`;
        if (!c)
          continue;
        if (c === "ends") {
          ends++;
          draw(over(way.to, 0.1), over(way.to, 1.5), "#ff3030");
          draw(from, over(way.to, 0.1), "#ff3030");
        } else if ("wall" in c) {
          walls++;
          draw(over(c.wall.position, -0.4), over(c.wall.position, 0.4), "#ffd030");
        } else if (!known(key, c.place.y)) {
          // (one green line to each place, the first way there: the shapes go further)
          draw(from, over(c.place, 0.1), "#40e060");
          placed.set(key, [...(placed.get(key) ?? []), c.place.y]);
          reached++;
          todo.push({ x: way.x, z: way.z, at: c.place });
        }
      }
    }
  }
  log.info(`walk check: ${reached} places walked, ${walls} ways blocked, ${ends} where the ground ends`);
}

action("walk").pressed.on(() => {
  if (shown)
    return clear();
  // (Link first: with none there is nothing to walk from, whatever the build can ask)
  if (!player.state()?.position)
    return;
  if (!has("world.capsuleCast"))
    return log.info("walk check: this build asks the game's collision nothing");
  void check();
});
mapLoading.on(clear);
