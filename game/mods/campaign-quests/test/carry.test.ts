// The carriables' routes through the quests (carry.ts, carriable.md), with a carriable and a quest of the test's own
// (the campaign's quests carry none yet): a lost cucco the keeper hands and wants back. Out once her first step is
// done and until it is brought; brought only while her next step is next; at Link's feet before him. (The runtime over
// the game: played with the Sun Pearl in the fake game and the dev game, branch pearl-carry-wip; a spawn made by a
// test's own startCarry never reaches the fake game, so it is not played here: carriable.md, Not yet.)

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { AT_FEET, type Flags, bringable, feetOf, isOut, routes } from "../src/carry.ts";
import { broughtFlag, readCarriableFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/carriable.js";
import { readQuestFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";

const cucco = () =>
  readCarriableFile("data/carriables/lost-cucco/carriable.json", {
    format: "flame.carriable/1",
    id: "lost-cucco",
    name: { en: "Lost Cucco" },
    mesh: "cucco.glb",
    home: { map: "test-village", at: [4, 0, 6] },
  } as Json);
const quest = () =>
  readQuestFile("data/quests/cuccos/quest.json", {
    format: "flame.quest/3",
    id: "cuccos",
    name: { en: "Cuccos" },
    steps: [
      { id: "asked", npc: "keeper", hands: ["lost-cucco"] },
      { id: "home-again", npc: "keeper", needs: { brought: ["lost-cucco"] } },
    ],
  } as Json);
const flagsOf = (v: { [name: string]: number }): Flags => ({
  ready: () => true,
  get: (n) => v[n] ?? 0,
  set: (n, x) => ((v[n] = x), true),
});

export default {
  "a carriable read: its defaults, its mesh from its folder": (_game: FakeGame, assert) => {
    const c = cucco();
    assert.equal(c.by, "Animal_Cucco", "the game's cucco by default");
    assert.deepEqual([c.scale, c.offset, c.within, c.lost, c.wakes], [1, [0, 0, 0], 2.5, 15, 3]);
    assert.equal(c.mesh, "data/carriables/lost-cucco/cucco.glb");
    assert.equal(broughtFlag("lost-cucco"), ":brought.lost-cucco");
  },

  "its route: handed by her first step, brought to her next; out between, brought only while that step is next": (
    _game: FakeGame,
    assert,
  ) => {
    const [r] = routes([cucco()], [quest()]);
    assert.equal(r.hands?.k, 0, "handed by the first step");
    assert.equal(r.brings?.step.id, "home-again");
    const f: { [name: string]: number } = {};
    assert.equal(isOut(r, flagsOf(f)), false, "not handed yet");
    f[":quest.cuccos"] = 1;
    assert.equal(isOut(r, flagsOf(f)), true, "handed: out");
    assert.equal(bringable(r, flagsOf(f)), true, "her next step wants it");
    f[":brought.lost-cucco"] = 1;
    assert.equal(isOut(r, flagsOf(f)), false, "brought: gone for good");
    f[":quest.cuccos"] = 2;
    assert.equal(bringable(r, flagsOf(f)), false, "her step done: nothing more to bring");
  },

  "handed before Link: at his feet, the way he faces": (_game: FakeGame, assert) => {
    const p = feetOf({ x: 1, y: 2, z: 3 }, 90);
    assert.ok(Math.abs(p.x - (1 + AT_FEET)) < 1e-9 && Math.abs(p.z - 3) < 1e-9 && p.y === 2, JSON.stringify(p));
  },
} satisfies Tests;
