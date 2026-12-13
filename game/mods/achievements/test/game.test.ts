// Achievements' tests in the real game (dev.py game-tests, from a repository save): what only the game can show. The
// mod starts and reads the save, and the game knows every flag and item name the list reads: a name it did not know
// would leave its row locked for good. What unlocks when is achievements.test.tsx's, on the fake game (here no grant
// can reach Link: the game gives only a mod's own grants, and this mod holds no items.grant).

import { flags } from "longshot/game";
import { held } from "longshot/items";
import player from "longshot/player";
import type { Tests } from "longshot/testing";
import { ACHIEVEMENTS, BOTTLES, MILK, SONGS } from "../src/list.ts";
import { flagNames } from "../src/track.ts";

/** Every item name the list reads, its counts' too. */
function itemNames(): string[] {
  const names = new Set<string>([...SONGS, ...BOTTLES, ...MILK]);
  for (const a of ACHIEVEMENTS)
    for (const c of "all" in a ? a.all : a.any)
      if ("item" in c)
        names.add(c.item);
      else if ("got" in c)
        c.got.forEach((item) => names.add(item));
  return [...names];
}

export default {
  "in the game: starts, counts the save's unlocks, knows every flag the list reads": {
    game: true,
    timeout: 600,
    run: async (game, assert) => {
      await game.start();
      await game.frames(120);
      assert.ok(game.logs.some((l) => /^achievements: \d+ of 57 unlocked$/.test(l.text)), "its start line");
      const unknown = flagNames().filter((name) => game.flag(name) === null);
      assert.deepEqual(unknown, [], "every flag known");
      assert.deepEqual(game.logs.filter((l) => l.level === "warn").map((l) => l.text), [], "no flag it cannot read");
      assert.equal(game.faults.length, 0);
    },
  },

  "in the game: each quest the list reads has a step now, and a Complete to reach": {
    game: true,
    timeout: 600,
    run: async (game, assert) => {
      await game.start();
      await game.frames(120);
      const quests = ACHIEVEMENTS.flatMap((a) => "all" in a ? a.all : a.any).flatMap((c) => "quest" in c ? [c.quest] : []);
      assert.ok(quests.length > 0);
      for (const name of quests) {
        assert.ok(flags.enumValues(name).includes("Complete"), `${name}: a Complete step`);
        assert.ok(flags.enumValue(name) !== null, `${name}: a step now`);
      }
      const hearts = player.state()?.maxLife ?? 0;
      assert.ok(hearts >= 12 && hearts % 4 === 0, `maxLife in quarter hearts (${hearts})`);
      assert.equal(game.faults.length, 0);
    },
  },

  "in the game: knows every item the list reads": {
    game: true,
    timeout: 600,
    run: async (game, assert) => {
      await game.start();
      const unknown: string[] = [];
      for (const name of itemNames()) {
        try {
          if (typeof held(name) !== "number")
            unknown.push(name);
        } catch (e) {
          unknown.push(`${name} (${(e as Error).name})`);
        }
      }
      assert.deepEqual(unknown, [], "every item a count, in play");
      assert.equal(game.faults.length, 0);
    },
  },
} satisfies Tests;
