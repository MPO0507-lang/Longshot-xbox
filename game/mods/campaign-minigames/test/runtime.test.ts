// The minigames' runtime with no campaign but a fixture's (test/fixture-rounds: a minigame its host throws out, one
// whose host is the game's actor, one set out at once, a seek of two hiders), played by the mod itself over the fake
// game. The flags, maps, HUD and dialogs mods are stand-ins (as the game runs the real ones beside it); the fixture
// campaign's own code starts a round as a campaign's talk does, when the test's driver says so. Link, his rupees and the targets are the fake game's.

import { list } from "longshot/actors";
import type { FakeGame, Tests } from "longshot/testing";

const FLAGS = "system/campaign-flags";
const MAPS = "system/campaign-maps";
const HUD = "system/campaign-hud";
const DIALOGS = "system/campaign-dialogs";
const MINIGAMES = "system/campaign-minigames";
const said = (game: FakeGame) => game.logs.map((l) => l.text);
// (a spawn is made up to a second after its ask, then a frame to make it and one to take it)
const SPAWNED = 2 * 60 + 5;
const HERE = { x: 100, y: 0, z: 100 };

/** The buttons of a mod's debug page that show no words: the kit's Button draws its children, and its `label` is
 *  only its name for the help box, so a Button given a label alone is an empty box. */
const emptyButtons = (game: FakeGame, mod: string): string[] =>
  game.ui
    .findAll({ kind: "Pressable" })
    .filter((b) => b.mod === game.ui.debugPage(mod)!.mod && b.props?.label && !game.ui.text(b).trim())
    .map((b) => String(b.props?.label));

/** The mod started over the fixture campaign, the other mods stood in. `flags` the playthrough's as the flags mod
 *  keeps them, `flag` one set as the flags mod tells it, `hud` the dive's line as the HUD mod was last told it,
 *  `start` a round started as a talk starts one, `teller` a host's talk that tells a prize (the dialogs mod's entry). */
async function begin(game: FakeGame, startFlags: { [name: string]: number } = {}) {
  const flags: { [name: string]: number } = { ...startFlags };
  const flagsMod = game.fakeMod(FLAGS, {
    exports: { all: () => ({ ...flags }), set: (name: string, value: number) => ((flags[name] = value), true) },
  });
  game.fakeMod(MAPS, { exports: { laid: () => ({ places: [], grounds: [] }), music: () => false } });
  const lines: { [id: string]: string | null } = {};
  game.fakeMod(HUD, { exports: { show: (id: string, text: string | null) => void (lines[id] = text) } });
  const dialogs = game.fakeMod(DIALOGS, {});
  const driver = game.fakeMod("test/driver", {});
  const fixture = game.addMod("test/fixture-rounds");
  await game.start();
  for (let n = 0; n < 240 && !said(game).includes("minigames: started"); n++) await game.frames(1);
  game.loadSlot(0);
  flagsMod.emit("reset", { flags: { ...flags } });
  game.enterMap("test-yard", { timeOfDay: 9 });
  game.setPlayer({ rupees: 50, maxRupees: 99, position: HERE });
  await game.frames(5);
  return {
    flags,
    flag(name: string, value: number) {
      flags[name] = value;
      flagsMod.emit("changed", { name, value });
    },
    reset: () => flagsMod.emit("reset", { flags: { ...flags } }),
    hud: () => lines.dive ?? null,
    /** What the fixture campaign's talk said of a round it started ("fixture: startRound <id>: on", or why not). */
    asked: () => fixture.logs.map((l) => l.text).filter((l) => l.startsWith("fixture: ")),
    start: (id: string, host?: string) => void driver.emit("start", { id, host: host ?? null }),
    teller: (minigame: string, prize: number) => dialogs.addEntry(`${MINIGAMES}:tellers`, { minigame, prize }),
  };
}

const rupees = (game: FakeGame) => game.spawned.live.filter((s) => /^Obj_Rupee_/.test(s.type));
const made = (game: FakeGame) => rupees(game).filter((s) => s.state === "made" && s.key);
async function until(game: FakeGame, done: () => boolean, frames: number): Promise<boolean> {
  for (let n = 0; n < frames; n++) {
    if (done()) return true;
    await game.frames(1);
  }
  return done();
}
const lastRound = (game: FakeGame) =>
  said(game)
    .filter((l) => /^(toss|plain): (won|lost) /.test(l))
    .at(-1) ?? "";

/** The toss's host placed behind Link: its actor's key, as the game lists it (what a talk names). */
async function thrower(game: FakeGame): Promise<string> {
  game.setActor("thrower", { type: "NpcCommon", file: "Npc_Thrower", position: { x: 100, y: 0, z: 97 } });
  await game.frames(2);
  const key = list({ file: "Npc_Thrower" })[0]?.key;
  if (!key) throw new Error("the host is not listed");
  return key;
}

/** The plain round on: its three rupees set out, its clock running. */
async function plain(game: FakeGame, t: Awaited<ReturnType<typeof begin>>) {
  t.start("plain");
  if (!(await until(game, () => made(game).length === 3, SPAWNED)))
    throw new Error(`no round of three: ${said(game).join(" | ")}`);
  await game.frames(3);
}

/** Every target still there picked up (the game takes it away). */
async function pickAll(game: FakeGame) {
  for (const r of rupees(game)) game.removeActor(r.testKey);
  await game.frames(5);
}

export default {
  "a thrown target the game takes away before the last is down is counted: the round is still won by picking up the rest":
    async (game: FakeGame, assert) => {
      const t = await begin(game);
      t.start("toss", await thrower(game));
      // (the first rupee out, the others still to be thrown: the game takes it away, picked up as it lands on Link)
      assert.ok(await until(game, () => made(game).length >= 1, 4 * 60), `the first thrown: ${said(game).join(" | ")}`);
      assert.ok(rupees(game).length < 3 || made(game).length < 3, "the others still on their way");
      game.removeActor(made(game)[0].testKey);
      // (the rest thrown and down: the camera given back, the clock on)
      assert.ok(
        await until(game, () => made(game).length === 2 && game.camera.view?.overridden !== true, 10 * 60),
        `two left, the throw over: ${JSON.stringify(game.spawned.live)}`,
      );
      await game.frames(10);
      assert.equal(t.hud(), "1 / 3   30 s", "the one gone counted as picked up");
      await pickAll(game);
      assert.match(lastRound(game), /^toss: won /, `won with the two left picked up: ${said(game).join(" | ")}`);
    },

  "while the targets are thrown out the HUD's line counts none picked up": async (game: FakeGame, assert) => {
    const t = await begin(game);
    t.start("toss", await thrower(game));
    assert.ok(await until(game, () => game.camera.view?.overridden === true, 60), "the throw on: the camera on it");
    await game.frames(20);
    assert.equal(t.hud(), "0 / 3   30 s", "none picked up yet");
    assert.ok(await until(game, () => game.camera.view?.overridden !== true, 10 * 60), "the throw over");
    await game.frames(5);
    assert.match(t.hud() ?? "", /^0 \/ 3 {3}(30|29) s$/, "still none, the clock started");
  },

  "the round's clock stands still while the game is paused": async (game: FakeGame, assert) => {
    const t = await begin(game);
    await plain(game, t);
    const before = t.hud();
    // (the pause menu open for 15 s: longer than the round's 10 s)
    game.setState({ mode: "paused" });
    await game.frames(15 * 60);
    assert.equal(lastRound(game), "", `not lost on the pause screen: ${said(game).join(" | ")}`);
    assert.equal(t.hud(), before, "its clock where it was");
    game.setState({ mode: "play" });
    await game.frames(11 * 60);
    assert.match(lastRound(game), /^plain: lost \(time ran out\)/, "back in play, the clock runs out as before");
  },

  "a round the game makes no target of gives its fee back": async (game: FakeGame, assert) => {
    const t = await begin(game);
    game.refuseSpawn("Obj_Rupee_Blue");
    t.start("plain");
    assert.ok(
      await until(game, () => /made none of its targets/.test(lastRound(game)), 25 * 60),
      `the round over: ${said(game).join(" | ")}`,
    );
    await game.frames(3);
    assert.equal(game.player()?.rupees, 50, "the 10 rupees back");
  },

  "a prize still owed to its host's talk is given at once when the next win's takes its place": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await begin(game);
    t.teller("plain", 1);
    t.teller("plain", 2);
    await game.frames(3);
    await plain(game, t);
    await pickAll(game);
    assert.equal(t.flags[":prize.plain"], 1, "the first prize, the heart, owed to its host's talk");
    assert.equal(game.grants.length, 0, "not given by the round");
    // (the talk not had; another round won: its prize, the second, is told by a talk too)
    await plain(game, t);
    await pickAll(game);
    assert.equal(t.flags[":prize.plain"], 2, "the second owed now");
    assert.deepEqual(
      game.grants.map((g) => g.item),
      ["Item_Heart"],
      `the heart given at once, not lost: ${said(game).join(" | ")}`,
    );
    assert.equal(game.player()?.rupees, 30, "the two fees paid, the second prize's rupees its talk's to give");
  },

  "a seek gives its gifts once: nothing is given while the playthrough's flags cannot be written": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await begin(game);
    t.flag(":found-a", 1);
    await game.frames(40);
    assert.equal(game.player()?.rupees, 50, "one hider found: nothing yet");
    // (a load: until the flags mod tells the playthrough's flags again, none can be written; the last hider's flag
    //  is heard meanwhile)
    game.loadSlot(0);
    t.flag(":found-b", 1);
    await game.frames(3 * 60);
    assert.equal(
      game.player()?.rupees,
      50,
      `nothing given while its done flag cannot be kept: ${said(game).join(" | ")}`,
    );
    t.reset();
    await game.frames(2 * 60);
    assert.equal(game.player()?.rupees, 55, "its five rupees, once the flags are read");
    assert.equal(t.flags[":Seek_pair_done"], 1, "done");
    assert.equal(t.flags[":PairFound"], 1, "what it sets");
    await game.frames(2 * 60);
    assert.equal(game.player()?.rupees, 55, "once");
  },

  "a host of the game's (its actor's name) is found in the map by its file: it throws the targets out": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await begin(game);
    // (a second one far off: the nearest to Link throws)
    game.setActor("far-thrower", { type: "NpcCommon", file: "Npc_Test_Thrower", position: { x: 160, y: 0, z: 160 } });
    game.setActor("game-thrower", { type: "NpcCommon", file: "Npc_Test_Thrower", position: { x: 100, y: 0, z: 97 } });
    await game.frames(2);
    t.start("game-toss");
    assert.ok(
      await until(game, () => game.camera.view?.overridden === true, 60),
      `the throw on, no key given: ${t.asked().join(" | ")} | ${said(game).join(" | ")}`,
    );
    assert.deepEqual(t.asked(), ["fixture: startRound game-toss: on"]);
    assert.ok(await until(game, () => rupees(game).length >= 1, 4 * 60), "the first thrown");
    // (it leaves the thrower's hands: the near one's, not the far one's)
    const from = rupees(game)[0].position;
    assert.ok(Math.hypot(from.x - 100, from.z - 97) < 3, `thrown from the thrower near Link: ${JSON.stringify(from)}`);
  },

  "a host of the game's not in the map: the round is refused, said, and nothing is thrown": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await begin(game);
    t.start("game-toss");
    await game.frames(30);
    assert.deepEqual(t.asked(), [
      "fixture: startRound game-toss: its host Npc_Test_Thrower (an actor of the game's) is not in this map near Link: nobody throws its targets out",
    ]);
    assert.equal(rupees(game).length, 0, "no target set out");
    assert.notEqual(game.camera.view?.overridden, true, "no throw");
  },

  "the debug page's row says why a round cannot start": async (game: FakeGame, assert) => {
    await begin(game);
    game.setPlayer({ rupees: 4 });
    game.ui.openDebug(game.manifest.id);
    for (let n = 0; n < 120 && !game.ui.findAll({ kind: "Pressable", label: "Start plain" }).length; n++)
      await game.frames(1);
    await game.frames(5);
    const texts = game.ui.findAll({ kind: "Text" }).map((n) => String((n as { text?: string }).text ?? ""));
    assert.ok(
      texts.some((x) => /cannot start: 10 rupees \(has 4\)/.test(x)),
      texts.join(" | "),
    );
  },

  "every button of the debug page shows its words, not an empty box": async (game: FakeGame, assert) => {
    await begin(game);
    game.ui.openDebug(game.manifest.id);
    for (let n = 0; n < 120 && !game.ui.findAll({ kind: "Pressable", label: "Start plain" }).length; n++)
      await game.frames(1);
    await game.frames(5);
    assert.ok(game.ui.findAll({ kind: "Pressable", label: "Start plain" }).length, "its Start buttons");
    assert.deepEqual(emptyButtons(game, game.manifest.id), [], "every button shows its words");
  },
} satisfies Tests;
