// The scenes' runtime: the campaign's cutscenes (data/scenes), each played once its flag rises in its map, the camera
// and the controller the scene's for its shots (runtime.ts). The maps submod hands it the maps as laid out (its export
// `laid`, shared/laid.ts) for where each map lies and which one Link is in; a shot's NPC is found by its actor, the NPCs spawned where
// Link is told to it by the mod that spawns them (the NPCs mod's event "here"; `npcsHere` for another's).

import { list as actorList } from "longshot/actors";
import * as game from "longshot/game";
import { state as gameState } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";
import settings from "longshot/settings";

import { event } from "longshot/mods";
import { skips as gameSkips } from "longshot/rules";
import { type Feature, has } from "longshot";

import { type Cinematic, readCinematic } from "../vendor/@longshot/campaign-lib@0.1.0/dist/cinematics/cinematic.js";
import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { reach } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/reach.js";
import { missing, there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { flagsKept, flagsReady, getFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { campaignMap, inMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { anchoredAtData, dataDir, parsed } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { type Laid, useMapsLaid, whereLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import { startScenes } from "./runtime.ts";
import { skipPromptOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/skip.js";
import { SCENES, endFlag, readScenes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/scene.js";

anchoredAtData();
const ITEMS_MOD = MODS.items;

/** The campaign's NPCs spawned where Link is: each one's actor key, as the mod spawning them last told. */
let npcKeys: { readonly [npc: string]: string } = {};

/** The campaign's NPCs spawned where Link is now, by id: their actor keys (the actors' list's). Another mod's call:
 *  the one that spawns them tells each change, so a shot's NPC plays and moves. */
export function npcsHere(keys: { [npc: string]: string }): void {
  npcKeys = { ...keys };
}
// (the NPCs mod tells them itself, at each change: its event "here"; and is asked once, for what it told before this
// mod heard. With no NPCs mod in the game no NPC is told, and a shot that plays one finds none)
event<{ keys: { [npc: string]: string } }>(`${MODS.npcs}:here`).on(({ keys }) => npcsHere(keys));
if (there(MODS.npcs, "an NPC in a shot")) {
  void reach<{ here?(): Promise<{ [npc: string]: string }> }>(MODS.npcs, "an NPC in a shot")
    .then((lib) => lib?.here?.())
    .then((keys) => void (keys && !Object.keys(npcKeys).length && npcsHere(keys)))
    .catch(() => undefined);
}

const read = await loadData([dataDir(SCENES), dataDir(ITEMS)]);
// (the scenes' NPCs and maps are checked against the campaign's by its content module)
const scenes = readScenes(read);
// (each scene's cinematic, read once and kept: after the start, one a frame (below: a long one is thousands of
// numbers), so a fault in one is said at the game's start and not as its scene begins in play; a tier's mesh for a
// cinematic's props)
const cinematics = new Map<string, Cinematic | null>();
function cinematicOf(s: (typeof scenes)[number]): Cinematic | undefined {
  if (!s.cinematic) return undefined;
  if (!cinematics.has(s.id)) {
    try {
      const c = readCinematic(s.cinematic.file, parsed(s.cinematic.file, read(s.cinematic.file)));
      // (as a shot's `sets`: the scene's own flags are the scenes', never its timeline's)
      // (a prop is a tier of the campaign's items drawn by its mesh, which the items mod makes: with none in the game
      // the cinematic asks, and its scene does not play)
      if (c.props.length && !there(ITEMS_MOD, "a campaign item shown in a cinematic"))
        throw new Error(
          `${s.cinematic.file} at props[0].item: ${missing(ITEMS_MOD, `the tier "${c.props[0].item}" shown`)}`,
        );
      const own = c.events.find((e) => "set" in e && (`:${e.set}` === s.starts || e.set === s.seen));
      if (own && "set" in own)
        throw new Error(`${s.cinematic.file}: its timeline sets ${own.set}, the scene's own starts or seen flag`);
      cinematics.set(s.id, c);
    } catch (e) {
      log.error(`scenes: ${s.id}: its cinematic: ${String(e)}`);
      cinematics.set(s.id, null);
    }
  }
  return cinematics.get(s.id) ?? undefined;
}
const meshes = new Map<string, string>();
// (each sibling is optional: what is off without it is said once. No items mod: the campaign's items are not read)
for (const it of there(ITEMS_MOD, "a campaign item shown in a cinematic") ? readItems(read) : [])
  for (const t of it.tiers) {
    const m = t.mesh ?? it.mesh;
    if (m) meshes.set(t.id, m);
  }
/** The items submod's export: an item's look on Link staged by a cinematic. */
type ItemsLib = { stageLook(item: string, want: { hidden?: boolean; effects?: number; over?: number }): Promise<void> };
// (the maps as the maps submod laid them out: where each lies in the game, which one Link is in)
let laid: Laid | null = null;
const mapsRead = useMapsLaid("a scene in a map of the campaign's").then(
  (l) => void (laid = l),
  (e: unknown) => log.warn(`scenes: the maps not read: ${String(e)}`),
);

/** The hidden run setting naming the scenes a run skips (`system/campaign-scenes:skip=intro`). */
const SKIP = "skip";
const openSkip = skipPromptOf(game, (f) => has(f as Feature));

// (the game's cutscenes a scene's file skips by name, opt-in a file at a time (its `skips`): each said in the log, as
// rules.skips asks, so a run that hangs on one names it)
for (const s of scenes)
  for (const name of s.skips) {
    if (!has("rules.skips")) {
      log.warn(`scenes: ${s.id}: this Longshot skips none of the game's events (rules.skips): ${name} plays`);
      continue;
    }
    try {
      gameSkips.add({ event: name });
      log.info(`scenes: ${s.id} skips the game's event ${name} (its file's skips)`);
    } catch (e) {
      log.warn(`scenes: ${s.id}: the game's event ${name} not skipped: ${String(e)}`);
    }
  }

// (the game's cutscenes a scene ends early under a campaign flag: the flow reads the game's flags alone, so this mod's
// own content flag stands for the campaign's (the content module's `endFlag`), kept equal to it while in play)
const ends = scenes.flatMap((s) =>
  s.ends.flatMap((e, k) => (e.while.startsWith(":") ? [{ campaign: e.while, own: `:${endFlag(s, k)}` }] : [])),
);
if (ends.length) {
  let look = 0;
  let said = false;
  game.update.on((e) => {
    look -= e.dt;
    if (look > 0) return;
    look = 0.25;
    const st = gameState();
    if (st.mode !== "play" || st.loading || !flagsReady()) return;
    try {
      for (const x of ends) {
        const want = getFlag(x.campaign) !== 0 ? 1 : 0;
        if (Number(game.flags.get(x.own)) !== want) game.flags.set(x.own, want);
      }
    } catch (err) {
      if (!said) log.warn(`scenes: the flags that end the game's cutscenes not kept: ${String(err)}`);
      said = true;
    }
  });
}
if (!openSkip) log.info("scenes: this Longshot has no game.skipPrompt: the scenes play unskippable");

startScenes(scenes, {
  // (the campaign map Link is in, as the maps mod laid them; else the game's own map he is in, when a scene plays there)
  here: () =>
    (laid ? whereLaid(laid, gameState().map, player.state()?.position) : undefined) ??
    scenes.find((s) => !campaignMap(s.map) && inMap(gameState().map, s.map))?.map,
  keyOf: (id) => npcKeys[id],
  actorOf: (id) => {
    const key = npcKeys[id];
    return key ? actorList({ key })[0]?.actor : undefined;
  },
  link: () => actorList({ type: "Player", limit: 1 })[0]?.actor,
  // (the run's skips: the hidden `skip`, scene ids apart by spaces or +, set by LONGSHOT_SET alone and never kept)
  skips: (scene) =>
    String(settings.get(SKIP) ?? "")
      .split(/[\s+]+/)
      .includes(scene.id),
  // (the player's skip: the game's own prompt and input, Longshot's game.skipPrompt; a build without it plays every
  // scene unskippable)
  ...(openSkip ? { openSkip } : {}),
  // (a scene of one of the game's events: Longshot's game.playEvent, its starter an actor's key)
  ...(has("game.playEvent")
    ? {
        playEvent: (name: string, starter?: string) =>
          game.playEvent(name, starter ? { starter } : undefined) as Promise<{ played: boolean; why?: string }>,
      }
    : {}),
  cinematicOf,
  meshOf: (tier) => meshes.get(tier),
  stageLook: (item, want) => {
    // (a look the items submod refuses, or that mod not there, is said: never a rejection nothing hears)
    void reach<ItemsLib>(ITEMS_MOD, "an item's look staged by a cinematic")
      .then((lib) => lib?.stageLook(item, want))
      .catch((e: unknown) => log.warn(`scenes: the items' looks not staged: ${String(e)}`));
  },
});
// (a scene starts on a campaign flag: with no flags mod in the game none is ever set, and no scene plays)
if (!flagsKept() && scenes.length) log.info("scenes: no flags mod keeps the flag a scene starts on: no scene plays");
void mapsRead.finally(() => log.info(`scenes: ${scenes.length} read; started`));
// (the cinematics checked now, one a frame: a faulty one is said here, in the log at the start)
void (async () => {
  for (const s of scenes) {
    if (!s.cinematic) continue;
    await nextFrame();
    cinematicOf(s);
  }
})();
