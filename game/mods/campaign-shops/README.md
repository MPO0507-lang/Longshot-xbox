# Mapmaking toolbox: Shops

`system/campaign-shops`, one of Longshot's Mapmaking toolbox system mods: the campaign's shops (`data/shops/<id>/shop.json`,
format `flame.shop/2`). It is anchored at the campaign's `data/` (`anchor = "data"`), so another campaign can carry it
over its own `data/shops`.

**For another campaign.** The code names no shop, keeper, item or map: every shop is the campaign's data
(`data/shops/`), and a campaign with no `data/shops` has none (the mod starts and keeps nothing; installed with no
campaign at all, it says so once in its log). The Ember Forge and the Goron Stall named in these pages are Flame of
Hope's two shops, there as examples. A keeper's words in its sale are its shop's data too (`lines`, each in the
campaign's languages); the words a shop does not give are built in, in English and French
(`game/campaign-lib/src/shops/sale.ts` `DEFAULT_LINES`). The names that hold `magicbean/flame-of-hope` are this
copy's ids.

A keeper sells in its own talk, the game's way (the dialogs make that talk: `game/mods/campaign-dialogs/src/sale.ts`, with the
shop's own lines). The talk names this submod's flags by its id, so the submod:

| | |
|---|---|
| content (`src/content.ts`) | declares each offer's sale flags: `Hide<s>n<k>` (its answer hidden) and `Bought<s>n<k>` (paid for), `s` the shop's place among the campaign's, `k` the offer's |
| runtime (`src/runtime.ts`) | in play, keeps each hide flag up (sold out, or a flag of `requires` not set), and gives an offer once its bought flag goes up (the game's own item get), counting its stock in the campaign flag `:sold.<shop>.<k>` |
| runtime, a shelf (`way: "shelf"`) | the game's own shop, placed by the maps submod where the map's scene lays it (`game/campaign-lib/src/shops/shelf.ts`): keeps each goods' flag (`OnShelf<Shop><k>`, its Presence: on while offered) and its sold-out board's (`SoldOut<Shop><k>`); hands the offers' prices to the game once Link is at the keeper (`rules.prices`, that map only: needs `actors.read`); counts a purchase there (the game's item get, `bought`) in `:sold.<shop>.<k>` |
| content and runtime, a game shop (`way: "game"`) | one of the game's own shops changed in place, only what its file states: the goods set out at a placement in place of the game's (a placement patch of the map's file that holds it, its static one unless the offer's `layer` says dynamic, `content.patch`), the goods' prices handed to the game at the start (`rules.prices`, in the shop's map). A file that only names a shop changes nothing. A goods placement on the shelf only under flags (`requires`): taken away as the map loads while one is clear (`read.placements`, `actors.despawn`, the shared keeper). Its stock is not yet (phase C) |
| debug page | "Mapmaking toolbox: Shops": each offer, what is left, and whether it is offered, read from the game while the page is open |

What the start refuses, in words, with the file and the field (`game/campaign-lib/src/shops/shop.ts`,
`catalog.ts`): a field the structure does not have, two shops of one id, an offer's item in lower case that is no tier
of the campaign's items (or any tier when the items mod is not in the game), a shelf when the maps mod is not in the
game, a shelf without its game keeper or its map, a shelf's offer without its goods and slot, a
talk's fields on a shelf (`greeting`, `lines`) and a shelf's on a talk (`goods`, `slot`, `tag`), a greeting or a line
that does not fit the message box, a price line without `{item}` and `{price}`, a file that is not JSON.
(`Longshot.exe mod check` does not read a campaign's data: these are said as the game starts, in its log, and by the
mod's tests.)

Permissions (why each: the campaign's `REVISIT.md`): `content.add` (the sale flags), `items.read` and `items.grant`
(what Link holds for an offer's `needs`, a purchase at a shelf heard, what was bought given), `state.read` and
`state.write` (the sale flags read and kept, a shelf's prices handed to the game), `actors.read` (the shelf's keeper
found by Link), `storage` (the flags' reader hears a save's load), `ui.window` and `ui.settings` (the debug page).

The talk takes the rupees itself.

**Its code** is in `.src/`, with its comments: edit it there, then run `python3 -I tools/vendor.py` at the campaign's
root, which writes `src/` (what ships, what the game loads and the tests import) from it without the comments,
then formatted (`mod format`). Never edit `src/` by hand. A `src/` file named on this page is the same file in `.src/`.

## Works alone / with

The mod reaches two others, the flags and the items, and names both optional (`"? <id> >= 0.1.0"`). Two more reach
it, and it never sells by itself: a `talk` shop is sold in a talk the dialogs mod makes of this mod's shops, a
`shelf` shop is laid out in a campaign map by the maps mod. With no other system mod in the game it starts with no
fault, keeps a talk shop's flags and gives what is bought.

| Sibling | What it adds | Without it |
|---|---|---|
| flags (`system/campaign-flags`) | an offer's `stock` counted with the playthrough (`:sold.<shop>.<k>`); an offer's `requires` of a campaign flag | A purchase is given and **not counted: a stock never runs out**. An offer that requires a campaign flag is never on the shelf (the flag reads unset); one that requires a flag of the game's own is as ever. No file is refused. Said once: `flags is not here: ...` and `shops: no flags mod: a purchase is not counted ...` |
| items (`system/campaign-items`) | an offer of a tier of the campaign's items (`"item": "ember-blade-1"`) | **A shop of the game's own items (`"item": "Item_DekuNut"`) sells as ever**: the game's items are given by the game's own grant and need no items mod. **An offer of a tier is refused by name** as the game starts: `shops/<id>/shop.json at offers[0].item: asks for the tier "giants-knife" (...): the items mod (<its id>) is not in this game`. The campaign's items are not read. Said once: `items is not here: an offer of a campaign tier is off` |
| maps (`system/campaign-maps`; it reaches this mod, not the other way) | a `shelf` shop: the game's own shop laid out in a campaign map | Talk shops only. **A shop with `"way": "shelf"` is refused by name**: `shops/<id>/shop.json at way: asks for a shelf laid out in a campaign map (...): the maps mod (<its id>) is not in this game` |
| dialogs (`system/campaign-dialogs`; it reaches this mod) | a `talk` shop's sale: the keeper's talk, which asks, takes the rupees and raises the offer's bought flag | A talk shop is read and its flags are kept, and no talk sells it: nothing raises a bought flag. Not refused (the file asks nothing this mod lacks); said once: `dialogs is not here: selling in a keeper's talk (...) is off` |
| npcs | a keeper that is an NPC of the campaign's (`"keeper": "smith"`) | This mod does not reach it: the keeper is the dialogs' and the NPCs' to find. A keeper that is one of the game's own actors (`"keeper": "Npc_Goron_011_Shop_Child"`) needs no NPCs mod |

What other mods use of it is its shared code, `game/campaign-lib/src/shops/` (in the campaign's package, vendored): they import it as
`@longshot/campaign-lib/shops/<file>` and run it as their own. What it uses of the campaign's other libraries it imports the
same way (`@longshot/campaign-lib/data/read`, `flags/client`, `items/...`), each a
dependency in its mod.toml.
`Longshot.exe mod test game/mods/campaign-shops` runs its tests: with no campaign (`test/alone.test.ts`), with a small campaign of
its own (`test/fixture`: a shelf), without each sibling and truly alone (`test/siblings.test.ts`, with
`test/fixture-talk`: a talk shop of the game's items, and `test/fixture-tier`: an offer of a tier), the structure's
rules over made-up shops (`test/review.test.ts`), and Flame of Hope's shops
with the campaign beside it (`test/shops.test.ts`, `test/campaign.ts`; skipped out of the campaign). The sale's talk
itself is tested with the dialogs (`game/mods/campaign-dialogs/test/sale.test.ts`) and in the campaign (`test/shops.test.ts` at its
root).
