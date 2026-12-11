// The start submod's entry: the start read from the campaign's data (data/start/start.json), its skips handed to the
// game at once (a new game begun at once still skips the opening), then the beginning kept (runtime.ts).

import * as log from "longshot/log";

import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";

import { applyStart, hereIn, holdForHour, startBeginning, travelTo } from "./runtime.ts";
import { START_DIR, readStart } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/start.js";

anchoredAtData();

const read = await loadData([dataDir(START_DIR), dataDir(ITEMS)]);
const start = readStart(read);
// (a tier of the campaign's given as a playthrough begins is the items mod's to make: with none the start asks, by name)
const campaign =
  start.gives.some((g) => g.item && /^[a-z]/.test(g.item)) &&
  there(MODS.items, "a tier of the campaign's given as a playthrough begins")
    ? readItems(read)
    : [];
applyStart(start);
holdForHour(start);
startBeginning(start, travelTo, hereIn(start), campaign);
log.info("start: started");
