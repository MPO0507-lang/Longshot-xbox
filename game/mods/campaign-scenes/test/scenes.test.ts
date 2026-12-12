// The scenes in play (game/mods/campaign-scenes/docs/scene.md), with the campaign beside them: Bolder getting up once the boulder pinning
// him is blown apart (data/scenes/bolder-freed): the camera and the controller the scene's for its shots, his body's
// states played (the campaign's NPCs told to this submod by the campaign: npcsHere), then both given back and its
// `seen` flag set, once. A map loading in the middle stops it unseen: it plays again the next time. A shot's NPC playing
// and running (the NPCs the campaign spawns, told to this submod by `npcsHere`) is tested with the campaign's NPCs, in
// its own tests (test/npcs.test.ts: Bolder running out; test/quests.test.ts): beside a submod's tests the
// campaign's entry is stopped.

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import { mapGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { readSceneFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/scene.js";
import { FLAGS, inCampaign, started, storedFlags } from "./campaign.ts";

/** A playthrough already at the campaign's start (its NPCs spawned in its maps), with `flags`: slot 0 loaded. */
function playthrough(game: FakeGame, flags: { [id: string]: number }): void {
  // (begun, its intro seen: the intro plays as a new playthrough arrives in Emberfall, its own test below)
  (game.mod(FLAGS) as AddedFakeMod).seedStorage(
    "save",
    { flags: { "start.begun": 1, IntroSeen: 1, ...flags } },
    { slot: 0 },
  );
  game.loadSlot(0);
}

const overridden = (game: FakeGame): boolean => game.camera.view?.overridden === true;

async function until(game: FakeGame, done: () => boolean, frames = 600): Promise<boolean> {
  for (let n = 0; n < frames && !done(); n += 5) await game.frames(5);
  return done();
}

const said = (game: FakeGame) => game.logs.map((l) => l.text);

export default inCampaign({
  "Bolder's scene plays once the boulder is blown in his chamber: the camera and the controller the scene's, then given back, seen once":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      assert.ok(said(game).includes("scenes: 4 read; started"), said(game).join(" | "));
      playthrough(game, { BoulderBlown: 1 });
      game.input.setPad({ buttons: { a: true } });
      game.enterMap(mapGameName("goron-chamber"), { timeOfDay: 9 });
      assert.ok(await until(game, () => overridden(game)), `the scene took the camera: ${said(game).join(" | ")}`);
      assert.ok(
        said(game).some((t) => t.startsWith("scenes: bolder-freed starts (3 shots")),
        "the scene started",
      );
      assert.equal(game.input.gameReads.buttons.a, false, "Link held still: the game reads no button");
      assert.ok(await until(game, () => !overridden(game)), "the camera given back");
      assert.equal(game.input.gameReads.buttons.a, true, "the controller given back");
      assert.equal(storedFlags(game).BolderFreedSeen, 1, "seen: it never plays again");
      assert.ok(said(game).includes("scenes: bolder-freed played, BolderFreedSeen set"));
      await game.frames(120);
      assert.equal(said(game).filter((t) => t.startsWith("scenes: bolder-freed starts")).length, 1, "played once");
    },

  "a map loading in the middle of a scene stops it unseen: it plays again the next time": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    await started(game);
    playthrough(game, { BoulderBlown: 1 });
    game.enterMap(mapGameName("goron-chamber"), { timeOfDay: 9 });
    assert.ok(await until(game, () => overridden(game)), "the scene took the camera");
    game.enterMap(mapGameName("emberfall"), { timeOfDay: 9 });
    assert.ok(await until(game, () => !overridden(game), 60), "the camera given back at the load");
    assert.equal(storedFlags(game).BolderFreedSeen ?? 0, 0, "not seen");
    assert.ok(said(game).includes("scenes: bolder-freed stopped before its end: it plays again"));
    game.enterMap(mapGameName("goron-chamber"), { timeOfDay: 9 });
    assert.ok(await until(game, () => overridden(game)), "back in his chamber: it plays again");
    assert.equal(said(game).filter((t) => t.startsWith("scenes: bolder-freed starts")).length, 2);
  },

  "the altar's kindling, its cinematic made in Blender: Link posed through its timeline, the blade's look staged and laid on the wood, the flame lit, then all given back":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      playthrough(game, { AltarKindling: 1 });
      game.enterMap(mapGameName("emberfall"), { timeOfDay: 9 });
      // (the fake game's own Link, test key "Player": the two states the timeline plays in his graph)
      game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
      game.setFaces("Player", ["ChargeWait", "CutS3"]);
      assert.ok(await until(game, () => overridden(game)), `the cinematic took the camera: ${said(game).join(" | ")}`);
      assert.ok(
        said(game).some((t) => t.startsWith("scenes: altar-kindled starts (its cinematic, 15.0 s)")),
        said(game).join(" | "),
      );
      // (put and turned: the fake game gives Link no character controller, so it takes no move of his: the cinematic
      // says so and goes on; in the game, Link stands on the altar's step)
      assert.ok(
        said(game).includes("scenes: altar-kindled: cinematics: Link not put at his place"),
        said(game).join(" | "),
      );
      const body = () => game.animation("Player").slots[0].name;
      assert.ok(await until(game, () => body() === "ChargeWait", 300), "the blade raised (its marker at 2.7 s)");
      assert.equal(
        game.playAnimation("Player", 0, "Idle"),
        false,
        "the game's own play of his body cancelled: the pose held",
      );
      assert.ok(await until(game, () => body() === "CutS3", 200), "the strike (4.6 s)");
      assert.equal(storedFlags(game).AltarLit ?? 0, 0, "the brazier still cold");
      // (the blade laid on the wood: its mesh drawn as a prop, from its marker at 7.2 s)
      const models = () => game.gfx.world.shapes.filter((x) => x.kind === "model");
      assert.ok(
        await until(game, () => (storedFlags(game).AltarLit ?? 0) === 1, 400),
        `the flame caught (9.7 s): ${said(game)
          .filter((t) => t.startsWith("scenes"))
          .join(" | ")}`,
      );
      assert.ok(models().length >= 1, "the blade on the wood");
      assert.ok(game.gfx.world.shapes.filter((x) => x.kind === "billboard").length > 0, "fire and sparks standing");
      assert.ok(said(game).includes("scenes: altar-kindled: cinematics: AltarLit set"));
      assert.ok(
        await until(game, () => game.playAnimation("Player", 0, "Idle"), 200),
        "his body the game's again (11.3 s)",
      );
      assert.ok(await until(game, () => !overridden(game), 300), "the camera given back");
      assert.equal(storedFlags(game).AltarKindled, 1, "seen");
      assert.equal(game.gfx.world.shapes.filter((x) => x.kind === "billboard").length, 0, "all it drew taken away");
      assert.equal(game.faults.length, 0, JSON.stringify(game.faults));
    },

  "the intro, as a new playthrough arrives in Emberfall: the altar's last flame dying, the camera finding the smith; Link put by him; seen once":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      playthrough(game, { IntroSeen: 0 });
      game.enterMap(mapGameName("emberfall"), { timeOfDay: 9 });
      game.setPlayer({ position: { x: 0, y: 0, z: 24 } });
      assert.ok(await until(game, () => overridden(game)), `the cinematic took the camera: ${said(game).join(" | ")}`);
      assert.ok(
        said(game).some((t) => t.startsWith("scenes: intro starts (its cinematic, 14.0 s)")),
        said(game).join(" | "),
      );
      assert.ok(
        said(game).includes("scenes: intro: cinematics: Link not put at his place"),
        "put by the smith (the fake game moves no Link)",
      );
      assert.ok(
        await until(game, () => game.gfx.world.shapes.some((x) => x.kind === "billboard"), 60),
        "the last flame",
      );
      assert.ok(
        game.audio.plays.some((p) => p.sound.endsWith("intro/gutter.wav")),
        "the fire guttering",
      );
      assert.ok(await until(game, () => !overridden(game), 15 * 60), "the camera given back");
      assert.equal(storedFlags(game).IntroSeen, 1, "seen");
      assert.equal(game.gfx.world.shapes.length, 0, "all it drew taken away");
      game.enterMap(mapGameName("emberfall"), { timeOfDay: 9 });
      await game.frames(120);
      assert.ok(!overridden(game), "never again");
    },

  "a run that skips the intro (skip=intro): no camera, picture or sound, Link put by the smith, seen as at its end":
    async (game: FakeGame, assert) => {
      game.setSetting("skip", "intro");
      await game.start();
      await started(game);
      playthrough(game, { IntroSeen: 0 });
      game.enterMap(mapGameName("emberfall"), { timeOfDay: 9 });
      game.setPlayer({ position: { x: 0, y: 0, z: 24 } });
      assert.ok(await until(game, () => storedFlags(game).IntroSeen === 1), `seen: ${said(game).join(" | ")}`);
      assert.ok(
        said(game).includes("scenes: intro skipped by the run: what stays after it done"),
        said(game).join(" | "),
      );
      assert.ok(said(game).includes("scenes: intro skipped, IntroSeen set"), said(game).join(" | "));
      assert.ok(
        said(game).includes("scenes: intro: cinematics: Link not put at his place"),
        "put by the smith as the cinematic puts him (the fake game moves no Link)",
      );
      assert.ok(!said(game).some((t) => t.startsWith("scenes: intro starts")), "never played");
      assert.ok(!overridden(game), "the game's camera stayed");
      assert.equal(game.audio.plays.length, 0, "no sound");
      assert.equal(game.gfx.world.shapes.length, 0, "nothing drawn");
      game.enterMap(mapGameName("emberfall"), { timeOfDay: 9 });
      await game.frames(120);
      assert.equal(said(game).filter((t) => t.startsWith("scenes: intro skipped by")).length, 1, "once");
      assert.equal(game.faults.length, 0, JSON.stringify(game.faults));
    },

  "a run that skips a scene of shots ends it as its shots would leave it, the others played": async (
    game: FakeGame,
    assert,
  ) => {
    game.setSetting("skip", "bolder-freed+other");
    await game.start();
    await started(game);
    playthrough(game, { BoulderBlown: 1 });
    game.enterMap(mapGameName("goron-chamber"), { timeOfDay: 9 });
    assert.ok(await until(game, () => storedFlags(game).BolderFreedSeen === 1), `seen: ${said(game).join(" | ")}`);
    assert.ok(said(game).includes("scenes: bolder-freed skipped, BolderFreedSeen set"), said(game).join(" | "));
    assert.ok(!overridden(game), "the game's camera stayed");
    assert.equal(game.faults.length, 0, JSON.stringify(game.faults));
  },

  "scene: Link's pose and place, and a flag set by a shot": (_game: FakeGame, assert) => {
    const scene = (shot: object) => ({
      format: "flame.scene/1",
      id: "s",
      map: "m",
      starts: "Go",
      seen: "Seen",
      shots: [{ for: 1, eye: [0, 1, 0], look: [0, 0, 1], ...shot }],
    });
    const s = readSceneFile("s.json", scene({ link: { play: "ChargeWait", at: [1, 0, 2], face: 90 }, sets: "Lit" }));
    assert.deepEqual(s.shots[0].link, { play: "ChargeWait", at: [1, 0, 2], face: 90 });
    assert.equal(s.shots[0].sets, "Lit");
    assert.throws(() => readSceneFile("s.json", scene({ link: {} })), /"play", "at" or both/);
    assert.throws(() => readSceneFile("s.json", scene({ link: { play: "CutS3", face: 90 } })), /wants "at"/);
    assert.throws(() => readSceneFile("s.json", scene({ sets: "Seen" })), /own starts or seen/);
    assert.throws(() => readSceneFile("s.json", scene({ sets: "not a flag" })), /sets/);
  },

  "no scene plays in a map before its flag rises": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    playthrough(game, {});
    game.enterMap(mapGameName("goron-chamber"), { timeOfDay: 9 });
    await game.frames(120);
    assert.equal(overridden(game), false, "the game's camera");
    assert.ok(!said(game).some((t) => t.includes(" starts (")), said(game).join(" | "));
  },
  "the player skips a scene the game's own way: its skip prompt shown by the top face button, Plus while it shows skips":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      playthrough(game, { BoulderBlown: 1 });
      game.enterMap(mapGameName("goron-chamber"), { timeOfDay: 9 });
      assert.ok(await until(game, () => overridden(game)), `the scene took the camera: ${said(game).join(" | ")}`);
      assert.equal(game.skipPromptShown, false, "no prompt until the player asks");
      game.input.setPad({ buttons: { plus: true } });
      await game.frames(3);
      game.input.setPad({ buttons: { plus: false } });
      assert.ok(overridden(game), "Plus with no prompt shown: still playing");
      game.input.setPad({ buttons: { x: true } });
      await game.frames(3);
      game.input.setPad({ buttons: { x: false } });
      assert.equal(game.skipPromptShown, true, "the top face button shows the game's prompt");
      assert.ok(overridden(game), "still playing");
      game.input.setPad({ buttons: { plus: true } });
      assert.ok(await until(game, () => !overridden(game), 10), "skipped: the camera given back");
      assert.equal(game.skipPromptShown, false, "the prompt gone");
      await game.frames(5);
      assert.equal(game.input.gameReads.buttons.plus, false, "the skip's press kept from the game");
      game.input.setPad({ buttons: { plus: false } });
      assert.equal(storedFlags(game).BolderFreedSeen, 1, "seen");
      assert.ok(said(game).includes("scenes: bolder-freed skipped by the player"), said(game).join(" | "));
      assert.equal(game.faults.length, 0, JSON.stringify(game.faults));
    },

  "the game's skip prompt goes with the scene played through": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    playthrough(game, { BoulderBlown: 1 });
    game.enterMap(mapGameName("goron-chamber"), { timeOfDay: 9 });
    assert.ok(await until(game, () => overridden(game)), "the scene took the camera");
    game.input.setPad({ buttons: { x: true } });
    await game.frames(3);
    game.input.setPad({ buttons: { x: false } });
    assert.equal(game.skipPromptShown, true, "shown");
    assert.ok(await until(game, () => !overridden(game)), "played through");
    await game.frames(2);
    assert.equal(game.skipPromptShown, false, "closed with the scene");
    assert.ok(said(game).includes("scenes: bolder-freed played, BolderFreedSeen set"), said(game).join(" | "));
  },

  "the player skips a cinematic midway: its events still to come done (the flame lit), all it drew taken away, seen":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      playthrough(game, { AltarKindling: 1 });
      game.enterMap(mapGameName("emberfall"), { timeOfDay: 9 });
      game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
      game.setFaces("Player", ["ChargeWait", "CutS3"]);
      assert.ok(await until(game, () => overridden(game)), `the cinematic took the camera: ${said(game).join(" | ")}`);
      await game.frames(30);
      assert.equal(storedFlags(game).AltarLit ?? 0, 0, "the flame not lit yet (9.7 s)");
      game.input.setPad({ buttons: { x: true } });
      await game.frames(2);
      game.input.setPad({ buttons: { x: false } });
      assert.equal(game.skipPromptShown, true, "X shows the game's prompt over the cinematic");
      game.input.setPad({ buttons: { plus: true } });
      assert.ok(await until(game, () => !overridden(game), 20), "the camera given back");
      game.input.setPad({ buttons: { plus: false } });
      assert.equal(storedFlags(game).AltarLit, 1, "its flag still to come set");
      assert.equal(storedFlags(game).AltarKindled, 1, "seen");
      assert.equal(
        game.gfx.world.shapes.filter((x) => x.kind === "billboard" || x.kind === "model").length,
        0,
        "all it drew taken away",
      );
      assert.ok(said(game).includes("scenes: altar-kindled skipped by the player"), said(game).join(" | "));
      assert.ok(await until(game, () => game.playAnimation("Player", 0, "Idle"), 30), "his body the game's again");
      assert.equal(game.faults.length, 0, JSON.stringify(game.faults));
    },

  "without the game's prompt, a scene plays through: its button does nothing": async (game: FakeGame, assert) => {
    game.allowSkipPrompt(false);
    await game.start();
    await started(game);
    assert.ok(
      said(game).includes("scenes: this Longshot has no game.skipPrompt: the scenes play unskippable"),
      said(game).join(" | "),
    );
    playthrough(game, { BoulderBlown: 1 });
    game.enterMap(mapGameName("goron-chamber"), { timeOfDay: 9 });
    assert.ok(await until(game, () => overridden(game)), "the scene took the camera");
    game.input.setPad({ buttons: { plus: true } });
    await game.frames(10);
    assert.ok(overridden(game), "still playing");
    assert.ok(await until(game, () => !overridden(game)), "played through");
    assert.ok(said(game).includes("scenes: bolder-freed played, BolderFreedSeen set"), said(game).join(" | "));
  },

  "scene: skippable unless it says false": (_game: FakeGame, assert) => {
    const scene = (more: object) => ({
      format: "flame.scene/1",
      id: "s",
      map: "m",
      starts: "Go",
      seen: "Seen",
      shots: [{ for: 1, eye: [0, 1, 0], look: [0, 0, 1] }],
      ...more,
    });
    assert.equal(readSceneFile("s.json", scene({})).skippable, true, "by default");
    assert.equal(readSceneFile("s.json", scene({ skippable: false })).skippable, false);
    assert.throws(() => readSceneFile("s.json", scene({ skippable: "no" })), /true or false/);
  },
}) satisfies Tests;
