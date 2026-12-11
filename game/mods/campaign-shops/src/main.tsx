// The shops' runtime: each offer's hide flag kept up in play (sold out, or not on the shelf yet), and an offer paid
// for in its keeper's talk given (runtime.ts); and the debug page's Shops.

import * as log from "longshot/log";
import { Scroll, Window, mount, useState } from "longshot/ui";

import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { inGame, there } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { ITEMS, ITEMS_MOD, readItems } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/catalog.js";
import { SHOPS, readShops } from "../vendor/@longshot/campaign-lib@0.1.0/dist/shops/catalog.js";
import { ShopsPage } from "./debug.tsx";
import { TALKS } from "./off.ts";
import { startShops } from "./runtime.ts";

anchoredAtData();

// (with no items mod in the game: no tier is made, the campaign's items are not read, and an offer of one is refused
// by name as the shops are read. Asked with no line here: the content module has said it once)
const tiers = inGame(ITEMS_MOD);
const read = await loadData([...(tiers ? [dataDir(ITEMS)] : []), dataDir(SHOPS)]);
const items = tiers ? readItems(read) : [];
const shops = readShops(items, read);
// (a keeper's sale is a talk the dialogs mod makes of this mod's shops: with no dialogs mod a talk shop's flags are
// kept and nothing raises them. Not refused: the shop asks nothing of this mod that it lacks; said once)
if (shops.some((s) => s.way === "talk")) there(MODS.dialogs, TALKS);
startShops(items, shops);

function Debug() {
  const [open, setOpen] = useState(false);
  return (
    <Window title="Mapmaking toolbox: Shops" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? (
        <Scroll>
          <ShopsPage items={items} shops={shops} />
        </Scroll>
      ) : null}
    </Window>
  );
}
mount(<Debug />, { surface: "debug" });
log.info("shops: started");
