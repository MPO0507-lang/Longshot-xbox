# Progress (`system/progress`)

A window over the game with what the save being played has done and what is left, as an atlas: the story and the
areas on the left (Link's first), each with its bar and one mark (✓ when done, "here" for Link's); the area chosen on
the right, kind by kind, what is feasible first (◆), then what is not yet (a padlock), then what is done (✓), each line
with the one thing to know about it; the line chosen in full below. The header has the totals (Gold Skulltulas and
Pieces of Heart among them), Show (feasible now, what is left so far, or all) and the kinds of reward shown, both kept
between openings. Its key (F2, or both stick presses on a controller; the player's own: the key on the Gameplay tab, the chord in the Mods tab) opens and closes it;
Esc, B or its close box closes it. Show and the rewards row are controls of the header (the mouse, or the controller's
focus): a focused window gets no other action than the one that closes it, so they have no key of their own.

- `data/catalogue.tsv`: the catalogue, the one copy (the crate `progress`, game/crates/progress, reads it too, for the
  modtool ops the launcher calls). Words written by hand in French and English, the game's own flag and enum value
  names, and placement ids; no game file.
- `src/view.ts`: the rules (pure, but for the placements' reads, given the game's read and clock): the catalogue read (a part at a time), the lines' state from the game's values, the
  atlas's areas and groups, each line's value cell. `src/main.tsx`: the window. The catalogue is read at most 1 ms a
  frame as the mod starts. The game's values are read (`flags.getMany`, `flags.placements`) when the window or a
  companion asks: open, the window every 0.25 s; in play, the corner panel and the marks every second. A read is
  spread over some 7 frames (64 flags a frame, then the placements), whole at once only after a load or when the
  values are over 3 s old. Nothing of the game is watched between them (no `flagsChanged`, no `items.checked`): a
  watch costs the game's main thread every frame, so a check shows up to a second and 7 frames later on the panel and
  the marks, and up to a quarter of a second and 7 frames later in the window. Inside Hyrule Field, Link's area (the lake, the
  ranch or the field) is the one of the catalogue's line placed nearest him (`content.read.placements`): the game keeps
  no place of his to read there, its own place volumes only showing a banner.
- For other mods (`exports`, its `mod.d.ts`): `totals()` (`src/entry.ts`, the entry: a library's is a `.ts` module),
  each kind's done and all in the whole game and area by area, and the story's chapter, for a caller holding
  `state.read`; the event `changed` (no data) after a read moved one of them. `src/shared.ts` tells it the frame after
  such a read, never reading for it ([system-mods.md](../../../docs/modding/system-mods.md#other-mods-and-progress)).
  `mod types --lib` refuses a `system/` id: `mod.d.ts` is written from a copy of the folder under another id, then that
  id put back.
- `test/`: its tests, `Longshot.exe mod test game/mods/progress` (also run by `cargo test -p modtool`,
  `progress_passes_its_tests`).
- `strings/`: its own words in the menu's language; the catalogue's lines are in French or English.
