// The debug page's NPCs: each one's look, where its day has it now (Talk, what talking to it does, is the campaign's
// debug page's: its dialogs). And where it stands, against the map's ground: Ground checks the data's spot of the hour on the
// game's navmesh (how far it is from walkable ground), Place here takes Link's spot, on the ground, as that spot: the
// line for data/npcs/<id>/npc.json is shown and logged, to copy into the data.

import { state as gameState } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";
import { Text, useGame, useState } from "longshot/ui";
import { Button, Grid, Section } from "longshot/ui/kit";

import { onGround } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/ground.js";
import { walkPathOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { type Npc, type Point, actionAt } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { whereNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { fromGame, toGame } from "./spots.ts";

const en = (t: string | { readonly [l: string]: string }): string => (typeof t === "string" ? t : t.en);
const r2 = (n: number): number => Math.round(n * 100) / 100;
const pt = (p: Point): Point => [r2(p[0]), r2(p[1]), r2(p[2])];

/** The part of its day it is in now: its index in `day`, its map and its spot there (`go`, or a walk's first point; the
 *  map's own metres: spots.ts brings it to the game and back). */
function partNow(npc: Npc): { i: number; map: string; spot: Point } | null {
  const hour = gameState().timeOfDay;
  if (hour === null || hour === undefined) return null;
  const a = actionAt(npc, hour);
  const drawn = "path" in a ? walkPathOf(a.map, a.path)?.points[0] : undefined;
  const spot = "go" in a ? a.go : "walk" in a ? a.walk[0] : drawn;
  return spot ? { i: npc.day.indexOf(a), map: a.map, spot } : null;
}

/** The data's spot of the hour on the ground: how far from it the navmesh's closest point is. */
async function ground(npc: Npc): Promise<string> {
  const p = partNow(npc);
  if (!p) return "no clock";
  // (asked where the game has the spot, answered in the map's own metres, as the data writes it)
  const [x, y, z] = toGame(p.map, p.spot);
  const o = await onGround({ x, y, z }, 16, 0);
  const d = Math.hypot(o.x - x, o.y - y, o.z - z);
  const line =
    o.x === x && o.y === y && o.z === z
      ? `${npc.id} day[${p.i}] ${JSON.stringify(p.spot)}: no ground within 16 m`
      : `${npc.id} day[${p.i}] ${JSON.stringify(p.spot)}: ground at ${JSON.stringify(pt(fromGame(p.map, [o.x, o.y, o.z])))}, ${d.toFixed(1)} m off`;
  log.info(line);
  return line;
}

/** Link's spot, on the ground, as the spot of the hour: the data's line for it. */
async function placeHere(npc: Npc): Promise<string> {
  const p = partNow(npc);
  const at = player.state()?.position;
  if (!p || !at) return "no clock, or no Link";
  const o = await onGround(at);
  const g = pt(fromGame(p.map, [o.x, o.y, o.z]));
  const key = "go" in npc.day[p.i] ? "go" : "walk[0]";
  const line = `${npc.id} day[${p.i}] (${npc.day[p.i].map}) ${key}: ${JSON.stringify(g)}`;
  log.info(`npc spot: ${line}`);
  return line;
}

function NpcRow({ npc }: { npc: Npc }) {
  const where = useGame(() => whereNow(npc));
  const [said, setSaid] = useState("");
  const show = (p: Promise<string>) => void p.then(setSaid);
  return (
    <>
      <Text>{`${en(npc.name)} (${npc.look})`}</Text>
      <Text>{where ? `${where.map}, ${where.doing}` : "no clock"}</Text>
      <Button label={`Ground ${npc.id}`} onPress={() => show(ground(npc))} />
      <Button label={`Place ${npc.id} here`} onPress={() => show(placeHere(npc))} />
      <Text>{said}</Text>
    </>
  );
}

export function NpcsPage({ npcs }: { npcs: readonly Npc[] }) {
  return (
    <Section title="NPCs">
      {npcs.length ? <Grid columns={5} gap={8}>{npcs.map((n) => <NpcRow key={n.id} npc={n} />)}</Grid> : <Text>No NPCs in data/npcs.</Text>}
    </Section>
  );
}
