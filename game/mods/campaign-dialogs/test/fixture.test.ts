// The mod with a small campaign of its own (test/fixture: a manifest and one asset of each structure it reads), so
// its tests show it reads and plays a campaign's data when it is tested alone, out of Flame of Hope. The full suite
// runs inside the campaign (campaign.ts).

import type { FakeGame, Tests } from "longshot/testing";

export default {
  "with a small campaign of its own, it reads that campaign's data and starts": async (game: FakeGame, assert) => {
    // (the fixture's shop is a shelf, which asks for the maps mod: a stand-in says it is in the game)
    game.fakeMod("system/campaign-maps", { exports: { laid: () => null } });
    // (and its diver hides in a seek, which asks for the minigames mod)
    game.fakeMod("system/campaign-minigames", { exports: {} });
    // (and its quest's step is done with an NPC, which asks for the NPCs mod)
    game.fakeMod("system/campaign-npcs", { exports: {} });
    // (and its dialog does a quest's step and names items, which ask for the quests and items mods)
    game.fakeMod("system/campaign-quests", { exports: {} });
    game.fakeMod("system/campaign-items", { exports: {} });
    game.fakeMod("system/campaign-shops", { exports: {} });
    game.addMod("test/fixture");
    await game.start();
    for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
    const logs = game.logs.map((l) => l.text);
    assert.deepEqual(logs.filter((l) => /fault|rror|no campaign/.test(l)), [], logs.join(" | "));
    assert.equal(game.content?.error ?? null, null, `its content module read the fixture's data: ${game.content?.error}`);
    assert.ok(logs.some((l) => /^dialogs: \d+ dialogs; started$/.test(l)), logs.join(" | "));
  },
} satisfies Tests;
