# Shop (`flame.shop/2`)

A shop: who keeps it, where it is, how it sells (its `way`) and its offers. Each offer is an item (a tier of the
campaign's items by its id, or the game's own item by its name), how many a purchase gives, its price, how many
purchases the shop has (kept with the playthrough) and the flags it waits for before it is on the shelf.

Two ways to sell: **`talk`** (the default), in the keeper's own talk ([below](#how-a-keeper-sells-in-its-talk-the-games-way));
**`shelf`**, the game's own shop: the game's shopkeeper behind a counter in one of the campaign's maps, its goods set
out on the shelf behind it, each looked at and bought the game's way ([below](#the-shelf-the-games-own-shop)).
And one way to change a shop the game already has, where the game placed it: **`game`**, only what the file states
(a goods' price, a goods set out in place of another): [below](#a-game-shop-changed-in-place).

The two examples are Flame of Hope's shops (the Ember Forge, kept by its smith, and the Goron Stall of its village):
another campaign writes its own in `data/shops/<id>/shop.json`, with the same fields.

```json
{
  "format": "flame.shop/2",
  "id": "ember-forge",
  "name": { "en": "The Ember Forge", "fr": "La Forge de braise" },
  "keeper": "smith",
  "greeting": "Steel for the brave, fire for the bold.",
  "offers": [
    { "item": "ember-blade-1", "price": 80, "stock": 1 },
    { "item": "Item_DekuNut", "count": 5, "price": 15 },
    { "item": "Item_Bomb", "count": 5, "price": 25, "requires": [":FlameBladeForged"] }
  ]
}
```

A shelf, Emberfall's Goron stall (`data/shops/goron-stall`):

```json
{
  "format": "flame.shop/2",
  "id": "goron-stall",
  "name": { "en": "The Goron Stall", "fr": "L'étal goron" },
  "way": "shelf",
  "keeper": "Npc_Goron_011_Shop_Child",
  "map": "emberfall",
  "offers": [
    { "item": "Item_Bomb", "goods": "Shop_BombBundle_01", "slot": 4, "tag": "Shop_Board_Bundle_05", "count": 5, "price": 25, "needs": ["Item_BombBag_Small"] },
    { "item": "Item_Bottle_RedPotion", "goods": "Shop_Bottle_RedPotion", "slot": 1, "price": 30, "stock": 1 },
    { "item": "Obj_Heart", "goods": "Shop_Heart", "slot": 0, "price": 10 }
  ]
}
```

## Fields

| Field | Type | | What |
|---|---|---|---|
| `format` | `"shop/2"`, a prefix before it or not | required | The structure and its version: bare, with the toolbox's word (`"flame.shop/2"`, as in these pages) or with your campaign's own prefix ([the format's prefix](../../../campaign-lib/docs/data.md#the-formats-prefix)) |
| `id` | id | required | The shop's id. A shelf shop's (`way: "shelf"`) names its flags (`OnShelf<Id><offer>`, `SoldOut<Id><offer>`: `goron-stall` makes `OnShelfGoronStall0`), which are 24 characters at most: 16 letters and digits besides the dashes (15 with more than 10 offers). The reader refuses a longer one, naming it |
| `name` | text | required | The shop's name (the debug page) |
| `way` | `"talk"`, `"shelf"` or `"game"` | `"talk"` | How it sells: in the keeper's talk, the game's own shelf in a campaign map, or one of the game's own shops changed in place ([below](#a-game-shop-changed-in-place)) |
| `keeper` | NPC id or game actor name | (a shelf: required) | Who keeps it: an NPC of the campaign (`smith`: it sells in its talk, below; its NPC file names the shop, `talk.shop`) or the game's own actor (`Npc_Kokiri`). A shelf's is the game's shopkeeper (`Npc_Goron_011_Shop_Child`): its own talk and list of goods sell; no NPC's talk may name a shelf |
| `map` | map name | (a shelf: required) | The map it is in; a shelf's is the campaign's map whose scene lays it out (`emberfall`: [map](../../campaign-maps/docs/map.md)'s `shelf` empties) |
| `greeting` | text | (not a shelf's) | What the keeper says before the question of its offers: broken into the message box's lines (46 characters each) at word boundaries, refused if it takes more than its 3 lines |
| `lines` | `{ line: text }` | the built-in lines (not a shelf's) | The keeper's own words in its sale, each a text in the campaign's languages ([below](#the-keepers-lines)); a line left out is the built-in one |
| `offers` | list of 1 to 32 offers | required | The shelf, in its order |

### An offer

| Field | Type | | What |
|---|---|---|---|
| `item` | tier id or game item name | required | What it sells: `ember-blade-1` (a tier of `data/items`, checked at the start) or `Item_DekuNut` |
| `name` | text | the tier's name; for a game item, its name made readable (`Deku Nut`) | What the keeper calls it in the question of the offers and its price's |
| `count` | 1 to 99 | 1 | How many a purchase gives |
| `price` | 0 to 999 | required | In rupees |
| `stock` | 1 to 999, or `null` | `null` | How many purchases the shop has in a playthrough (kept with it); `null`: as many as wanted |
| `requires` | list of flags | none | Flags that must be set for it to be on the shelf: the campaign's own (`:FlameBladeForged`) or the game's by name |
| `needs` | list of the game's items | none | Items Link must hold for it to be on the shelf: what carries it (`Item_NutBag_Small` for nuts, `Weapon_Range_Bow` for arrows). The game drops an item Link cannot carry, while its grant still says it was given (seen in a run, 2026-12-04: nuts with no nut bag) |
| `goods` | game actor name | a shelf's: required | The game's goods set out for it (`Shop_BombBundle_01`): what Link looks at and buys; its model, its name and words on the screen and what it gives are the game's |
| `slot` | 0 to 31 | a shelf's: required | Its place in the keeper's own list of goods (the game's `ShopItemIndex`; the Goron shopkeeper's 0 heart, 1 red potion, 2 bug, 3 Goron tunic, 4 to 7 bombs x5, x10, x20, x30); one offer a place |
| `tag` | game actor name | none | A shelf's: the game's tag set behind the goods (`Shop_Board_Bundle_05`: "x5") |

On a shelf `item` is what the game's item get of the goods gives (`Item_Bomb` for the bombs x5, `Item_Bottle_RedPotion`,
`Obj_Heart`): how a purchase there is known and counted, and what `needs` is about. `count` is said on the debug page only:
the goods give their own.

### The keeper's lines

What a keeper says in its sale is its shop's data: `lines`, each line optional, each a text in the campaign's
languages (`"Thanks!"`, or `{ "en": "Thanks!", "fr": "Merci !" }`), as the shop's `greeting` and its offers' names
are. A line the shop does not give is the built-in one, in English and French; a shop with no `lines` says them all.

| Line | Said | Built in (English) |
|---|---|---|
| `ask` | the question of its offers | "What will it be?" |
| `more` | that question's last answer, when more offers follow | "Something else" |
| `nothing` | that question's last answer, on the last offers | "Nothing" |
| `price` | an offer's price asked; `{item}` and `{price}` are where the offer's name (and "x5") and its price go, required in every language | "{item}: {price} rupees. Buy it?" |
| `yes`, `no` | the price's two answers | "Buy", "Don't buy" |
| `thanks` | once paid | "Thank you!" |
| `declined` | the answer no | "Maybe next time." |
| `short` | too few rupees | "You don't have enough rupees!" |
| `full` | no room in the pouch (a game item) | "You can't carry any more of that." |
| `bye` | nothing wanted | "Come again!" |

```json
"lines": {
  "ask": { "en": "What do you need, traveller?", "fr": "Que te faut-il, voyageur ?" },
  "price": { "en": "{price} rupees for {item}. Deal?", "fr": "{price} rubis pour {item}. Marché conclu ?" },
  "thanks": "Much obliged."
}
```

A sale is said in every language one of its texts is written in (its lines, its greeting, its offers' names), English
first: a text not written in one of them is said in English there. The lines said in the message box (`ask`, `thanks`,
`declined`, `short`, `full`, `bye`) must fit it (3 lines of 46 characters), and are refused at the start when they do
not; `price` is fitted once the name and price are in. Flame of Hope's forge writes all eleven in its file
(`data/shops/ember-forge/shop.json`), in English and French.

## How a keeper sells: in its talk, the game's way

No window: a keeper sells in the game's own talk, as the game's sellers do (Medigoron's knife, the bottle man, the bean
seller). After the keeper's dialog has said its lines (or at once when it has none to say):

1. Its `greeting`, then "What will it be?" (its line `ask`) with the game's question of up to four answers: three
   offers, then "Something else" (the next three) or, on the last, "Nothing" ("Come again!"). An offer sold out, or whose `requires`
   are not all set, is hidden (the game's `EventTriggerExcludeNextTalkChoice`, on a flag the runtime keeps).
2. An offer picked: its price set where the game's SimpleShop flow keeps it (`SimpleShop_Price`), the game's rupee
   display opened, and "Deku Nuts x5: 15 rupees. Buy it?" (Buy / Don't buy).
3. Buy: the game's checks of the purse (`EventQueryHasRuppe`) and, for a game item, of the pouch
   (`EventQueryCanAddToPorch`); the rupees taken (`EventTriggerAddGameDataIntToRupee`), the display closed, "Thank
   you!", then the item given by the game's own item get and the purchase counted with the playthrough. Don't buy,
   too few rupees, a full pouch: the display closed and the keeper's line for it, nothing taken.

## The shelf: the game's own shop

A shop of `way: "shelf"` is the game's own shop, as the Kokiri Shop and Goron City's are: the game's shopkeeper behind
a counter, its goods on the shelf behind it. The campaign's map lays it out (an empty `shelf = "<shop>"` where the keeper
stands, one `shelf = "<shop>/<k>"` where each offer's goods sit: [map](../../campaign-maps/docs/map.md)) and the maps place it as the game's maps
place theirs: the keeper linked to its goods (`ForSale`) and to the anchor where Link stands, each goods its place in the
keeper's list (`ShopItemIndex`) and its tag.

What Link does: he walks to the counter and talks to the keeper (A); the game's shop (its `DisplayShop` flow) turns the
view to the shelf, he picks goods with the stick and A, the keeper says what it is and asks; Buy: the game checks the
purse and the pouch, takes the rupees and plays its item get. All of it the game's own lines and screens.

What the campaign does (`game/mods/campaign-shops/src/runtime.ts`):

1. **On the shelf or not**: each goods is there only while its offer is offered (its `requires` set, its `needs` held,
   not sold out): the placement's Presence, on the campaign flag `OnShelf<Shop><k>` the runtime keeps. A sold-out offer's
   place gets the game's sold-out board (`Shop_Board_SoldOut`, flag `SoldOut<Shop><k>`).
2. **Prices**: once Link is at the keeper (within 6 m, in one of the campaign's maps), each offer's `price` is handed to
   the game for that map (`rules.prices`: by its goods, and by its item where no other offer sells it). A build without
   `rules.prices` leaves the goods' own prices (the bombs x5 35, the red potion 30, a heart 5).
3. **Stock**: a purchase there (the game's item get, reason `bought`, while Link is at the keeper) counts the first offer
   of that item with a stock left, in `:sold.<shop>.<k>`, as the talk's do.

| Part | Status |
|---|---|
| The shelf read and checked (`way`, `goods`, `slot`, `tag`; a shelf's keeper the game's, its map given, no greeting; one offer a slot) | Done: `game/campaign-lib/src/shops/shop.ts`; tested (`test/shops.test.ts`) |
| The game's shop placed from it in the campaign's map (keeper, anchors, goods, tags, sold-out boards, links, flags) | Done: `game/campaign-lib/src/maps/read.ts` `withShelves`; tested in the fake game (`test/shops.test.ts`, `game/mods/campaign-maps/test/maps.test.ts`) |
| Goods on the shelf while offered; prices handed over at the keeper; a purchase there counted | Done: `game/mods/campaign-shops/src/runtime.ts`; tested in the fake game (`game/mods/campaign-shops/test/shops.test.ts`); the fake game of this build has no `rules.prices` (the goods' own prices) |
| Emberfall's Goron stall (`data/shops/goron-stall`): bombs x5 (with the bomb bag), a red potion (one), a heart | In the scene (`data/maps/emberfall/make.py`, `stall`); in the game: next |

What a game run has to confirm: the game's keeper copied into a map of a mod's own sells through its own talk; its
goods stand on the shelf (static, on the shelves' invisible tops) and the shop's camera finds them; a goods whose
Presence is off leaves the keeper's shop working with the others; the goods' Presence follows its flag while the map is
loaded (or only at the next load); the price handed over is the one shown and paid.

| Part | Status |
|---|---|
| Read and checked at the start (each offer's tier is the campaign's) | Done: `game/campaign-lib/src/shops/shop.ts`, `catalog.ts`. A mistake is said as the game starts, in its log (`mod check` does not read a campaign's data) |
| The sale in its keeper's talk: the questions, the rupee display, the checks, the payment, in the shop's own lines | Done: `game/mods/campaign-dialogs/src/sale.ts` (in the keeper's talk flow, `game/mods/campaign-dialogs/src/declare.ts`), the lines from `game/campaign-lib/src/shops/sale.ts`; tested in the fake game (the campaign's `test/shops.test.ts`, the flow walked; `game/mods/campaign-dialogs/test/sale.test.ts`, the lines); in game: next |
| An offer hidden while sold out or not on the shelf; a purchase's item given and counted with the playthrough | Done: `game/mods/campaign-shops/src/runtime.ts`; tested in the fake game |
| The shops on the debug page (each offer: on the shelf, left, why not), followed while it is open | Done: `game/mods/campaign-shops/src/debug.tsx` |

## A game shop changed in place

A shop of `way: "game"` is one the game already has (the Kokiri Shop, the Bazaar), where the game placed it: the file
changes **only what it states**, while the campaign is played. Its keeper, talk, lines, list of goods and stock stay
the game's. A file that only names a shop (no offer, or offers with nothing stated) changes nothing.

```json
{
  "format": "flame.shop/2",
  "id": "kokiri-prices",
  "name": "The Kokiri Shop",
  "way": "game",
  "keeper": "Npc_Kokiri_001_Shop_Child",
  "map": "KokiriForest_Child",
  "offers": [
    { "goods": "Shop_Weapon_Shield_Deku", "item": "Weapon_Shield_Deku", "price": 20 },
    { "goods": "Shop_BombBundle_01", "placement": "0x1234567890abcdef" },
    { "goods": "Shop_DekuNut_05", "price": 25 }
  ]
}
```

(The bombs are set out at the place `0x1234567890abcdef`, where the game had its nuts x5 (`Shop_DekuNut_05`): that
place is priced by the offer of the nuts, the goods its keeper's list still names. The hash is made up: read a goods
placement's from your own game, with the catalog mod's `game_map.py` or
`read.placements`, which also gives the file it is in, its `layer`.)

| Field | Type | | What |
|---|---|---|---|
| `map` | a game map with its age (`KokiriForest_Child`) | required | The map the shop is in: its prices are that map's (by this name, with its age, as `state().map` names the map Link is in: a name without the age matches no map), its goods placements that map's (its static file, or its dynamic one by an offer's `layer`) |
| `keeper` | game actor name | none | The game's shopkeeper, for the debug page and your own reading |
| `giver` | placement hash (`0x...`) | none | The keeper's placement: the prices are that keeper's alone (a map with two shops) |
| `offers` | list of 0 to 32 | none | The goods it changes |

An offer of a game shop:

| Field | Type | | What |
|---|---|---|---|
| `goods` | game actor name | required | The game's goods (`Shop_Weapon_Shield_Deku`): what the shelf shows, priced by its name |
| `item` | game item name | none | What its item get gives (`Weapon_Shield_Deku`): priced by it too, where no other offer of the shop names it |
| `price` | 0 to 999 | the game's | Its price in rupees, in place of the game's (`rules.prices`, in the shop's map: at the keeper's `giver` when given). Not on an offer with a `placement`: it is not handed (the log says so), see "A swapped goods' price" below |
| `placement` | placement hash (`0x...`) | none | A goods placement of the shop's map where `goods` is set out **in place of** the game's goods there (its `Gyaml`: a Longshot placement patch). The place in the keeper's list (`ShopItemIndex`) and the tag stay the placement's |
| `layer` | `"static"` or `"dynamic"` | `"static"` | The map's file that holds `placement` (`read.placements` gives a placement's `layer`): the game's shops keep their goods in the static file (`<map>_Static.bcett.byml.zs`), so leave it out unless your placement is a dynamic one. Only with a `placement` |
| `requires` | list of 1 to 16 flags | none: always | Flags that must all be set for the goods at `placement` to be on the shelf (`":Name"` the campaign's, else the game's by its name): below, "Goods on the shelf only under flags". Only with a `placement` (for the game's own goods there, give its own name as `goods`) |

What to know:

- **Prices** are `rules.prices`, shared by several mods, an offer one mod's (Longshot's claim `items.prices`): a price
  another mod already has for the same offers, or every price while a mod holds the game's prices alone (a
  randomizer's shop: `items.prices` in its manifest's `claims`), keeps the game's price there, said in the shops mod's
  log; the shop's other prices are handed to the game. **Preview** in Longshot: the price shown being the one paid is
  for a run to confirm.
- **A shop of both ages** (one the game has in its child map and its adult map) is two maps: write one shop file for
  each (`KokiriForest_Child`, `KokiriForest_Adult`), each with its own placements and prices.
- **Goods swapped** take the place of the game's goods at that placement in every playthrough of your campaign. The
  swap is a patch of the map's file that holds the placement: the static one unless the offer's `layer` says dynamic
  (a content module cannot read the map to find it). A hash that file does not have makes Longshot refuse that patch,
  said in the game's log ("op 1 does not apply ... the file has no placement of that hash"): check the hash and its
  `layer`; nothing else of the map changes.
- **A swapped goods' price** is the price of the keeper's list at that placement's place (its `ShopItemIndex`), which
  still names the goods the game had there: Longshot's `rules.prices` reads the item of the keeper's list entry, not
  the goods set out. So a price stated by the swapped goods' name (or its item's) does not reach it, and it prices
  any other place of the shop whose list entry has that name. To price the place, state the price on an offer of the
  goods the game had there (its `goods` that name, no `placement`). Seen in the game (12-10): a heart set out at the
  Kokiri Shop's nuts place was priced neither by `Shop_Heart` nor by `Obj_Heart`, only by a rule of the whole map;
  `Shop_DekuStick` priced the stick's place. Not yet seen on a swapped place itself (the keeper of a new game sells
  only the shield): a run with the full shop is to confirm it. So the shops mod hands **no** price rule for an offer
  with a `placement`, by its goods or by its item (2026-12-11; before, it handed one by the swapped goods' name, which
  never reached the swapped place and could price another place of the shop): a `price` there is left out and the
  log says `<shop>: <goods> at <placement>: its price is not handed`.
- **Goods on the shelf only under flags** (`requires`, 2026-12-11): the goods at the offer's `placement` are there
  only once every flag is set. Longshot cannot give one of the game's placements a flag's Presence yet (the
  toolbox's Phase C item LA-6), so the shops mod keeps it at run time with the shared keeper
  (`game/campaign-lib/src/data/keep-presence.ts`): as the shop's map loads (the loading screen held until the
  playthrough's flags are read) the goods' actor (its file at its place, from `read.placements`) is taken away while
  a flag is clear (`actors.despawn`, nothing of the save written; the log: `shops: <shop> <goods> not there in <map>
  (by its flag): ...`); a flag set while Link is in the shop puts the goods out from the next load of the map. The
  keeper's own list entry for that place stays: **to confirm in a game run** how the keeper's shop takes a goods
  taken away (the place empty, its entry skipped or still shown). With no flags mod a campaign flag reads unset: the
  goods never come.
- **Not yet (phase C)**: a game shop's **stock** (an offer sold out after so many purchases) needs a count the game
  keeps per place; a `stock` on a game shop's offer is refused. Nor a sale of ours in a game keeper's talk: that
  replaces the whole talk (below).
- The shops mod holds `content.patch` for the swaps, `state.write` for the prices and the held loading screen, and
  `content.read` and `actors.remove` for the goods under flags.

## Modelled from the game

| Model | What it says |
|---|---|
| `test/model/shop/kokiri-shop.json` | The Kokiri Shop as a shelf: the Kokiri shopkeeper's eight goods by their places in his list, most set out once the Deku Tree's errand has begun (`requires`, the game's flag) |

**Not yet:**

- A game shop's stock and sold-out goods: phase C. Goods there only under a flag are `requires` (above), kept at run
  time until a game placement's Presence can be set by a patch (LA-6).
- A game keeper's shop and a sale of ours in one talk. A sale of ours in a game keeper's talk is made by taking him (an
  npc.json with `takes`, its `"talk": { "shop": "<a talk shop of yours>" }`) and giving him a dialog: **said under a
  flag** (the dialog's `while`, [dialog](../../campaign-dialogs/docs/dialog.md#a-taken-characters-talk-under-a-flag-while)), his
  talk sells yours while the flag is set and **his own game shop opens while it is clear** (Longshot's
  `content.changeActor.when`; without it the dialog is not given, his shop kept). Without `while`, the dialog and its
  sale **replace his whole talk, and his game shop with it**, while the campaign is played: not refused; the dialogs
  mod says it as the game starts, a warning naming the keeper, his lost shop and the flag that keeps it (its list of
  the game's keepers: `game/mods/campaign-dialogs/src/game-talks.json`). A taken keeper with no dialog keeps his shop.

- A shelf in one of the game's own maps (the Kokiri model reads; the campaign lays shelves in its own maps only).
- A shelf's keeper of the campaign's own (an NPC's look, a list of goods of the shop's choosing): a copy of the game's
  keeper with its own list (`ShopParam`'s `GoodsList`) and talk is Longshot's to confirm in a run first.
- A shelf's stock in the game's own way (the keeper's `StockNum`): the campaign keeps it, by the goods' Presence.
- A line of a sale that changes with the playthrough (a keeper who thanks Link differently once a quest is done): a
  shop has one set of `lines`.
- Several shelves kept by the same game shopkeeper in maps joined into one (a group is named after its first map): the
  runtime tells a shelf's map by the game map's name, so two such shelves in one group are taken for the first.
- Link's own nods (`EvtTalkYes`, `EvtTalkNo`, the hand-over) as the game's SimpleShop plays them.
- A price that changes with the playthrough (a game shop's prices are set once, at the start).
- An offer that is bought back or refilled at a time (the bombchu shop's stock, a bottle's contents).

## Versions

- **2** (2026-12-10): `way: "game"` (one of the game's own shops changed in place: its goods' prices, goods set out in
  place of the game's) and its `giver`. A version 1 file reads as it is. 2026-12-11: a game shop's offer's `requires`
  (optional: a file without it reads as before).
- **1** (2026-11-30): the first. 2026-12-02: an offer's `name` (optional: a file without it reads as before). 2026-12-04:
  `way` (optional, `talk` when left out) and a shelf's offer's `goods`, `slot`, `tag`. 2026-12-09: `lines` (optional: a
  talk shop's own words in its sale; a file without it says the built-in ones, as before).
