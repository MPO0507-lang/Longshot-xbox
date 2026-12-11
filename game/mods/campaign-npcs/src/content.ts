// The NPCs' content module: each NPC of the campaign's data/npcs a copy of its look in every map of its day, scheduled
// there in a map of the game's (declare.ts), named by this mod (`M<word>_<GameId><k>`: shared/names.ts). An NPC with a
// dialog (data/npcs/<id>/dialog.json) talks through its dialog's talk, the row the campaign's dialogs make by its name.

import files from "longshot/files";
import * as log from "longshot/log";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame, there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readSeeks } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/seek.js";
import { NPCS, checkMoves, checkSeeks, readNpcs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { showRow, talkRow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { readBegin } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/begin.js";
import { placesOf, setPlaces, setWalkPaths, walksOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { laidIn, readMaps } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { has } from "longshot";

import { declareNpcs, declareTaken } from "./declare.ts";

anchoredAtData();
// (the campaign's maps laid out as the maps submod lays them: an NPC placed in one stands where the map lies in the game)
// (each sibling is optional: what is off without it is said once here, and an NPC that asks for it is refused by name
// as it is read. No maps mod: no map of the campaign's is read, the NPCs are placed in the game's own maps alone)
const { pickups, shops } = laidIn();
const maps = there(MODS.maps, "an NPC in a map of the campaign's") ? readMaps(pickups, shops) : [];
// (the start is asked only for the map the maps are laid out from: with no map read, it is not read here)
setPlaces(placesOf(maps, maps.length ? readBegin()?.map : undefined));
setWalkPaths(walksOf(maps));
const seeks = there(MODS.minigames, "an NPC hiding in a seek") ? readSeeks() : [];
const npcs = readNpcs({ seeks });
checkSeeks(seeks, npcs);
// (an NPC the runtime moves between places walks there: never a jump)
checkMoves(npcs);
// (a talk and a show are rows the dialogs mod makes of an NPC's dialog.json: without it, none is named, and the NPC
// stands and walks, and says nothing)
const withDialog = npcs.filter((n) => files.exists(`${dataDir(NPCS)}/${n.id}/dialog.json`));
const talks = Object.fromEntries(
  (withDialog.length && there(MODS.dialogs, "an NPC's talk (its dialog.json)") ? withDialog : []).map(
    (n) => [n.id, talkRow(n.id)] as const,
  ),
);
// (an NPC whose dialog answers an item shown (a trigger's `when.shown`): its show, the row the dialogs make beside its
// talk, played by the game when Link shows it the item)
// (only looked into: the dialogs submod reads and checks the dialog, and refuses one that is not JSON, by its file;
// here such a one is said and read as holding nothing, so it stops nothing of the NPCs)
const dialogOf = (id: string): { triggers?: unknown; while?: unknown } | null => {
  const file = `${dataDir(NPCS)}/${id}/dialog.json`;
  try {
    return JSON.parse(files.textSync(file)) as { triggers?: unknown; while?: unknown } | null;
  } catch (e) {
    log.warn(`npcs: ${file} is not JSON (${String(e)}): no show and no flag of it read here`);
    return null;
  }
};
const dialogs = new Map(Object.keys(talks).map((id) => [id, dialogOf(id)] as const));
const shows = Object.fromEntries(
  Object.keys(talks)
    .filter((id) => {
      // (one that is not as it should be answers no show here)
      const d = dialogs.get(id) ?? null;
      const triggers: readonly unknown[] = Array.isArray(d?.triggers) ? d.triggers : [];
      return triggers.some((t) => (t as { when?: { shown?: unknown } } | null)?.when?.shown !== undefined);
    })
    .map((id) => [id, showRow(id)] as const),
);
// (a taken character whose dialog is said under a flag (its `while`): its own game talk answers while the flag is
// clear, on a day of ours too (Longshot copies it there), so it is not bound for good; only looked into, as above)
const under = new Set(
  Object.keys(talks).filter((id) => {
    const d = dialogs.get(id) ?? null;
    return typeof d?.while === "string";
  }),
);
const copies = declareNpcs(npcs, talks, shows);
// (the characters the game placed, taken where they stand: what each file states. A taken character's talk is bound by
// the dialogs mod (Longshot's changeActor talk): with both in this game its own talk is not what answers on its day)
// (asked without a word: the dialogs mod says what is off without Longshot's feature; it is no dependency of this mod)
const binds = inGame(MODS.dialogs) && has("content.changeActor.talk");
const taken = declareTaken(npcs, (id) => binds && id in talks && !under.has(id));
const tookDay = Object.values(taken).filter((t) => t.day).length;
const movedIn = Object.values(taken).filter((t) => t.placements).length;
log.info(
  `npcs: ${npcs.length} NPCs, ${Object.values(copies).reduce((n, m) => n + Object.keys(m).length, 0)} copies placed, ${Object.keys(talks).length} talking through their dialogs, ${Object.keys(shows).length} answering an item shown` +
    (Object.keys(taken).length
      ? `; ${Object.keys(taken).length} of the game's own taken (${tookDay} with a day of ours${movedIn ? `, ${movedIn} with placements changed` : ""})`
      : ""),
);
