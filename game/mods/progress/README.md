# Progress (`system/progress`)

The Cheats' Progress and Collectibles pages (the links on the Cheats page while the Debug tools are on), drawn with the
mods' UI in two slots of the Insert menu (`progress` and `collectibles` of `system/menu`). docs/dev/reference/progress.md.

- **Progress:** the story's parts and the side quests, each a section shut by default whose title says whether it is
  done, part done or not done. In it: the whole part's switch (Not done, Part done, Done: Part done is what it shows, a
  pick of it goes the other way), then each of its chapters' step in the quest log's words, its switches and its chests,
  and its other flags (where Link is in its maps, a room's switches, a fight) to set by hand.
- **Collectibles:** how many Gold Skulltulas, pieces of heart lying in the world and chests are done, then each area
  with them, a row each. A placement the save has not met yet (its map never loaded) cannot be set until it has.

What the pages list (`longshot/progress-host`'s catalog) is made by the game from the player's own files, once per game
version and language, and kept in the game folder's `cache/progress/`. The pages never poll: they read the values again
when the game says they moved (`changed`, looked at four times a second while the menu is open with the Debug tools on),
and at once after a change of their own.

- `src/main.tsx`: the drawing and the reads; `src/view.ts`: the rows from the catalog and the values (pure).
- `test/`: its tests, `Longshot.exe mod test game/mods/progress` (also run by `cargo test -p modtool`).
- `types/`: the API's types, written by `Longshot.exe mod types` (not committed).
