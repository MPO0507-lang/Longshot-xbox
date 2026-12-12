// The format's prefix, end to end (game/campaign-lib/docs/data.md, "The format's prefix"): a campaign whose
// settings give its own word (data/campaign/campaign.json), read by the content module (at the call) and by the entry
// (with its data), and a file written with another campaign's word.

import type { FakeGame, Tests } from "longshot/testing";

export default {
  "a campaign with its own prefix: its items written with it, with the toolbox's and with none are all read, at the start and in play":
    async (game: FakeGame, assert) => {
      game.addMod("test/fixture-prefix");
      await game.start();
      for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
      const logs = game.logs.map((l) => l.text);
      assert.equal(
        game.content?.error ?? null,
        null,
        `the content module read the three items: ${game.content?.error}`,
      );
      assert.deepEqual(
        logs.filter((l) => /fault|rror|no campaign/.test(l)),
        [],
        logs.join(" | "),
      );
      assert.ok(
        logs.some((l) => /^items: started$/.test(l)),
        `the entry read them too: ${logs.join(" | ")}`,
      );
      assert.ok(
        logs.some((l) => /3 items/.test(l)),
        logs.join(" | "),
      );
    },

  "a file with another campaign's prefix is refused at the start, saying how this campaign writes it": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture-prefix-other");
    await game.start();
    await game.frames(30).catch(() => undefined);
    assert.match(
      String(game.content?.error),
      /items\/borrowed\/item\.json at format: has the prefix "saga", which is not this campaign's: write it "item\/1" or "flame\.item\/1" or "myth\.item\/1"/,
    );
    assert.ok(
      game.faults.some((f) => /has the prefix "saga"/.test(String((f as { message?: string }).message))),
      `the entry refuses it too: ${JSON.stringify(game.faults)}`,
    );
  },
} satisfies Tests;
