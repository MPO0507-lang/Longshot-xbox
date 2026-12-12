# Raised Pots

An example of [building from the player's game](../../content.md#building-from-the-players-game): a typed patch made
of the game's own placement ids and positions, with none of them in the mod's files.

- [src/main.ts](src/main.ts), the entry, reads the pots of the player's Kokiri Forest (`read.placements`, needing
  `content.read`) and keeps each one's map file, id and position for the content module's next run:
  `remember.set("pots", ...)`. `read` serves the map after the mods' changes, this mod's own among them: from the
  next start a pot reads raised, so a pot it kept before keeps the position it was first read at (`remember.get`).
- [src/content.ts](src/content.ts), the content module, reads them at the next start (`remembered("pots")`) and gives a
  typed patch of each map file (`patch`, needing `content.patch`) that raises every pot by 60. At the first start,
  before the entry ever ran, it reads `null` and patches nothing.
- The remembered value is part of what the content module's result is kept by: the entry sets it at every start, and
  while the forest's pots are the same nothing runs again.

`Longshot.exe mod test docs/modding/examples/raised-pots` checks both starts: the pots kept, the patch made of them, and
the content module run again only when the value changed (`game.remember`, `game.fresh()`).
