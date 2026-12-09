# Progress (`system/progress`)

The Cheats' Progress and Collectibles pages (the links on the Cheats page while the Debug tools are on), drawn with the
mods' UI in two slots of the Insert menu (`progress` and `collectibles` of `system/menu`). docs/dev/reference/progress.md.

- **Progress:** a link to each part of the story and each side quest, its state (done, part done, not done) as its
  value. Its page: the Story (the whole part's switch, Not done, Part done, Done: Part done is what it shows, a pick of
  it goes the other way; then each of its chapters' step in the quest log's words), the areas seen, its chests, then its
  flags in a section for each place the game sets them at: its rooms in order, its areas, its cutscenes and events, its
  talks in one, then the ones no file places, the boss's last. The places come from the game's logic files and event
  flows (the catalog's `home`), not from the flags' names; a row's help says what sets it there and where else the game
  uses it. The flags no part lists have a page for each area (by the same places), and pages for the talks and the flags
  no file uses. The menu's header shows the page's title, and its Back goes up to the list.
- **Collectibles:** how many Gold Skulltulas, pieces of heart (all 36: lying in the world, in chests, and the
  rewards) and chests are done, each a filter
  (picked, the areas show that kind alone; several picked, those), then each area with them, a row each. A placement
  the save has not met yet (its map never loaded) cannot be set until it has.
- A chest's or a collectible's row ticked gives what it holds (its item, its rupees or ammunition, a Gold Skulltula's
  token, a piece of heart, its dungeon's key, map, compass or boss key), unticked takes it back; so does a mini-game's
  or a reward's switch whose prize no chest gives (a bottle, a scale, the next quiver or bag, a wallet).
- **Search:** Progress's field above the list finds the parts, side quests and flags a word is in; on a part's page or
  another flags' page it finds that page's rows, each under its section; on Collectibles, the Gold Skulltulas, pieces of
  heart and chests by their names or area (of the kinds picked).

What the pages list (`longshot/progress-host`'s catalog) is made by the game from the player's own files, once per game
version and language, and kept in the game folder's `cache/progress/`. The pages never poll: they read the values again
when the game says they moved (`changed`, looked at four times a second while the menu is open with the Debug tools on),
and at once after a change of their own.

- `src/main.tsx`: the drawing and the reads; `src/view.ts`: the rows from the catalog and the values (pure).
- `test/`: its tests, `Longshot.exe mod test game/mods/progress` (also run by `cargo test -p modtool`).
- `types/`: the API's types, written by `Longshot.exe mod types` (not committed).
