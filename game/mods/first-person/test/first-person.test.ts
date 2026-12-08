// First-person view's tests, on the fake game (Longshot.exe mod test game/mods/first-person; cargo test -p modtool runs
// them too): its row in the Cheats tab, kept for the run only, and the view it makes: an anchor spawned, hidden and bound
// to Link's head, an override that follows it, taken only while a request stands (the row with Enable cheats, or a mod's
// enable()), given back on a map change or a cutscene and made again after it, and waiting while another mod holds the
// camera.

import type { FakeGame, Tests } from "longshot/testing";

/** The caller mod beside it, and ask(op) telling it to call enable() or disable(). */
function caller(game: FakeGame) {
  game.addMod("test/caller");
  const driver = game.fakeMod("test/driver", {});
  return (op: "enable" | "disable") => driver.emit("do", op);
}

/** Frames for the anchor: the game makes a spawn at Link's update once its play clock ticked after the ask (up to a
 *  second), then a frame to make it and one to take it, and a frame for the bind and the view. */
const MADE = 70;

/** Link in a map. */
async function inPlay(game: FakeGame) {
  game.camera.set({ position: { x: 0, y: 2, z: 5 }, target: { x: 0, y: 2, z: 0 }, fov: 50 });
  game.enterMap("test-field").setPlayer({ life: 12, maxLife: 12, position: { x: 0, y: 0, z: 0 } });
}

export default {
  "the row is in the Cheats tab, shown with Enable cheats, kept for the run": async (game, assert) => {
    await game.frames(1);
    const row = game.menuRow("first_person");
    assert.ok(row, "the row in the Insert menu");
    assert.deepEqual([row!.tab, row!.after], ["cheats", "free_camera"]);
    assert.ok(row!.presetExempt, "the quality presets leave it alone");
    game.setSetting("first_person", true);
    await game.frames(1);
    assert.equal(game.optionsLine("first_person"), null, "no line: the run's alone");
  },

  "the row needs Enable cheats; the view is on Link at once, Link hidden, and View bobbing moves it to his head": async (game, assert) => {
    const cheats = game.systemMod("cheats");
    await inPlay(game);
    game.setSetting("first_person", true);
    await game.frames(4);
    assert.equal(game.camera.view?.overridden ?? false, false, "Enable cheats off: the game's view");
    cheats.setSetting("debug_tools", true);
    await game.frames(3);
    assert.equal(game.camera.view?.overridden, true, "the view is the mod's, with no spawn to wait for");
    assert.equal(game.claims.camera, "system/first-person");
    assert.equal(game.spawned.live.length, 0, "no bobbing: no anchor");
    game.setSetting("first_person_bobbing", true);
    for (let i = 0; i < MADE; i++) {
      await game.frames(1);
      assert.equal(game.camera.view?.overridden, true, `bobbing on: still first person at frame ${i}`);
    }
    const [head] = game.attached.live;
    assert.deepEqual([head?.parent, head?.bone, head?.mode], ["Player", "Head", "position"], "bobbing: an anchor on Link's head");
    game.setSetting("first_person_bobbing", false);
    for (let i = 0; i < 3; i++) {
      await game.frames(1);
      assert.equal(game.camera.view?.overridden, true, `bobbing off: still first person at frame ${i}`);
    }
    assert.equal(game.spawned.live.length, 0, "bobbing off: the anchor taken away");
    game.setSetting("first_person", false);
    await game.frames(2);
    assert.equal(game.camera.view?.overridden, false, "off: the game's view again");
    assert.equal(game.claims.camera ?? null, null, "the claim given back");
  },

  "a mod's enable() and disable() hold it without the row, and it stays through a map change": async (game, assert) => {
    const ask = caller(game);
    await inPlay(game);
    ask("enable");
    await game.frames(3);
    assert.equal(game.camera.view?.overridden, true, "a request: on");
    game.enterMap("test-forest");
    await game.frames(1);
    assert.equal(game.claims.camera, "system/first-person", "the camera kept through the load");
    await game.frames(5);
    assert.equal(game.camera.view?.overridden, true, "first person in the next map");
    ask("disable");
    await game.frames(2);
    assert.equal(game.camera.view?.overridden, false, "no request: off");
  },

  "a cutscene has the game's view, and the view comes back after it": async (game, assert) => {
    const ask = caller(game);
    await inPlay(game);
    ask("enable");
    await game.frames(3);
    assert.equal(game.camera.view?.overridden, true, "on in play");
    game.setState({ mode: "movie" });
    await game.frames(2);
    assert.equal(game.camera.view?.overridden, false, "the cutscene's view");
    game.setState({ mode: "play" });
    await game.frames(3);
    assert.equal(game.camera.view?.overridden, true, "on again after it");
  },

  "with bobbing, the anchor gone (broken, taken by the game) keeps first person, and a new one is made": async (game, assert) => {
    const ask = caller(game);
    await inPlay(game);
    game.setSetting("first_person_bobbing", true);
    ask("enable");
    await game.frames(MADE);
    const [first] = game.spawned.live;
    assert.ok(first, "an anchor");
    game.removeActor(first!.testKey);
    await game.frames(2);
    assert.equal(game.camera.view?.overridden, true, "first person on Link while it is gone");
    await game.frames(MADE);
    assert.notEqual(game.spawned.live[0]?.testKey, first!.testKey, "a new anchor");
  },

  "an aim (an item button held, or ZR) has the game's view and stick, and the view comes back after": async (game, assert) => {
    const ask = caller(game);
    await inPlay(game);
    ask("enable");
    await game.frames(3);
    game.input.setPad({ buttons: { x: true } });
    await game.frames(2);
    assert.equal(game.camera.view?.overridden, true, "a tap: still first person");
    await game.frames(8);
    assert.equal(game.camera.view?.overridden, false, "held: the game's own view");
    assert.equal(game.claims.camera ?? null, null, "the camera given back while it aims");
    game.input.setPad({ buttons: { x: false } });
    await game.frames(5);
    assert.equal(game.camera.view?.overridden, false, "just let go: the shot's moment the game's");
    await game.frames(30);
    assert.equal(game.camera.view?.overridden, true, "the aim over: the view again");
    game.input.setPad({ buttons: { zr: true } });
    await game.frames(2);
    assert.equal(game.camera.view?.overridden, false, "ZR: at once");
  },

  "another mod's camera: the request waits": async (game, assert) => {
    const ask = caller(game);
    await inPlay(game);
    game.claimHeldBy("camera", "other/mod");
    ask("enable");
    await game.frames(MADE);
    assert.equal(game.camera.view?.overridden ?? false, false, "not while another mod holds the camera");
    assert.equal(game.spawned.live.length, 0, "no anchor spawned");
  },
} satisfies Tests;
