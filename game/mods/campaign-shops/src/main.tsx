// The shops' runtime: each offer's hide flag kept up in play (sold out, or not on the shelf yet), and an offer paid
// for in its keeper's talk given (runtime.ts); and the debug page's Shops.

import * as log from "longshot/log";
import { Scroll, Window, mount, useState } from "longshot/ui";

import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { ITEMS, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { SHOPS, readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { ShopsPage } from "./debug.tsx";
import { startShops } from "./runtime.ts";

anchoredAtData();

const read = await loadData([dataDir(ITEMS), dataDir(SHOPS)]);
const items = readItems(read);
const shops = readShops(items, read);
startShops(items, shops);

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Mapmaking toolbox: Shops" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? <Scroll><ShopsPage items={items} shops={shops} /></Scroll> : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
log.info("shops: started");
