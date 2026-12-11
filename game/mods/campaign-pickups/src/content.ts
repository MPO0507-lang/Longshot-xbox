// The pickups' content module: each pickup of the campaign's data/pickups a copy of the game's piece of heart, made at
// the game's start (declare.ts).

import * as log from "longshot/log";

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { ITEMS_MOD, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readAllPickups } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { TIERS, copyOfTaken, declarePickups, tiersOf } from "./declare.ts";

anchoredAtData();
// (the campaign's items are read for the pickups that give a tier: with no items mod in the game no tier is made, so
// none is read, and a pickup that gives one is refused by name)
const items = there(ITEMS_MOD, TIERS) ? readItems() : [];
// (what a pickup gives is checked against the items: a tier there is, or an item of the game's)
const { placed, taken } = readAllPickups(undefined, new Set(items.flatMap((it) => it.tiers.map((t) => t.id))));
// (one of the game's taken: a copy only when its gift has the campaign's words; one that gives the item itself, or
// only names the game's, declares nothing here: its gift is the runtime's reward, rules.rewards)
const pickups = [...placed, ...taken.flatMap((t) => copyOfTaken(t) ?? [])];
// (a pickup that gives a tier is copied from the game's item the tier is, takes over or is built on: the game copies
// no mod's item; and drawn by the tier's mesh when it has one: the game's model shrunk to nothing, as the tier's own
// item is; by the tier's own model when it is drawn as one)
const of = tiersOf(items);
const made = declarePickups(pickups, of.tiers, of.meshed, of.models);
log.info(`Mapmaking toolbox: Pickups: ${Object.keys(made).length} pickups made`);
if (taken.length)
  log.info(
    `pickups: ${taken.length} of the game's taken (${taken.filter((t) => t.gives !== undefined).length} give another thing)`,
  );
