// The pickups' content module: each pickup of the campaign's data/pickups a copy of the game's piece of heart, made at
// the game's start (declare.ts).

import * as log from "longshot/log";

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { ITEMS_MOD, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { readPickups } from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";
import { TIERS, declarePickups, tiersOf } from "./declare.ts";

anchoredAtData();
// (the campaign's items are read for the pickups that give a tier: with no items mod in the game no tier is made, so
// none is read, and a pickup that gives one is refused by name)
const items = there(ITEMS_MOD, TIERS) ? readItems() : [];
// (what a pickup gives is checked against the items: a tier there is, or an item of the game's)
const pickups = readPickups(undefined, new Set(items.flatMap((it) => it.tiers.map((t) => t.id))));
// (a pickup that gives a tier is copied from the game's item the tier is, takes over or is built on: the game copies
// no mod's item; and drawn by the tier's mesh when it has one: the game's model shrunk to nothing, as the tier's own
// item is; by the tier's own model when it is drawn as one)
const of = tiersOf(items);
const made = declarePickups(pickups, of.tiers, of.meshed, of.models);
log.info(`Mapmaking toolbox: Pickups: ${Object.keys(made).length} pickups made`);
