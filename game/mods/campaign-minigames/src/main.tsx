// The minigames' runtime: the dive game's rounds (dive.ts), its HUD line, and the debug page's Minigames (ui.tsx); the
// hide-and-seek games (seeks.ts: each hider's spot picked and kept, the gifts once all are found; where a hider stands
// is the NPCs', who read the seeks through this submod's shared code, game/campaign-lib/src/minigames/seek.ts).
// `startRound` starts a round for another mod: the campaign's talk, after a yes to its host's question, names the
// host's actor (the campaign's NPCs are the campaign's), which throws the targets out; a host of the game's (its
// actor's name) is found in the map by its file. A game minigame changed in place: game.ts.

import { list as actorList } from "longshot/actors";
import audio from "longshot/audio";
import * as log from "longshot/log";
import { event, registry } from "longshot/mods";
import player from "longshot/player";
import { Scroll, Window, mount, useState } from "longshot/ui";

import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { reach } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/reach.js";
import { there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { ID, anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { type MapsLib, useMapsLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import { MAPS_MOD } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { cannotStart, startDive } from "./dive.ts";
import {
  MINIGAMES,
  type PrizeTeller,
  type PrizeWon,
  prizeFlag,
  readMinigames,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/catalog.js";
import type { Minigame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/minigame.js";
import { flagsKept, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { addRupees, giveItem } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/purse.js";
import { SEEKS, readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { startSeeks } from "./seeks.ts";
import { setGamePrizes } from "./game.ts";
import { readGameMinigames } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/game.js";
import { MinigamesPage, startDiveHud } from "./ui.tsx";

anchoredAtData();
// (made before anything is awaited: there for the mods that start after this one)
/** The hosts' talks that give a win's prize (this submod's registry "tellers"): the dialogs submod adds one for each
 *  `when.won` trigger of a host's dialog, `{ minigame, prize }`. Watched from the start, so it is there for them. */
const tellers = registry<PrizeTeller>("tellers");
tellers.changed.on(() => log.info(`minigames: ${tellers.list().length} prizes told by their hosts' talks`));

const read = await loadData([dataDir(ITEMS), dataDir(MINIGAMES), dataDir(SEEKS)]);
// (each sibling is optional: what is off without it is said once, and a minigame or a seek that asks for it is refused
// by name as it is read. No items mod: no item of the campaign's to give)
const items = there(MODS.items, "a prize that is an item of the campaign's") ? readItems(read) : [];
const minigames = readMinigames(items, read);
setGamePrizes(readGameMinigames(items, minigames, read), items);
startDiveHud();
const seeks = readSeeks(read);
startSeeks(items, seeks);
log.info(`seeks: ${seeks.length} read; started`);
// (a minigame's targets are measured from its map's scene origin: where the maps submod laid each map)
const IN_MAPS = "a round in a map of the campaign's, and a round's music";
const laid = useMapsLaid(IN_MAPS).then(
  (l) => void (l ?? (there(MAPS_MOD, IN_MAPS) && log.warn("minigames: the maps submod laid no map"))),
  (e: unknown) => log.warn(`minigames: the maps not read: ${String(e)}`),
);

/** A round's music in the map's music's place, or the map's back (null): the maps submod plays them. */
const playMusic = (file: string | null) => {
  // (no maps mod in the game: no music in the map's music's place, said once; the round is played)
  void reach<MapsLib>(MAPS_MOD, IN_MAPS)
    .then((lib) => lib?.music(file))
    .then((ok) => void (ok === false && log.warn(`minigames: ${file ?? "the map's music"}: not played`)))
    .catch((e: unknown) => log.warn(`minigames: the round's music: ${String(e)}`));
};

/** A round's win or lose sound, played once (each file loaded once). */
const loadedSounds = new Map<string, ReturnType<typeof audio.load>>();
const playSound = (file: string) => {
  try {
    let s = loadedSounds.get(file);
    if (!s) loadedSounds.set(file, (s = audio.load(file)));
    audio.play(s);
    log.info(`minigames: ${file} plays`);
  } catch (e) {
    log.warn(`minigames: ${file}: not played: ${String(e)}`);
  }
};

/** A win whose prize its host's talk gives: heard by the dialogs submod, which has the host speak to Link at once. */
const won = event<PrizeWon>("won");

/** A win's prize handed to its host's talk, when one tells it: owed (`:prize.<id>`, kept with the playthrough until
 *  the talk gave it) and the host called on; else `false`, given at once by the round. */
const award = (g: Minigame, n: number): boolean => {
  if (!tellers.list().some(({ entry }) => entry.minigame === g.id && entry.prize === n)) return false;
  // (no flags mod: nothing keeps what is owed until the host's talk, so the prize is given at once by the round)
  if (!flagsKept()) return false;
  // (a prize still owed, its host's talk not had yet: one flag holds what is owed, so the older one is given here, at
  //  once, before this win's takes its place; it would never be offered again)
  const owed = g.prizes[getFlag(prizeFlag(g.id)) - 1];
  if (owed) {
    if (owed.item) giveItem(items, owed.item, owed.count);
    if (owed.rupees) addRupees(owed.rupees);
    log.info(`minigames: ${g.id}: the prize still owed given at once, before this win's`);
  }
  setFlag(prizeFlag(g.id), n);
  won.emit({ minigame: g.id, prize: n });
  log.info(`minigames: ${g.id}: prize ${n} owed, its host's talk gives it`);
  return true;
};

/** A round of the minigame `id` started (the campaign's talk, after a yes to its host's question); `host` the key of
 *  its host's actor where Link is, which throws the targets out when the minigame says so. `null` once it is on, else
 *  why it could not start. */
export async function startRound(id: string, host?: string | null): Promise<string | null> {
  await laid;
  const g = minigames.find((m) => m.id === id);
  if (!g) return `no minigame "${id}" in data/minigames`;
  const why = cannotStart(g);
  if (why) return why;
  // (a host of the game's, its actor's name (`Npc_Zora_002`), has no talk of ours to name its key: it is found in the
  // map Link is in, by its file, the nearest to him. A throw with no such host here is refused, said, never thrown by
  // nobody)
  const game = g.host !== undefined && !ID.test(g.host) ? g.host : null;
  const key = host ?? (game ? gameHost(game) : null);
  if (g.throw && game && !key)
    return `its host ${game} (an actor of the game's) is not in this map near Link: nobody throws its targets out`;
  const actor = () => (key ? actorList({ key })[0]?.actor : undefined);
  void startDive(items, g, { host: actor, music: playMusic, sound: playSound, award }).catch((e: unknown) =>
    log.warn(`${g.id}: ${String(e)}`),
  );
  return null;
}

/** The key of the game's actor `file` in the map Link is in, the nearest to him when the map has it twice; null when
 *  the game lists none (another map, or asleep far from Link). */
function gameHost(file: string): string | null {
  const all = actorList({ file, limit: 8 });
  const p = all.length > 1 ? player.state()?.position : undefined;
  if (!p) return all[0]?.key ?? null;
  const far = (a: (typeof all)[number]): number =>
    a.position ? Math.hypot(a.position.x - p.x, a.position.z - p.z) : Infinity;
  return all.reduce((best, a) => (far(a) < far(best) ? a : best)).key;
}

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Minigames" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? (
        <Scroll>
          <MinigamesPage campaign={items} games={minigames} start={(id) => startRound(id)} />
        </Scroll>
      ) : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
void laid.finally(() => log.info("minigames: started"));
