// The debug page's NPCs: each one's look, where its day has it now (Talk, what talking to it does, is the campaign's
// debug page's: its dialogs). And where it stands, against the map's ground: Ground checks the data's spot of the hour on the
// game's navmesh (how far it is from walkable ground), Place here takes Link's spot, on the ground, as that spot: the
// line for data/npcs/<id>/npc.json is shown and logged, to copy into the data. Take this one: the character of the
// game's Link is looking at (Navi's attention) as a ready npc.json that takes it where it stands, and its dialog's
// skeleton, shown and logged (take.ts).

import { read } from "longshot/content";
import { state as gameState } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";
import { Scroll, Text, Window, mount, useGame, useState } from "longshot/ui";
import { Button, Grid, Section } from "longshot/ui/kit";

import { onGround } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/ground.js";
import { walkPathOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { inMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { type Npc, type Point, actionAt } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { whereNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { takeOne } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/take.js";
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
  if (!a) return null;
  const drawn = "path" in a ? walkPathOf(a.map, a.path)?.points[0] : undefined;
  const spot = "go" in a ? a.go : "walk" in a ? a.walk[0] : drawn;
  return spot ? { i: npc.day.indexOf(a), map: a.map, spot } : null;
}

/** The data's spot of the hour on the ground: how far from it the navmesh's closest point is. */
async function ground(npc: Npc): Promise<string> {
  const p = partNow(npc);
  if (!p) return "no clock, or no action of its day holds now";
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
export async function placeHere(npc: Npc): Promise<string> {
  const p = partNow(npc);
  const at = player.state()?.position;
  if (!p || !at) return "no clock, no action of its day holding now, or no Link";
  // (Link's spot is a line of the NPC's map only while he is in it)
  const map = gameState().map;
  if (!inMap(map, p.map))
    return `${npc.id} day[${p.i}] is in ${p.map}: Link is not in ${p.map} (${map ?? "no map"}), go there first`;
  // (a path the map draws: its points are the map's empties, moved in the map, not a line of the data's)
  const a = npc.day[p.i];
  if ("path" in a)
    return `${npc.id} day[${p.i}] walks the drawn path "${a.path}" of ${p.map}: move its empties in the map (walk = "${a.path}/<k>"), not the data`;
  const o = await onGround(at);
  const g = pt(fromGame(p.map, [o.x, o.y, o.z]));
  const key = "go" in a ? "go" : "walk[0]";
  const line = `${npc.id} day[${p.i}] (${npc.day[p.i].map}) ${key}: ${JSON.stringify(g)}`;
  log.info(`npc spot: ${line}`);
  return line;
}

/** The character Link is looking at (the one Navi attends to: walk up to it), taken where it stands: its npc.json and
 *  its dialog's skeleton, logged whole (`npc take: ...`), to copy into data/npcs/<id>/. */
export async function takeThisOne(): Promise<string> {
  const att = player.attention();
  const s = gameState();
  if (!att || !s.map || !s.age)
    return "Navi attends to no one: walk up to a character of the game's (its Talk prompt shown)";
  const { file, position } = att.target;
  if (!position) return `${file}: the game gives no place for it`;
  let placed;
  try {
    placed = await read.placements(s.map, { actor: file });
  } catch (e) {
    return `${s.map}'s placements not read: ${String(e)}`;
  }
  const t = takeOne(file, position, s.map, s.age, placed);
  if ("why" in t) {
    log.info(`npc take: ${t.why}`);
    return t.why;
  }
  const npc = JSON.stringify(t.npc);
  const id = (t.npc as { id: string }).id;
  log.info(`npc take: data/npcs/${id}/npc.json ${npc}`);
  log.info(`npc take: data/npcs/${id}/dialog.json ${JSON.stringify(t.dialog)}`);
  for (const n of t.notes) log.info(`npc take: note: ${n}`);
  return [
    `data/npcs/${id}/npc.json: ${npc}`,
    `dialog.json (its words, with the dialogs mod): ${JSON.stringify(t.dialog)}`,
    ...t.notes,
  ].join("\n");
}

function TakeRow() {
  const [said, setSaid] = useState("");
  return (
    <>
      <Button
        label="Take this one"
        onPress={() => void takeThisOne().then(setSaid, (e: unknown) => setSaid(String(e)))}
      >
        Take this one
      </Button>
      <Text>
        {said ||
          "The character of the game's Link is looking at, as an npc.json that takes it where it stands (copy it into data/npcs/<id>/)."}
      </Text>
    </>
  );
}

function NpcRow({ npc }: { npc: Npc }) {
  const where = useGame(() => whereNow(npc));
  const [said, setSaid] = useState("");
  const show = (p: Promise<string>) => void p.then(setSaid);
  return (
    <>
      <Text>{`${en(npc.name)} (${npc.look})`}</Text>
      <Text>{where ? `${where.map ?? "nowhere"}, ${where.doing}` : "no clock"}</Text>
      <Button label={`Ground ${npc.id}`} onPress={() => show(ground(npc))}>
        {`Ground ${npc.id}`}
      </Button>
      <Button label={`Place ${npc.id} here`} onPress={() => show(placeHere(npc))}>
        {`Place ${npc.id} here`}
      </Button>
      <Text>{said}</Text>
    </>
  );
}

export function NpcsPage({ npcs }: { npcs: readonly Npc[] }) {
  return (
    <Section title="NPCs">
      <TakeRow />
      {npcs.length ? (
        <Grid columns={5} gap={8}>
          {npcs.map((n) => (
            <NpcRow key={n.id} npc={n} />
          ))}
        </Grid>
      ) : (
        <Text>No NPCs in data/npcs.</Text>
      )}
    </Section>
  );
}

/** The debug page "NPCs", mounted on the debug surface (its content made only while it is open). */
export function mountDebug(npcs: readonly Npc[]): void {
  function Debug() {
    const [open, setOpen] = useState(false);
    return (
      <Window title="NPCs" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
        {open ? (
          <Scroll>
            <NpcsPage npcs={npcs} />
          </Scroll>
        ) : null}
      </Window>
    );
  }
  mount(<Debug />, { surface: "debug" });
}
