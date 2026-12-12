// Raised Pots' content module: at the start, a typed patch of each map file the entry read pots from, lifting each pot
// by RAISE. The ids and positions are the player's own game's, kept by the entry in an earlier session
// (remembered): none is in this file. Before the entry has run once, it patches nothing.

import { patch, remembered } from "longshot/content";
import log from "longshot/log";

import { KEY, type Pot } from "./pots.ts";

/** How far up each pot goes, in the map's units. */
const RAISE = 60;

const pots = (remembered(KEY) ?? []) as readonly Pot[];
const byFile = new Map<string, Pot[]>();
for (const pot of pots)
  byFile.set(pot.file, [...(byFile.get(pot.file) ?? []), pot]);
for (const [file, list] of byFile) {
  patch({
    target: file,
    description: `${list.length} pots raised`,
    // (Translate/1: the height; a number keeps the type the file gives it)
    placements: list.map((p) => ({ op: "set", hash: `0x${p.id}`, path: "Translate/1", value: p.position[1] + RAISE })),
  });
}
log.info(`content: ${pots.length} pots raised`);
