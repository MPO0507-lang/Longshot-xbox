# Progress: what there is to do, and where the save stands

The module `longshot/progress` gives a mod Longshot's Progress catalogue: what there is to do in the game (the story's
steps, chests, Pieces of Heart, Gold Skulltulas, quests, trades...), each line with a named id, and each line's state in
the save being played. A completion tracker, an achievements mod or a pause-menu tab is built on it. The reference is
[longshot/progress](reference.md#longshotprogress).

The catalogue is one file shipped with Longshot (`game/crates/progress/data/catalogue.tsv`), read by the game and by the
launcher alike (its `save-progress` op reads a save slot's file with the same code: [mod ops](../dev/reference/mod-ops.md)),
so a line's state is the same in both. The game works the states out once for every mod that asks.

## The catalogue

```ts
import { catalogue, text } from "longshot/progress";

const { lines, kinds, rewards } = catalogue();
for (const k of kinds) {
  // k.key: "chest", k.text: "kind.chest"; the kinds in the order a list shows them
  console.log(text(k.text), lines.filter((l) => l.kind === k.key).length);
}
for (const l of lines) {
  // l.id: "chest.forest_temple.boss_key_chest", l.kind: "chest", l.area: "ForestTemple", ...
  console.log(text(l.id), text(`kind.${l.kind}`));
}
```

`catalogue()` is the same for the whole run: its `lines`, and the `kinds` of lines and of `rewards` in the order the
game's Progress lists them, each `{ key, text }` (`key` what a line's `kind` or `reward` says, `text` the key of its
name: `kind.chest`, `reward.rupees`). The last reward, `other`, takes what no other fits. Each line has:

- `id`: `<kind>.<area>.<name>`, lower case. It is stable: save it to name a line (an achievement unlocked, a line
  pinned). A line is never renamed; a line removed from the catalogue no longer shows.
- `kind`: a key of `kinds`: `story`, `quest`, `minigame`, `trade`, `chest`, `heart`, `fairy`, `bean`, `poe` or
  `skulltula`.
- `area`: the game's map key where it happens (`ForestTemple`, as `GameState.map` begins); `place`: the area or the list
  (`Story`, `SideQuests`) the catalogue puts it in; `chapter`: the story's chapter, from 0.
- `reward`: what it gives, a key of `rewards` (`item`, `heart`, `skulltula`, `fairy`, `rupees`, `dungeon`, `upgrade`,
  `other`).
- `placements`: the placement ids where a map has the thing (16 hex digits, as `content.read.placements` and
  `items.checked` give them). A tracker matches a check to its line with them.
- `needs`: what it takes, as the catalogue writes it (paths, each a list of requirements, each a choice of tests).
  The game reads them for the states; a mod rarely needs them.

## Texts

The catalogue's texts are strings by key, read with `text(key)`, in the menu's language unless `{ language }` asks for
another: a line's name under its `id`, then `<id>.reward`, `<id>.needs` and `<id>.detail` where the line has one, and
`chapter.<n>`, `place.<area>`, `kind.<kind>` and `reward.<reward>`. They are in English and French for now; another
language gets the English text until it has its own. An area's name as the game writes it is
`content.read.mapName(area)`: prefer it where the game has one.

## States

```ts
import { catalogue, states, changed } from "longshot/progress";

const ids = catalogue().lines.map((l) => l.id);
const now = states(); // ["done", "available", "locked", ...] or null on the title screen
changed.on(({ lines }) => {
  for (const l of lines) console.log(l.id, l.previous, "->", l.state);
});
```

A line is `done`, `available` (not done, and it can be got now: every need of one of its paths is met) or `locked`.
`states()` and `changed` need the `state.read` permission.

The game reads the save's values for the catalogue only while a mod asks, and never every frame:

- While a mod listens to `changed`, a read starts once a second. It is spread over a few frames (some 64 flags a frame,
  then the placements in a frame of their own), and the states are worked out again only when a value differs from the
  last read. `changed` then tells the lines whose state moved, with their `previous` state.
- `states()` answers from the last read when it is at most 3 s old, and starts a new one (once a second at most,
  whatever the calls). With nothing that fresh (the first call after a save is loaded, or a mod that calls rarely), it
  reads the whole catalogue at once, in that frame.
- Loading a save drops what was read: the next read tells every line, with `previous` null, the save's states as a
  whole. That is also the signal to start over for a mod that keeps its own view of the save. While an area loads,
  `states()` gives the last read's states.

A change shows up to a second and a few frames after the game made it. A mod that wants a check the moment it happens
listens to `items.checked` ([Items](items.md)) and reads the line's state at its next `changed`.
