# Mapmaking toolbox: Shops

`system/campaign-shops`, one of Longshot's Mapmaking toolbox system mods: the campaign's shops (`data/shops/<id>/shop.json`,
format `flame.shop/1`). It is anchored at the campaign's `data/` (`anchor = "data"`), so another campaign can carry it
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
| debug page | "Mapmaking toolbox: Shops": each offer, what is left, and whether it is offered, read from the game while the page is open |

What the start refuses, in words, with the file and the field (`game/campaign-lib/src/shops/shop.ts`,
`catalog.ts`): a field the structure does not have, two shops of one id, an offer's item in lower case that is no tier
of the campaign's items, a shelf without its game keeper or its map, a shelf's offer without its goods and slot, a
talk's fields on a shelf (`greeting`, `lines`) and a shelf's on a talk (`goods`, `slot`, `tag`), a greeting or a line
that does not fit the message box, a price line without `{item}` and `{price}`, a file that is not JSON.
(`Longshot.exe mod check` does not read a campaign's data: these are said as the game starts, in its log, and by the
mod's tests.)

Permissions (why each: the campaign's `REVISIT.md`): `content.add` (the sale flags), `items.read` and `items.grant`
(what Link holds for an offer's `needs`, a purchase at a shelf heard, what was bought given), `state.read` and
`state.write` (the sale flags read and kept, a shelf's prices handed to the game), `actors.read` (the shelf's keeper
found by Link), `storage` (the flags' reader hears a save's load), `ui.window` and `ui.settings` (the debug page).

The talk takes the rupees itself. It needs the flags submod (`system/campaign-flags`): `requires` and the stock
are campaign flags.

What other mods use of it is its shared code, `game/campaign-lib/src/shops/` (in the campaign's package, vendored): they import it as
`@longshot/campaign-lib/shops/<file>` and run it as their own. What it uses of the campaign's other libraries it imports the
same way (`@longshot/campaign-lib/data/read`, `flags/client`, `items/...`), each a
dependency in its mod.toml.
`Longshot.exe mod test game/mods/campaign-shops` runs its tests: with no campaign (`test/alone.test.ts`), with a small campaign of
its own (`test/fixture`), the structure's rules over made-up shops (`test/review.test.ts`), and Flame of Hope's shops
with the campaign beside it (`test/shops.test.ts`, `test/campaign.ts`; skipped out of the campaign). The sale's talk
itself is tested with the dialogs (`game/mods/campaign-dialogs/test/sale.test.ts`) and in the campaign (`test/shops.test.ts` at its
root).
