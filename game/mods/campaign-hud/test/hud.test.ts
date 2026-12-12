// The HUD's lines, as another submod says them (test/teller: the shared client, from its very start, before the HUD
// has started): shown one under the other, changed in place, taken away. A line is the mod's that said it
// (test/other says one by the teller's id); a stopped mod's lines go; a line is one line, and there are only so many.

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import { LONGEST, MOST_LINES, clearLines, lineText, linesNow, setLine } from "../src/lines.ts";

const texts = (game: FakeGame) => game.ui.findAll({ kind: "Text" }).map((n) => String(n.text ?? ""));

export default {
  "two lines one under the other, one changed, one taken away": async (game: FakeGame, assert) => {
    game.addMod("test/teller");
    await game.start();
    await game.frames(20);
    assert.deepEqual(texts(game), ["Wave 1 / 2   2 left", "3 / 5   40 s"]);
    await game.frames(60);
    assert.deepEqual(texts(game), ["Wave 2 / 2   1 left"]);
  },

  "two mods that say a line by the same id each have theirs: neither changes nor takes away the other's": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/teller");
    game.addMod("test/other");
    await game.start();
    await game.frames(20);
    assert.deepEqual(
      texts(game),
      ["Wave 1 / 2   2 left", "3 / 5   40 s", "Other 1"],
      "the teller's battle and the other's, both there",
    );
    await game.frames(25);
    assert.deepEqual(
      texts(game),
      ["Wave 2 / 2   1 left", "Other 1"],
      "the teller changed its own battle, and took its dive away",
    );
  },

  "a mod that stopped cannot take its lines away: they go at the next line said": async (game: FakeGame, assert) => {
    const teller = game.addMod("test/teller") as AddedFakeMod;
    game.addMod("test/other");
    await game.start();
    await game.frames(45);
    assert.deepEqual(texts(game), ["Wave 2 / 2   1 left", "Other 1"]);
    teller.stop();
    await game.frames(30);
    assert.deepEqual(
      texts(game),
      ["Other 1", "Other 2"],
      "the other's second line said: the stopped teller's battle is gone",
    );
  },

  "a line is one line, cut when too long; no text takes it away; only so many at once": (_game: FakeGame, assert) => {
    clearLines();
    assert.equal(lineText("Wave 1 / 2\n  2 left "), "Wave 1 / 2 2 left", "its line breaks are spaces");
    assert.equal(lineText("x".repeat(LONGEST + 20))?.length, LONGEST, "cut at the longest");
    assert.deepEqual([lineText(null), lineText(""), lineText("  \n ")], [null, null, null]);
    assert.equal(lineText(42), "42", "what another mod sent that is no text is said as one");
    assert.equal(setLine("a", "clock", "1 s"), "changed");
    assert.equal(setLine("a", "clock", "1 s"), "same", "the same text: nothing to draw again");
    assert.equal(setLine("b", "clock", "9 s"), "changed", "another mod's clock is its own");
    assert.deepEqual(
      linesNow().map((l) => [l.mod, l.text]),
      [
        ["a", "1 s"],
        ["b", "9 s"],
      ],
    );
    assert.equal(setLine("b", "clock", null), "changed");
    assert.equal(setLine("b", "clock", null), "same", "none to take away");
    assert.deepEqual(
      linesNow().map((l) => l.text),
      ["1 s"],
      "a's stays",
    );
    for (let k = 1; k < MOST_LINES; k++) assert.equal(setLine("a", `more${k}`, `line ${k}`), "changed");
    assert.equal(setLine("c", "late", "one too many"), "full", "past the most: not shown");
    assert.equal(setLine("a", "clock", "2 s"), "changed", "a line there already still changes");
    assert.equal(linesNow().length, MOST_LINES);
    // (a stopped mod's lines go at the next change, whoever makes it)
    assert.equal(
      setLine("c", "late", null, (mod) => mod !== "a"),
      "changed",
    );
    assert.equal(linesNow().length, 0);
    clearLines();
  },
} satisfies Tests;
