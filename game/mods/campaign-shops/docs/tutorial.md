# Tutorial: your first shop

From nothing to a character selling in the game's own talk: **Wren's Remedies**, Old Wren the herbalist selling a
recovery heart and Deku Sticks. About 10 minutes. What every field means is in [shop.md](shop.md); this page only
walks one shop through.

You need:

- Longshot, with a campaign's folder ready to play: one whose `mod.toml` names this shops mod (and the dialogs and
  NPCs mods) in its `dependencies` and that has a `data/` folder. The walk below is written in Flame of Hope's folder
  (its [README](../../../README.md#developing-from-this-folder): `npm install` once); in your own campaign the steps
  are the same, and what is Flame of Hope's is said where it comes up (its NPC, its map, its debug page's title).
- The campaign's folder as your working folder: every path below starts there.
- A keeper: one of the campaign's NPCs (`data/npcs/<id>`). This page uses Flame of Hope's Old Wren (`herbalist`), who
  lives in its village, Emberfall; [the NPCs' tutorial](../../campaign-npcs/docs/tutorial.md) makes one of your own.

## 1. The shop: `shop.json`

A shop is a folder of `data/shops/`, named by its id (lower case words joined by `-`). Save this as
`data/shops/wrens-remedies/shop.json`:

```json
{
  "format": "flame.shop/1",
  "id": "wrens-remedies",
  "name": { "en": "Wren's Remedies", "fr": "Les remèdes de Wren" },
  "keeper": "herbalist",
  "greeting": { "en": "Herbs for the hurt, sticks for the brave.", "fr": "Des herbes pour les blessés, des bâtons pour les braves." },
  "offers": [
    { "item": "Obj_Heart", "name": { "en": "Fire-moss Tea", "fr": "Tisane de mousse de feu" }, "price": 0 },
    { "item": "Item_DekuStick", "count": 3, "price": 10, "stock": 2 }
  ]
}
```

What it says:

- `keeper`: who sells, an NPC of the campaign by its id. No `way`: it sells in the keeper's talk (the other way,
  `shelf`, is the game's own shop counter in one of the campaign's maps).
- `greeting`: what the keeper says before "What will it be?". Broken into the message box's lines (46 characters
  each); more than its 3 lines is refused. The other words of the sale ("What will it be?", "Buy", "Thank you!") are
  built in, in English and French; a keeper with a voice of its own writes them in the shop's `lines`
  ([shop.md](shop.md#the-keepers-lines)).
- `offers`: what is on sale, in this order; the game's question shows three at a time.
  - `item`: the game's item by its name (`Item_DekuStick`), or a tier of the campaign's items by its id.
  - `name`: what the keeper calls it; without it, a game item's name made readable ("Deku Stick").
  - `count`: how many one purchase gives. `price`: in rupees, 0 to 999 (0 here, to try it in a new game).
  - `stock`: how many purchases the shop has in a playthrough; without it, as many as wanted.

## 2. The keeper sells it: `talk.shop`

The NPC names its shop. In `data/npcs/herbalist/npc.json`, add beside `"voice"`:

```json
  "talk": { "shop": "wrens-remedies" },
```

An NPC keeps at most one shop, and a shop is kept by one NPC: the check below says so if two name the same.

Check it:

```sh
Longshot.exe mod check .
```

It ends `check: <your campaign's id>: no problems` (`magicbean/flame-of-hope` here). The check reads the manifest and
the code, not the campaign's data: a mistake in `shop.json` (a field the structure does not have, a price over 999, an
offer's tier that is not one, a keeper two shops share) is said when the game starts, in the game's log, with the
file and the field.

## 3. In the game

Close the game and start it again from the campaign's folder (`LONGSHOT_DEV_MODS="$PWD" Longshot.exe mod run "$PWD"`),
as a new game, in the keeper's map in the day (Emberfall, for Old Wren).

1. Walk to Old Wren by the well and talk to her (**A**). She says her lines, then your greeting and "What will it
   be?" with **Fire-moss Tea**, **Deku Stick x3** and **Nothing**.
2. Pick **Fire-moss Tea**: "Fire-moss Tea: 0 rupees. Buy it?", with the game's rupee display. **Buy**: "Thank you!",
   then the game's own item-get of a recovery heart.
3. Talk again and buy the Deku Sticks twice (with 20 rupees): the third time they are gone from the question, sold
   out for this playthrough.

The shops' debug page shows each shop's offers and their stock left: **Insert**, the **Mods**
tab, the shops mod (**Mapmaking toolbox: Shops** here), **Open debug page**.

## 4. Next steps

- **The keeper's own words**: `"lines": { "ask": "What ails you?", "thanks": "Mind the thorns." }`
  ([shop.md](shop.md#the-keepers-lines)).
- **Offers that come later**: `"requires": [":BottleQuestDone"]` keeps an offer off the question until the flag is set
  (a quest's `sets`).
- **What carries it**: `"needs": ["Item_NutBag_Small"]` for nuts, `["Weapon_Range_Bow"]` for arrows: the offer shows
  only to a Link who can carry it.
- **The campaign's own items**: `"item": "practice-blade-1"` sells a tier (the [items tutorial](../../campaign-items/docs/tutorial.md)).
- **A shop counter**: `"way": "shelf"`, the game's shopkeeper and its goods laid in one of the campaign's maps
  ([shop.md](shop.md#the-shelf-the-games-own-shop)).
- **One of the game's own shops, changed in place**: `"way": "game"` with the shop's map and the goods you change,
  nothing else. A Deku Shield for 20 rupees in the Kokiri Shop:

  ```json
  { "format": "flame.shop/2", "id": "cheap-shields", "name": "The Kokiri Shop", "way": "game",
    "map": "KokiriForest_Child", "offers": [{ "goods": "Shop_Weapon_Shield_Deku", "price": 20 }] }
  ```

  Every other goods keeps the game's price; a goods' `placement` sets another goods out in its place, priced by an
  offer of the goods the game had there ([shop.md](shop.md#a-game-shop-changed-in-place)).
- **Your sale in a game keeper's talk, for a while**: take the keeper ([npc tutorial](../../campaign-npcs/docs/tutorial.md),
  "Take a character of the game's instead"), name your shop in his `npc.json` (`"talk": { "shop": "wrens-remedies" }`)
  and give his `dialog.json` a flag, `"while": ":remedies-here"`: while the flag is set he says your words and sells
  your shop; while it is clear his own game shop opens, as before
  ([dialog.md](../../campaign-dialogs/docs/dialog.md#a-taken-characters-talk-under-a-flag-while)). Without `while` your sale
  takes his game shop's place for the whole campaign (the log warns of it).

To remove the shop, delete its folder (`rm -r data/shops/wrens-remedies`) and the `talk` line from Old Wren's file.
