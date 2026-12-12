// The mod with a small campaign of its own (test/fixture: a manifest and one asset of each structure it reads), so
// its tests show it reads and plays a campaign's data when it is tested alone, out of Flame of Hope. The full suite
// runs inside the campaign (campaign.ts).

import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { fakeOnly } from "./fake.ts";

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
    const id = MODS[name];
    if (!game.mod(id)) game.fakeMod(id, { exports: exports as never });
  }
}

export default fakeOnly({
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
  "its debug page speaks the menu's language: its texts are the mod's strings (strings/<lang>.json)": async (
    game: FakeGame,
    assert,
  ) => {
    game.menu.setLang("fr");
    standIns(game);
    game.addMod("test/fixture");
    await game.start();
    for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
    game.enterMap("TestVillage", { timeOfDay: 9 });
    game.ui.openDebug(game.manifest.id);
    // (the page draws its contents once it is told open: a frame later than the page itself)
    for (let n = 0; n < 120 && (game.ui.pending || !game.ui.findAll({ kind: "Pressable" }).length); n++)
      await game.frames(1);
    assert.equal(game.ui.debugPage(game.manifest.id)?.title, "Quêtes", "its title");
    const labels = game.ui.findAll({ kind: "Pressable" }).map((p) => String(p.props?.label));
    assert.ok(labels.includes("Réinitialiser the-errand"), labels.join(" | "));
    const texts = game.ui.findAll({ kind: "Text" }).map((t) => String(t.text ?? ""));
    assert.ok(texts.includes("0 sur 2"), texts.join(" | "));
  },
}) satisfies Tests;
