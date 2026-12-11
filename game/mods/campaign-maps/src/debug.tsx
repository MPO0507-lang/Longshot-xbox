// The debug page's Maps: each campaign map, its teleports (Teleport takes Link to one of its starts, the game's own map
// change, as an exit does) and its objects (each actor its layout places, from map.glb; Go puts Link beside it, taking
// him to its map first), so a map's new object can be reached without walking there; and its rooms (shown or hidden,
// their animations played or looped, put back at rest).

import { Text, useGame, useState } from "longshot/ui";
import { Button, Column, Grid, Row, Section } from "longshot/ui/kit";

import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import type { Placed, Vec3 } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import type { Maps } from "./runtime.ts";
import type { RoomAsk } from "./rooms.ts";

/** A text in the player's language, English for now (the page is the author's). */
const en = (t: string | { readonly [l: string]: string }): string =>
  typeof t === "string" ? t : (t.en ?? Object.values(t)[0] ?? "");

/** Where Go puts Link: a step in front of the object (+z, its map's own coordinates) and a little above the ground. */
export const beside = (p: Vec3): Vec3 => [p[0], p[1] + 0.5, p[2] + 1.5];

const where = (p: Vec3): string => p.map((v) => v.toFixed(1)).join(", ");

/** What an object is called on the page: its actor, and its placement's name when it has one. */
export const objectName = (a: Placed): string => (a.name && a.name !== a.actor ? `${a.actor} (${a.name})` : a.actor);

function MapSection({ m, maps, say }: { m: CampaignMap; maps: Maps; say: (s: string) => void }) {
  const id = m.data.id;
  const here = useGame(() => maps.here() === id);
  const go = (what: string, p: Promise<boolean>) => {
    say(`${what}...`);
    void p.then((ok) => say(`${what}: ${ok ? "done" : "not taken (an event, a load, another map change?)"}`));
  };
  const cells = ["Object", "Where", ""].map((h, k) => <Text key={`h${k}`}>{h}</Text>);
  m.layout.actors.forEach((a, k) => {
    cells.push(<Text key={`n${k}`}>{objectName(a)}</Text>);
    cells.push(<Text key={`p${k}`}>{where(a.position)}</Text>);
    cells.push(
      <Button
        key={`g${k}`}
        label={`Go ${id} ${k + 1}`}
        onPress={() => go(`Go to ${objectName(a)} in ${id}`, maps.visit(id, beside(a.position)))}
      />,
    );
  });
  return (
    <Section title={`${id}: ${en(m.data.name)}${here ? " (Link is here)" : ""}`}>
      <Column gap={8}>
        <Row gap={8}>
          {m.layout.starts.map((s) => (
            <Button
              key={s.name}
              label={`Teleport: ${s.name}`}
              onPress={() => go(`Teleport to ${id}, ${s.name}`, maps.goTo(id, s.name))}
            />
          ))}
        </Row>
        {m.layout.actors.length ? (
          <Grid columns={3} gap={8}>
            {cells}
          </Grid>
        ) : (
          <Text>No objects placed.</Text>
        )}
        {(m.layout.rooms ?? []).map((room) => (
          <RoomRow key={room.name} map={id} name={room.name} anims={Object.keys(room.anims)} maps={maps} say={say} />
        ))}
      </Column>
    </Section>
  );
}

/** A room's row: shown or hidden, each animation played (or looped), put back at rest. */
function RoomRow({
  map,
  name,
  anims,
  maps,
  say,
}: {
  map: string;
  name: string;
  anims: readonly string[];
  maps: Maps;
  say: (s: string) => void;
}) {
  const now = useGame(() => maps.rooms?.all().find((r) => r.map === map && r.room === name) ?? null);
  const ask = (what: string, a: RoomAsk) => {
    try {
      maps.rooms?.ask(map, name, a);
      say(`${name}: ${what}`);
    } catch (e) {
      say(String(e));
    }
  };
  const state = now
    ? `${now.shown ? "shown" : "hidden"}, ${now.loaded ? "drawn" : "not loaded (Link not near)"}${now.playing ? `, playing ${now.playing.anim}` : ""}`
    : "";
  return (
    <Row gap={8}>
      <Text>{`Room ${name}: ${state}`}</Text>
      <Button
        label={now?.shown === false ? `Show ${name}` : `Hide ${name}`}
        onPress={() => ask(now?.shown === false ? "shown" : "hidden", { shown: now?.shown === false })}
      />
      {anims.map((a) => (
        <Button key={a} label={`Play ${name}.${a}`} onPress={() => ask(`plays ${a}`, { play: { anim: a } })} />
      ))}
      {anims.map((a) => (
        <Button
          key={`l${a}`}
          label={`Loop ${name}.${a}`}
          onPress={() => ask(`loops ${a}`, { play: { anim: a, loop: true } })}
        />
      ))}
      <Button
        label={`Rest ${name}`}
        onPress={() => ask("at rest", { pose: { move: [0, 0, 0], yaw: 0, pitch: 0, roll: 0 } })}
      />
    </Row>
  );
}

/** The Maps tab: `ready` gives the maps once read and started (they load after the page is mounted). */
export function MapsPage({ ready }: { ready: () => { maps: readonly CampaignMap[]; run: Maps } | null }) {
  const [said, setSaid] = useState("");
  const r = useGame(() => ready());
  if (!r) return <Text>The maps are not read yet (or could not be: see the log).</Text>;
  return (
    <Column gap={12}>
      {said ? <Text>{said}</Text> : null}
      {r.maps.map((m) => (
        <MapSection key={m.data.id} m={m} maps={r.run} say={setSaid} />
      ))}
    </Column>
  );
}
