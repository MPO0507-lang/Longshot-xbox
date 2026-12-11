// The campaign's edits of the game's own maps (data/mapedits: docs/mapedit.md), declared by the content part: apart, so
// tests take it without running the content part.

import { map, patch } from "longshot/content";
import * as log from "longshot/log";

import { type MapEdit, patchesOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/mapedit.js";

/** A map made of one of the game's own (content.map's `from`: Longshot's docs/modding/content.md, "A game map's
 *  copy"). Not in every Longshot yet (its branch feat/map-from, 2026-12-08), so not in this API's types: named here. */
type MapFrom = { readonly id: string; readonly from: string };
type Make = (def: Parameters<typeof map>[0] | MapFrom) => string;

/** The campaign's edits of the game's own maps (data/mapedits: docs/mapedit.md): each layer's changes a placement
 *  patch of that game map's file, or, with `as`, a map of the campaign's own made of the game map's files (content.map
 *  `from`) and the changes patches of its files. How many patches. */
export function declareMapEdits(
  edits: readonly MapEdit[],
  make: Make = map as Make,
  put: typeof patch = patch,
): number {
  let n = 0;
  const copy = (e: MapEdit): string => {
    try {
      return make({ id: e.as!, from: e.map });
    } catch (err: unknown) {
      // (a Longshot whose content.map makes no copy of a game map refuses the map for what it lacks: said for the edit)
      throw new Error(
        `data/mapedits/${e.id}: "as": "${e.as}" asks for a copy of the game's ${e.map}, which this Longshot did not make (content.map's from: ${String(err)})`,
      );
    }
  };
  for (const e of edits) {
    const own = e.as === undefined ? undefined : copy(e);
    for (const p of patchesOf(e, own)) {
      put(p);
      n += 1;
    }
    const changes = (["static", "dynamic"] as const).map((l) => `${e.ops[l].length} ${l}`).join(", ");
    log.info(
      own === undefined
        ? `maps: ${e.id} changes the game's ${e.map}: ${changes}`
        : `maps: ${e.id} makes ${own}, a copy of the game's ${e.map}: ${changes}`,
    );
  }
  return n;
}
