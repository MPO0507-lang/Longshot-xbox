// Where a new game of the campaign begins, as its start says (data/start/start.json's `arrive`, game/mods/campaign-start/docs/start.md):
// the map group the game's New Game loads in place of Kokiri Forest is that map's (content.map's newGame). Read with
// a few lines of its own rather than the start submod's shared reader: the start names the maps (mapName), so maps
// importing the start would make the two depend on each other.

import files from "../data/files.ts";

import { type Json, dataDir, parsed } from "../data/read.ts";

/** A map's arrival point, as the start names it: `<map id>:<arrival>` (`emberfall:Gate`). */
const ARRIVAL = /^[a-z][a-z0-9]*(-[a-z0-9]+)*:[A-Za-z][A-Za-z0-9_]*$/;

/** The start's arrival: none when the campaign has no start, or its start names none (the start's own checks say
 *  more, in the campaign's content module). */
export function readBegin(read: (file: string) => string = files.textSync): { map: string; start: string } | undefined {
  const file = `${dataDir("start")}/start.json`;
  if (!files.exists(file)) return undefined;
  const arrive = (parsed(file, read(file)) as { [key: string]: Json }).arrive;
  if (typeof arrive !== "string" || !ARRIVAL.test(arrive)) return undefined;
  const [map, start] = arrive.split(":");
  return { map, start };
}
