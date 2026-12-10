// The start submod's entry: the start read from the campaign's data (data/start/start.json), its skips handed to the
// game at once (a new game begun at once still skips the opening), then the beginning kept (runtime.ts).

import * as log from "longshot/log";

import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";

import { applyStart, hereIn, holdForHour, startBeginning, travelTo } from "./runtime.ts";
import { START_DIR, readStart } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/start.js";

anchoredAtData();

const start = readStart(await loadData([dataDir(START_DIR)]));
applyStart(start);
holdForHour(start);
startBeginning(start, travelTo, hereIn(start));
log.info("start: started");
