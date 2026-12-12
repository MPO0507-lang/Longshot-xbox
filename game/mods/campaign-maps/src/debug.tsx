// The debug page's Maps: each campaign map, its teleports (Teleport takes Link to one of its starts, the game's own map
// change, as an exit does) and its objects (each actor its layout places, from map.glb; Go puts Link beside it, taking
// him to its map first), so a map's new object can be reached without walking there; and its rooms (shown or hidden,
// their animations played or looped, put back at rest). Its texts are the mod's strings (strings/<lang>.json, i18n.md).

import { lang, t } from "longshot/i18n";
import { Scroll, Text, Window, mount, useGame, useState } from "longshot/ui";
import { Button, Column, Grid, Row, Section } from "longshot/ui/kit";

import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import type { Placed, Vec3 } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import type { Maps } from "./runtime.ts";
import type { RoomAsk } from "./rooms.ts";

/** A map's name in the menu's language (its own language, then English, then its first). */
const named = (n: string | { readonly [l: string]: string }): string =>
  typeof n === "string" ? n : (n[lang()] ?? n[lang().split("-")[0]] ?? n.en ?? Object.values(n)[0] ?? "");

/** Where Go puts Link: a step in front of the object (+z, its map's own coordinates) and a little above the ground. */
export const beside = (p: Vec3): Vec3 => [p[0], p[1] + 0.5, p[2] + 1.5];

const where = (p: Vec3): string => p.map((v) => v.toFixed(1)).join(", ");

/** What an object is called on the page: its actor, and its placement's name when it has one. */
export const objectName = (a: Placed): string => (a.name && a.name !== a.actor ? `${a.actor} (${a.name})` : a.actor);

/** A button that shows its words: the kit's Button draws its children (its `label` is only its name for the help
 *  box), so a Button given a label alone is an empty box. */
function Act({ words, onPress }: { words: string; onPress: () => void }) {
  return (
    <Button label={words} onPress={onPress}>
      {words}
    </Button>
  );
}

function MapSection({ m, maps, say }: { m: CampaignMap; maps: Maps; say: (s: string) => void }) {
  const id = m.data.id;
  const here = useGame(() => maps.here() === id);
  const go = (what: string, p: Promise<boolean>) => {
    say(t("pending", { what }));
    void p.then((ok) => say(t(ok ? "done" : "notTaken", { what })));
  };
  const cells = [t("object"), t("where"), ""].map((h, k) => <Text key={`h${k}`}>{h}</Text>);
  m.layout.actors.forEach((a, k) => {
    cells.push(<Text key={`n${k}`}>{objectName(a)}</Text>);
    cells.push(<Text key={`p${k}`}>{where(a.position)}</Text>);
    cells.push(
      <Act
        key={`g${k}`}
        words={t("go", { id, n: k + 1 })}
        onPress={() => go(t("goTo", { object: objectName(a), id }), maps.visit(id, beside(a.position)))}
      />,
    );
  });
  return (
    <Section title={t(here ? "sectionHere" : "section", { id, name: named(m.data.name) })}>
      <Column gap={8}>
        <Row gap={8}>
          {m.layout.starts.map((s) => (
            <Act
              key={s.name}
              words={t("teleport", { start: s.name })}
              onPress={() => go(t("teleportTo", { id, start: s.name }), maps.goTo(id, s.name))}
            />
          ))}
        </Row>
        {m.layout.actors.length ? (
          <Grid columns={3} gap={8}>
            {cells}
          </Grid>
        ) : (
          <Text>{t("noObjects")}</Text>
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
      say(t("asked", { name, what }));
    } catch (e) {
      say(String(e));
    }
  };
  const state = now
    ? [
        t(now.shown ? "shown" : "hidden"),
        t(now.loaded ? "drawn" : "notLoaded"),
        ...(now.playing ? [t("playing", { anim: now.playing.anim })] : []),
      ].join(", ")
    : "";
  return (
    <Row gap={8}>
      <Text>{t("room", { name, state })}</Text>
      <Act
        words={t(now?.shown === false ? "show" : "hide", { name })}
        onPress={() => ask(t(now?.shown === false ? "shown" : "hidden"), { shown: now?.shown === false })}
      />
      {anims.map((a) => (
        <Act
          key={a}
          words={t("play", { name, anim: a })}
          onPress={() => ask(t("plays", { anim: a }), { play: { anim: a } })}
        />
      ))}
      {anims.map((a) => (
        <Act
          key={`l${a}`}
          words={t("loop", { name, anim: a })}
          onPress={() => ask(t("loops", { anim: a }), { play: { anim: a, loop: true } })}
        />
      ))}
      <Act
        words={t("rest", { name })}
        onPress={() => ask(t("atRest"), { pose: { move: [0, 0, 0], yaw: 0, pitch: 0, roll: 0 } })}
      />
    </Row>
  );
}

/** The Maps tab: `ready` gives the maps once read and started (they load after the page is mounted). */
export function MapsPage({ ready }: { ready: () => { maps: readonly CampaignMap[]; run: Maps } | null }) {
  const [said, setSaid] = useState("");
  const r = useGame(() => ready());
  if (!r) return <Text>{t("notRead")}</Text>;
  return (
    <Column gap={12}>
      {said ? <Text>{said}</Text> : null}
      {r.maps.map((m) => (
        <MapSection key={m.data.id} m={m} maps={r.run} say={setSaid} />
      ))}
    </Column>
  );
}

/** The debug page "Maps", mounted on the debug surface (its content made only while it is open). */
export function mountDebug(ready: () => { maps: readonly CampaignMap[]; run: Maps } | null): void {
  function Debug() {
    const [open, setOpen] = useState(false);
    return (
      <Window title={t("title")} onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
        {open ? (
          <Scroll>
            <MapsPage ready={ready} />
          </Scroll>
        ) : null}
      </Window>
    );
  }
  mount(<Debug />, { surface: "debug" });
}
