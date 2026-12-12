// The dive game: a round paid for from the debug page, its five targets set out, each picked up (the game removing
// it) counted, a win before the clock gives that win's prize and counts in the save; the clock running out loses and
// takes the rest away. A throw's velocity. (The campaign's own tests: Nessa throwing a round's rupees out after her
// talk's yes, the campaign's minigame and its model reading: the campaign's test/minigames.test.ts.)

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import { CARRY, GRAVITY, throwVelocity } from "../src/dive.ts";
import { readMinigameFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/minigame.js";
import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import SONG from "./song.json" with { type: "json" };
import { inCampaign, ownPage, started, storedFlags } from "./campaign.ts";

async function startRound(game: FakeGame, rupees: number) {
  await game.start();
  await started(game);
  game.loadSlot(0);
  game.enterMap("test-pool");
  game.setPlayer({ rupees, maxRupees: 99, position: { x: 100, y: 0, z: 100 } });
  await game.frames(2);
  await ownPage(game);
  game.ui.activate(game.ui.find({ kind: "Pressable", label: "Start ember-pool-dive" }));
  game.ui.closeDebug();
  // (the game makes each spawn up to a second after its ask, then a frame to make it and one to take it)
  await game.frames(2 * 60 + 5);
}

const texts = (game: FakeGame) =>
  game.ui.findAll({ kind: "Text" }).map((n) => String((n as { text?: string }).text ?? ""));

export default inCampaign({
  "a round: fee paid, five set out in the Ember Mine's pool, all picked up wins the first prize, owed to Nessa's talk":
    async (game: FakeGame, assert) => {
      await startRound(game, 50);
      assert.equal(game.player()?.rupees, 40, "the fee");
      const live = game.spawned.live.filter((l) => /^Obj_Rupee_/.test(l.type));
      assert.equal(live.length, 5, `five targets: ${JSON.stringify(game.spawned.live.map((l) => l.type))}`);
      // (the mine's scene origin: lifted 100, laid 55 m north of Emberfall's, the two maps one)
      assert.deepEqual(live[0].position, { x: 11, y: 98, z: -52 }, "in the mine's pool, from its scene's origin");
      for (const t of live.map((l) => l.testKey)) game.removeActor(t);
      await game.frames(3);
      await ownPage(game);
      assert.ok(
        texts(game).some((t) => /Last round: won/.test(t)),
        texts(game).join(" | "),
      );
      assert.equal(game.player()?.rupees, 40, `nothing given by the round: ${JSON.stringify(game.player())}`);
      assert.equal(
        game.grants.length,
        0,
        "the first prize, the pearl, is Nessa's to give: her talk, at once (the campaign's test/quests.test.ts)",
      );
      await game.frames(5);
      // (only the dive's: the other systems keep theirs too, the shelves' goods)
      assert.equal(storedFlags(game)["wins.ember-pool-dive"], 1, "the win counted");
      assert.equal(storedFlags(game)["prize.ember-pool-dive"], 1, "its first prize owed, kept with the playthrough");
      assert.ok(
        game.logs.some((l) => /ember-pool-dive: prize 1 owed/.test(l.text)),
        "handed to her talk (she tells it: the dialogs submod's teller)",
      );
      assert.ok(
        texts(game).some((t) => /1 wins, next: 20 rupees/.test(t)),
        "the next win's prize is the last one",
      );
    },

  "the round's music (the song point's stub) plays in the map's music's place while the clock runs, the map's back and the win sound once it is won":
    async (game: FakeGame, assert) => {
      await startRound(game, 50);
      const maps = game.mod("system/campaign-maps") as AddedFakeMod;
      const said = () => maps.logs.map((l) => l.text);
      assert.ok(
        said().includes("maps: minigames/ember-pool-dive/round.ogg in the map's music's place"),
        said().join(" | "),
      );
      assert.ok(!said().includes("maps: the map's music back"), "not before the round's end");
      for (const t of game.spawned.live.filter((l) => /^Obj_Rupee_/.test(l.type)).map((l) => l.testKey))
        game.removeActor(t);
      await game.frames(5);
      assert.ok(said().includes("maps: the map's music back"), said().join(" | "));
      const own = game.logs.map((l) => l.text);
      assert.ok(own.includes("minigames: minigames/ember-pool-dive/win.ogg plays"), own.join(" | "));
      assert.ok(!own.some((t) => /lose\.ogg/.test(t)), "not the lose sound");
    },

  "a minigame's sound points are read from its folder: music, win and lose": (_game: FakeGame, assert) => {
    const g = readMinigameFile("minigames/test-dive/minigame.json", SONG as unknown as Json);
    assert.equal(g.music, "minigames/test-dive/song.ogg");
    assert.equal(g.win, "minigames/test-dive/yay.ogg");
    assert.equal(g.lose, "minigames/test-dive/aww.ogg");
  },

  "the clock running out loses and takes the rest away": async (game: FakeGame, assert) => {
    await startRound(game, 10);
    const targets = () => game.spawned.live.filter((l) => /^Obj_Rupee_/.test(l.type));
    game.removeActor(targets()[0].testKey);
    await game.frames(2);
    assert.ok(
      texts(game).some((t) => /^1 \/ 5 /.test(t)),
      `the HUD counts one: ${texts(game).join(" | ")}`,
    );
    await game.frames(46 * 60);
    await ownPage(game);
    assert.ok(texts(game).some((t) => /Last round: lost, time ran out/.test(t)));
    await game.frames(3);
    assert.equal(targets().length, 0, "the rest taken away");
    assert.equal(game.grants.length, 0, "no prize");
    const own = game.logs.map((l) => l.text);
    assert.ok(own.includes("minigames: minigames/ember-pool-dive/lose.ogg plays"), own.join(" | "));
    assert.ok(!own.some((t) => /win\.ogg/.test(t)), "not the win sound");
  },

  "a throw's velocity flies it there: GRAVITY's fall made up, its way along the ground over CARRY": (
    _game: FakeGame,
    assert,
  ) => {
    const v = throwVelocity({ x: 0, y: 0, z: 0 }, { x: 10, y: -2, z: 0 }, 1);
    assert.ok(Math.abs(v.x - 10 / CARRY) < 1e-9 && v.z === 0);
    assert.ok(Math.abs(v.y - (-2 + GRAVITY / 2)) < 1e-9);
  },
}) satisfies Tests;
