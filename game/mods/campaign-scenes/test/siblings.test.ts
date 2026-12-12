// The mod without its siblings (each optional but the cinematics mod, its one required sibling: a scene is a cinematic
// played; game/campaign-lib/docs/data.md, "Living without a sibling"), over a campaign of the tests' whose one
// scene plays in a map of the game's own (test/fixture-town): it reads its scenes and starts with no fault, saying once
// what each missing sibling switches off; a scene that asks for a missing sibling (one in a map of the campaign's) is
// refused by name. A sibling is absent when the test does not add it (absent.ts, for the mod as a system mod too). On
// a Longshot from before `hasMod` these skip themselves.

import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { absent, notHere } from "./absent.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const overridden = (game: FakeGame): boolean => game.camera.view?.overridden === true;
const fake = (game: FakeGame, name: keyof typeof MODS, exports: object = {}) =>
  game.fakeMod(MODS[name], { exports: exports as never });
const SIBLINGS = ["flags", "items", "maps", "npcs"] as const;

/** The mod over a campaign of the tests', every optional sibling stood in but those named absent; started. `flag`
 *  sets a campaign flag as the flags mod tells it (when it is stood in). What the start threw, "" when it started. */
async function over(game: FakeGame, fixture: string, ...without: (keyof typeof MODS)[]) {
  absent(game, ...without);
  const flags: { [name: string]: number } = {};
  const stood = Object.fromEntries(
    SIBLINGS.filter((s) => !without.includes(s)).map((s) => [
      s,
      fake(
        game,
        s,
        s === "flags"
          ? { all: () => ({ ...flags }), set: (name: string, value: number) => ((flags[name] = value), true) }
          : s === "maps"
            ? { laid: () => null, music: () => false }
            : s === "npcs"
              ? { here: () => ({}) }
              : {},
      ),
    ]),
  );
  game.addMod(`test/${fixture}`);
  let threw = "";
  try {
    await game.start();
    for (let n = 0; n < 240 && !said(game).some((l) => /; started$/.test(l)); n++) await game.frames(1);
  } catch (e) {
    threw = String(e)
      .replace(/^.*?(?=scenes\/)/s, "")
      .replace(/ \(at DataError[\s\S]*$/, "");
  }
  return {
    threw,
    flags,
    flag(name: string, value: number) {
      flags[name] = value;
      stood.flags?.emit("changed", { name, value });
    },
    reset: () => stood.flags?.emit("reset", { flags: { ...flags } }),
  };
}

type Assert = {
  equal(a: unknown, b: unknown, m?: string): void;
  ok(v: unknown, m?: string): void;
  deepEqual(a: unknown, b: unknown, m?: string): void;
};
const ok = (game: FakeGame, assert: Assert, threw: string) => {
  assert.equal(threw, "");
  assert.ok(said(game).includes("scenes: 1 read; started"), said(game).join(" | "));
  assert.deepEqual(
    said(game).filter((l) => /does not answer|fault|rror/.test(l)),
    [],
  );
  assert.deepEqual(game.faults, []);
};

export default {
  "with no maps mod: a scene in a map of the game's own plays there, at the game's own places; one in a map of the campaign's is refused by name":
    async (game: FakeGame, assert) => {
      const t = await over(game, "fixture-town", "maps");
      ok(game, assert, t.threw);
      assert.deepEqual(notHere(game), ["maps is not here: a scene in a map of the campaign's is off"]);
      game.loadSlot(0);
      t.reset();
      game.enterMap("TestVillage", { timeOfDay: 9 });
      game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
      await game.frames(5);
      t.flag(":GateOpen", 1);
      for (let n = 0; n < 120 && !overridden(game); n++) await game.frames(1);
      assert.ok(overridden(game), `the gate's scene plays in the game's own map: ${said(game).join(" | ")}`);
      const eye = game.camera.view?.position;
      assert.ok(
        eye && Math.abs(eye.y - 2) < 0.01,
        `its eye where the data puts it, the game's own height (not lifted as a campaign map's): ${JSON.stringify(eye)}`,
      );
      for (let n = 0; n < 300 && t.flags[":GateSeen"] !== 1; n++) await game.frames(1);
      assert.equal(t.flags[":GateSeen"], 1, "played to its end: seen");
    },

  "with no maps mod: a scene in a map of the campaign's is refused by name": async (game: FakeGame, assert) => {
    // (test/fixture-play's scenes play in "yard", a map of its campaign's)
    const t = await over(game, "fixture-play", "maps");
    const refusal = `asks for a scene in the campaign map "yard" (one in a map of the game's own, KakarikoVillage, needs no maps mod): the maps mod (${MODS.maps}) is not in this game`;
    assert.ok(
      /^scenes\/[a-z]+\/scene\.json at map: asks for a scene in the campaign map "yard"/.test(t.threw) &&
        refusal.startsWith(t.threw.replace(/^scenes\/[a-z]+\/scene\.json at map: /, "")),
      t.threw,
    );
  },

  "with no items mod: it starts; a campaign item shown in a cinematic is off (said once)": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await over(game, "fixture-town", "items");
    ok(game, assert, t.threw);
    assert.deepEqual(notHere(game), ["items is not here: a campaign item shown in a cinematic is off"]);
  },

  "with no NPCs mod: it starts; no NPC is told, a shot that plays one finds none (said once)": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await over(game, "fixture-town", "npcs");
    ok(game, assert, t.threw);
    assert.deepEqual(notHere(game), ["npcs is not here: an NPC in a shot is off"]);
  },

  "with no flags mod: it starts; no flag a scene starts on is ever set, no scene plays (each said once)": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await over(game, "fixture-town", "flags");
    ok(game, assert, t.threw);
    game.enterMap("TestVillage", { timeOfDay: 9 });
    await game.frames(120);
    assert.deepEqual(notHere(game), [
      "flags is not here: keeping the campaign's flags (each reads unset, none is set) is off",
    ]);
    assert.deepEqual(
      said(game).filter((l) => /^scenes: no flags mod/.test(l)),
      ["scenes: no flags mod keeps the flag a scene starts on: no scene plays"],
    );
    assert.ok(!overridden(game));
  },

  "alone but for its cinematics (no flags, items, maps or NPCs mod): its scene is read and the mod starts, no fault":
    async (game: FakeGame, assert) => {
      const t = await over(game, "fixture-town", "flags", "items", "maps", "npcs");
      ok(game, assert, t.threw);
      game.enterMap("TestVillage", { timeOfDay: 9 });
      await game.frames(60);
      for (const sibling of SIBLINGS)
        assert.ok(
          notHere(game).some((l) => l.startsWith(`${sibling} is not here: `)),
          `${sibling}: ${notHere(game).join(" | ")}`,
        );
      assert.deepEqual(game.faults, []);
    },
} satisfies Tests;
