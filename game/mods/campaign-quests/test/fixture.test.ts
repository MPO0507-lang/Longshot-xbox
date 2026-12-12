// The mod with a small campaign of its own (test/fixture: a manifest and one asset of each structure it reads), so
// its tests show it reads and plays a campaign's data when it is tested alone, out of Flame of Hope. The full suite
// runs inside the campaign (campaign.ts).

import type { FakeGame, Tests } from "longshot/testing";

// (what the fixture's NPCs ask of the sibling mods, each stood in where the test has not: a hider's seek is the
// minigames mod's, a place in a campaign map the maps mod's, a keeper's sale the shops mod's, a show the items mod's; and a quest's step is done with an NPC, the NPCs mod's)
function standIns(game: FakeGame): void {
  const maps = { laid: () => null, music: () => false };
  for (const [name, exports] of [
    ["minigames", {}],
    ["maps", maps],
    ["shops", {}],
    ["items", {}],
    ["npcs", {}],
  ] as const) {
    const id = `magicbean/flame-of-hope.${name}`;
    if (!game.mod(id)) game.fakeMod(id, { exports: exports as never });
  }
}

export default {
  "with a small campaign of its own, it reads that campaign's data and starts": async (game: FakeGame, assert) => {
    standIns(game);
    game.addMod("test/fixture");
    await game.start();
    for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
    const logs = game.logs.map((l) => l.text);
    assert.deepEqual(
      logs.filter((l) => /fault|rror|no campaign/.test(l)),
      [],
      logs.join(" | "),
    );
    assert.equal(
      game.content?.error ?? null,
      null,
      `its content module read the fixture's data: ${game.content?.error}`,
    );
    assert.ok(
      logs.some((l) => /^quests: \d+ quests, \d+ in the quest log; started$/.test(l)),
      logs.join(" | "),
    );
  },
} satisfies Tests;
