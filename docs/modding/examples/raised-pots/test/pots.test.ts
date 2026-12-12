// Raised Pots' tests, run with `Longshot.exe mod test` on the game's engine over a fake game: the entry keeps what it
// read for the next start (content.remember), and the content module patches from it there (remembered). The pots are
// made up, as a player's game would give them.

import type { ContentPatch, FakeContent, FakeGame, Tests } from "longshot/testing";

const FILE = "Banc/KokiriForest/KokiriForest_Child_Dynamic.bcett.byml.zs";
const POTS = [
  { id: "00a1b2c3d4e5f607", actor: "Obj_Pot", file: FILE, position: [10, 2.5, -4] as [number, number, number] },
  { id: "00a1b2c3d4e5f608", actor: "Obj_Pot", file: FILE, position: [12, 3, -6] as [number, number, number] },
];

/** The player's game, as content.read answers: two pots in Kokiri Forest. */
function forest(game: FakeGame): FakeGame {
  return game.contentData({ placements: { KokiriForest_Child: POTS }, maps: { KokiriForest_Child: "KokiriForest" } });
}

function content(game: FakeGame): FakeContent {
  if (!game.content)
    throw new Error("no content stage ran");
  return game.content;
}

/** The content stage's patches (the .json files of its outputs). */
function patches(game: FakeGame): ContentPatch[] {
  return Object.entries(content(game).outputs)
    .filter(([path, file]) => path.startsWith("patches/") && typeof file === "object")
    .map(([, file]) => file as ContentPatch);
}

export default {
  "the first start patches nothing, and the entry keeps the pots it read": async (game, assert) => {
    await forest(game).start();
    assert.deepEqual(patches(game), [], "nothing kept yet");
    await game.frames(2);
    assert.deepEqual(game.remembered.pots, POTS.map((p) => ({ file: FILE, id: p.id, position: p.position })));
    assert.ok(game.logs.some((l) => l.text === "2 pots kept: raised from the next start"));
  },

  "the next start raises each pot from what was kept": async (game, assert) => {
    await forest(game).start();
    await game.frames(2);
    game.fresh();
    await game.frames(1);
    const [p, ...others] = patches(game);
    assert.deepEqual(others, []);
    assert.equal(p?.target, FILE);
    assert.deepEqual(p?.placements, [
      { op: "set", hash: "0x00a1b2c3d4e5f607", path: "Translate/1", value: 62.5 },
      { op: "set", hash: "0x00a1b2c3d4e5f608", path: "Translate/1", value: 63 },
    ]);
    assert.ok(game.logs.some((l) => l.text === "content: 2 pots raised"));
  },

  "kept unchanged, the content module does not run again; changed, it does": async (game, assert) => {
    // (the entry reads the same one pot again and keeps it unchanged)
    game.contentData({ placements: { KokiriForest_Child: [POTS[0]] }, maps: { KokiriForest_Child: "KokiriForest" } });
    game.remember("pots", [{ file: FILE, id: "00a1b2c3d4e5f607", position: [10, 2.5, -4] }]);
    await game.start();
    await game.frames(2);
    assert.equal(patches(game)[0]?.placements?.length, 1, "a value the test kept before the start is read at it");
    assert.ok(game.logs.some((l) => l.text === "content: 1 pots raised"));
    game.fresh();
    await game.frames(1);
    assert.ok(!game.logs.some((l) => l.text.startsWith("content: ")), "the same value: the kept result, no run");
    game.remember("pots", null);
    game.fresh();
    await game.frames(1);
    assert.deepEqual(patches(game), [], "taken out: the module ran again with none");
    assert.ok(game.logs.some((l) => l.text === "content: 0 pots raised"));
  },

  "a pot that reads raised keeps the height it was first read at, and nothing runs again": async (game, assert) => {
    // (read serves the map after the mods' changes, this mod's own among them: the next start's entry reads its pots
    // raised. A fake game reads its fixtures, so the raised pot is given as the game would serve it)
    const raised = { ...POTS[0], position: [10, 62.5, -4] as [number, number, number] };
    game.contentData({ placements: { KokiriForest_Child: [raised] }, maps: { KokiriForest_Child: "KokiriForest" } });
    game.remember("pots", [{ file: FILE, id: POTS[0].id, position: POTS[0].position }]);
    await game.start();
    await game.frames(2);
    assert.deepEqual(game.remembered.pots, [{ file: FILE, id: POTS[0].id, position: [10, 2.5, -4] }],
      "the first height kept, not the raised one");
    game.fresh();
    await game.frames(1);
    assert.ok(!game.logs.some((l) => l.text.startsWith("content: ")), "the same value: the kept result, no run");
    assert.equal(patches(game)[0]?.placements?.[0]?.value, 62.5, "raised once, from the first height");
  },
} satisfies Tests;
