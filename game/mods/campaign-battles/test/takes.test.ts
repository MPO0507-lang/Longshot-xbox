// One of the game's enemies taken (`takes`, enemy/3: docs/enemy.md): every one of it, in every map, changed in place,
// only in the stats the file states. The reader (each refusal by name; a version-2 file reads the same), and the mod
// alone over a campaign of the tests' (test/fixture-takes): the outputs hold only the stated life (one changeActor of
// one component's path), the rules only the stated attack and guard, nothing of the enemy only named.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readEnemyFile, readTakenEnemyFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";
import { absent } from "./absent.ts";
import octorok from "./model/enemy/octorok-taken.json" with { type: "json" };
import stalfos from "./model/enemy/stalfos-guard-leap.json" with { type: "json" };

const FILE = "enemies/octorok/enemy.json";
const taken = (more: object = {}): Json =>
  ({ format: "enemy/3", id: "octorok", takes: "Enemy_Octorok", ...more }) as unknown as Json;
const refused = (v: Json): string => {
  try {
    readTakenEnemyFile(FILE, v);
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
};
const said = (game: FakeGame) => game.logs.map((l) => l.text);

/** The mod alone over test/fixture-takes (no sibling), started. */
async function taking(game: FakeGame): Promise<void> {
  absent(game, "flags", "hud", "items", "maps");
  game.addMod("test/fixture-takes");
  game.enterMap("FakeRiver", { age: "child" });
  game.setPlayer({ life: 48, maxLife: 48, position: { x: 0, y: 0, z: 0 } });
  await game.start();
  for (let n = 0; n < 240 && !game.content?.error && !said(game).some((l) => /; started$/.test(l)); n++)
    await game.frames(1);
}

/** Why the content module refused a campaign of the tests' (the mod alone). */
async function refusedAt(game: FakeGame, fixture: string): Promise<string> {
  absent(game, "flags", "hud", "items", "maps");
  game.addMod(`test/${fixture}`);
  await game.start();
  for (let n = 0; n < 60 && !game.content?.error; n++) await game.frames(1).catch(() => {});
  return String(game.content?.error ?? "");
}

export default {
  "takes: with nothing else the file changes nothing; a version-2 file reads as it did": (_game: FakeGame, assert) => {
    assert.deepEqual(
      readTakenEnemyFile(FILE, taken()),
      { id: "octorok", takes: "Enemy_Octorok", stats: {} },
      "no stat: the game's own",
    );
    assert.deepEqual(
      readTakenEnemyFile(FILE, taken({ stats: { guard: 0.5 } })).stats,
      { guard: 0.5 },
      "only the stat stated: no life, no attack filled in",
    );
    const model = readTakenEnemyFile("test/model/enemy/octorok-taken.json", octorok as unknown as Json);
    assert.deepEqual(model, { id: "tough-octorok", takes: "Enemy_Octorok", stats: { life: 12, attack: 1.5 } });
    // (an enemy of the campaign's is one file under version 2 or 3)
    const v3 = { ...(stalfos as unknown as { [k: string]: Json }), format: "flame.enemy/3" } as Json;
    assert.deepEqual(readEnemyFile(FILE, stalfos as unknown as Json), readEnemyFile(FILE, v3));
    assert.ok(
      /at takes: takes one of the game's enemies/.test(
        (() => {
          try {
            readEnemyFile(FILE, taken());
            return "read";
          } catch (e) {
            return (e as Error).message;
          }
        })(),
      ),
    );
  },

  "takes: what a taken enemy cannot have is refused by name": (_game: FakeGame, assert) => {
    for (const [more, why] of [
      [{ from: "Enemy_Octorok" }, /at from: a taken enemy is the game's own: one of its own \(a copy\)/],
      [{ carrier: "Enemy_Stalfos" }, /at carrier: a taken enemy is the game's own/],
      [{ name: "Big Octorok" }, /at name: is not yet for one of the game's enemies taken/],
      [{ mesh: { file: "x.glb" } }, /at mesh: is not yet/],
      [{ moves: [] }, /at moves: is not yet/],
      [{ takes: "Npc_Kokiri" }, /at takes: "Npc_Kokiri" is not of the form/],
      [{ takes: "octorok" }, /at takes/],
      [{ stats: { life: 0 } }, /at stats\.life/],
      [{ stats: { speed: 2 } }, /at stats: has no field "speed"/],
      [{ stats: { attack: 11 } }, /at stats\.attack/],
    ] as const) {
      const r = refused(taken(more));
      assert.ok(why.test(r), `${JSON.stringify(more)}: ${r}`);
    }
    assert.ok(
      /format: is version 4/.test(
        refused({ format: "enemy/4", id: "octorok", takes: "Enemy_Octorok" } as unknown as Json),
      ),
    );
  },

  "the mod alone over the game's enemies taken: the outputs hold the stated life only, the rules the stated attack and guard; the enemy only named nothing":
    async (game: FakeGame, assert) => {
      await taking(game);
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      const c = game.content!;
      const all = JSON.stringify(c.outputs);
      assert.deepEqual(
        c.results.map((r) => r.kind),
        ["changeActor"],
        `one change of a game actor: ${JSON.stringify(c.results)}`,
      );
      assert.ok(/Enemy_Octorok/.test(JSON.stringify(c.results)), JSON.stringify(c.results));
      assert.ok(all.includes("MaxLife") && all.includes("12"), "the Octorok's life");
      assert.ok(
        !/Enemy_Keese|Enemy_Stalfos/.test(all + JSON.stringify(c.results)),
        "nothing of the Keese (a guard only: a rule) nor of the Stalfos (only named)",
      );
      assert.ok(
        said(game).includes("battles: 3 of the game's enemies taken, 1 given a life of the campaign's"),
        said(game).join(" | "),
      );
      // (the game's own, every one of it: an Octorok and a Keese the game placed, a Stalfos)
      game.setActor("oct", { type: "Enemy_Octorok", file: "Enemy_Octorok", life: 12, maxLife: 12 });
      game.setActor("keese", { type: "Enemy_Keese", file: "Enemy_Keese", life: 8, maxLife: 8 });
      game.setActor("stal", { type: "Enemy_Stalfos", file: "Enemy_Stalfos", life: 24, maxLife: 24 });
      await game.frames(2);
      assert.equal(
        game.damage({ hit: 4, sourceKind: "other", source: "oct", owner: "oct" }).hit,
        8,
        "an Octorok's rock: its attack, twice",
      );
      assert.equal(
        game.damage({ target: "oct", hit: 4, sourceKind: "player" }).hit,
        4,
        "Link's hit on it: its guard not stated, the game's",
      );
      assert.equal(
        game.damage({ target: "keese", hit: 4, sourceKind: "player" }).hit,
        2,
        "Link's hit on a Keese: its guard, halved",
      );
      assert.equal(
        game.damage({ hit: 4, sourceKind: "other", source: "keese", owner: "keese" }).hit,
        4,
        "a Keese's bite: its attack not stated",
      );
      assert.equal(
        game.damage({ hit: 4, sourceKind: "other", source: "stal", owner: "stal" }).hit,
        4,
        "the Stalfos only named: the game's",
      );
      assert.equal(game.damage({ target: "stal", hit: 4, sourceKind: "player" }).hit, 4);
      assert.ok(
        said(game).includes("battles: the game's Enemy_Keese guard, Enemy_Octorok attack changed"),
        said(game).join(" | "),
      );
      assert.deepEqual(game.faults, []);
      assert.deepEqual(
        said(game).filter((l) => /fault|rror/.test(l)),
        [],
      );
    },

  "two files taking one game enemy are refused by name": async (game: FakeGame, assert) => {
    assert.ok(
      /enemies\/two\/enemy\.json at takes: enemies\/one\/enemy\.json takes Enemy_Octorok already/.test(
        await refusedAt(game, "fixture-takes-twice"),
      ),
    );
  },

  "an encounter's foe names the game's enemy, not the file that takes it": async (game: FakeGame, assert) => {
    const why = await refusedAt(game, "fixture-takes-foe");
    assert.ok(
      /encounters\/room\/encounter\.json at waves\[0\]\.foes\[0\]\.enemy: "tough" takes the game's Enemy_Octorok: name the game's enemy \("Enemy_Octorok"\)/.test(
        why,
      ),
      why,
    );
  },
} satisfies Tests;
