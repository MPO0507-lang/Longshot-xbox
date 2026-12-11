// The items' runtime: the tiers' meshes drawn over the game's items (look), their effects (halo, flames), their shots,
// the items figures give (amiibo), and the debug page's Items tab. The pickups system tells which of the game's items lying in a map stand for a tier
// (`lieAs`), so those are drawn in the tier's look too.

import * as log from "longshot/log";
import { Scroll, Window, mount, useState } from "longshot/ui";

import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";
import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { At, type Json, anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { startAmiibo } from "./amiibo.ts";
import { ItemsPage } from "./debug.tsx";
import { startFlames } from "./flames.ts";
import { startHalo } from "./halo.ts";
import { asTuned, startLooks, tune } from "./look.ts";
import { readMount } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import { startShots } from "./shots.ts";
import { startShows } from "./show.ts";
import { stage } from "./stage.ts";

anchoredAtData();

let lying: { readonly [file: string]: string } = {};

/** The game's items lying in the maps that stand for a tier (`Obj_<word>_StarIron` to `star-iron`): drawn in its look. */
export function lieAs(map: { readonly [file: string]: string }): void {
  lying = { ...map };
}

/** Fits an item's look by eye while the game runs (a dev eval: `load("system/campaign-items").fitMount(...)`):
 *  its mount in one place, `"drawn"` (in Link's hand) or `"sheathed"`, as its item.json writes one (`{ "pitch": -90,
 *  "offset": [0, 0, -0.2] }`), or null for the data's again. Until the game restarts; the values found go into the
 *  item's file. Returns the item's mounts as they now are, or a message why the mount was refused. */
export function fitMount(id: string, place: string, value: Json | null): string {
  const it = items.find((i) => i.id === id);
  if (!it) return `no item ${id}`;
  if (place !== "drawn" && place !== "sheathed") return 'place: wants "drawn" or "sheathed"';
  try {
    tune(id, place, value === null ? null : readMount(value, new At(`fitMount(${id}, ${place})`)));
  } catch (e) {
    return String(e);
  }
  const t = asTuned(it);
  const line = `${id}: drawn ${JSON.stringify(t.mount)}${t.sheathed ? `, sheathed ${JSON.stringify(t.sheathed.mount)}` : ""}`;
  log.info(`items: mount fitted: ${line}`);
  return line;
}

/** A scene's staging of an item's look (the scenes submod): hidden on Link or shown, its effects scaled (1 as its data
 *  has them: the blade's fire more ardent), reached over `over` seconds. */
export function stageLook(item: string, want: { hidden?: boolean; effects?: number; over?: number }): void {
  stage(item, want);
}

const read = await loadData([dataDir(ITEMS)]);
const items = readItems(read);
startHalo(items);
startAmiibo(items);
void startFlames(items);
await nextFrame();
void startLooks(items, () => lying);
void startShots(items);
startShows(items);

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Mapmaking toolbox: Items" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? (
        <Scroll>
          <ItemsPage items={items} />
        </Scroll>
      ) : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
log.info("items: started");
