// The scenes' runtime with no campaign but a fixture's (test/fixture-play: scenes of shots, a scene whose cinematic
// rings a sound), played by the mod itself over the fake game. The playthrough's flags and the maps as laid are
// stand-ins of the flags and maps mods; the fixture campaign's own code tells the scenes mod an NPC's actor and holds
// the camera, when the test's driver says so. The camera, the controller and the sounds are the fake game's.

import { animSlots, list } from "longshot/actors";
import type { FakeGame, Tests } from "longshot/testing";

import { LIFT } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";

import { mapGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readSceneFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/scene.js";

const FLAGS = "system/campaign-flags";
const MAPS = "system/campaign-maps";
const said = (game: FakeGame) => game.logs.map((l) => l.text);
const overridden = (game: FakeGame): boolean => game.camera.view?.overridden === true;
/** The fixture's map, a map of its own in the game (as the maps mod would lay it out). */
const YARD = mapGameName("yard");
const LAID = { places: [["yard", { game: "Yard", offset: [0, 0, 0], turn: 0, members: ["yard"] }]], grounds: [] };

/** The mod started over a fixture campaign, the flags and maps mods stood in, Link in the yard: `flag` one set as the
 *  flags mod tells it, `reset` the playthrough's flags told again (as the flags mod does at each load). */
async function begin(game: FakeGame, fixture = "test/fixture-play") {
  const flags: { [name: string]: number } = {};
  const mod = game.fakeMod(FLAGS, {
    exports: { all: () => ({ ...flags }), set: (name: string, value: number) => ((flags[name] = value), true) },
  });
  game.fakeMod(MAPS, { exports: { laid: () => LAID, music: () => false } });
  const driver = game.fakeMod("test/driver", {});
  game.addMod(fixture);
  await game.start();
  for (let n = 0; n < 240 && !said(game).some((l) => /; started$/.test(l)); n++) await game.frames(1);
  game.loadSlot(0);
  mod.emit("reset", { flags: {} });
  game.enterMap(YARD, { timeOfDay: 9 });
  game.setPlayer({ position: { x: 0, y: 0, z: 0 } });
  await game.frames(5);
  return {
    flags,
    flag(name: string, value: number) {
      flags[name] = value;
      mod.emit("changed", { name, value });
    },
    reset(now: { [name: string]: number }) {
      for (const k of Object.keys(flags)) delete flags[k];
      Object.assign(flags, now);
      mod.emit("reset", { flags: { ...flags } });
    },
    /** The NPCs spawned where Link is, told to the scenes mod as the mod that spawns them tells it. */
    npcs: (keys: { [npc: string]: string }) => void driver.emit("npcs", keys),
    /** The camera held by another mod (`true`), or let go. */
    camera: (hold: boolean) => void driver.emit("camera", { hold }),
  };
}

async function until(game: FakeGame, done: () => boolean, frames: number): Promise<boolean> {
  for (let n = 0; n < frames; n++) {
    if (done()) return true;
    await game.frames(1);
  }
  return done();
}

export default {
  "no scene starts over flags not read yet: after a load, the playthrough before's flags are not this one's": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await begin(game);
    // (another playthrough loaded, Link in the yard: until the flags mod tells its flags, the copy is the old one's,
    //  where the door's scene is still to play; in this one it was seen)
    game.loadSlot(1);
    t.flag(":DoorOpen", 1);
    await game.frames(60);
    assert.ok(!overridden(game), `nothing played over the flags of the playthrough before: ${said(game).join(" | ")}`);
    t.reset({ ":DoorOpen": 1, ":DoorSeen": 1 });
    await game.frames(60);
    assert.ok(!said(game).some((l) => l.startsWith("scenes: door starts")), "seen in this playthrough: not again");
    // (and in one where it was not: it plays once its flags are read)
    game.loadSlot(2);
    t.reset({ ":DoorOpen": 1 });
    assert.ok(await until(game, () => overridden(game), 60), "not seen here: it plays");
    assert.ok(await until(game, () => !overridden(game), 5 * 60), "to its end");
    assert.equal(t.flags[":DoorSeen"], 1, "seen");
  },

  "a scene starting on one of the game's own flags plays once the game sets it, seen by the campaign's flag; the game's flag only read":
    async (game: FakeGame, assert) => {
      game.setFlag("Event.TestBellRung", 0, { kind: "bool" });
      const t = await begin(game);
      await game.frames(60);
      assert.ok(!said(game).some((l) => l.startsWith("scenes: bell")), "the game's bell not rung: no scene");
      game.setFlag("Event.TestBellRung", 1, { kind: "bool" });
      assert.ok(await until(game, () => overridden(game), 60), `it plays: ${said(game).join(" | ")}`);
      assert.ok(await until(game, () => !overridden(game), 5 * 60), "to its end");
      assert.equal(t.flags[":BellSeen"], 1, "seen: the campaign's flag");
      assert.deepEqual(Object.keys(t.flags), [":BellSeen"], "nothing else of the campaign's set");
      assert.deepEqual(
        game.writes.filter((w) => w.call === "game.flags.set"),
        [],
        "nothing of the game's written",
      );
      await game.frames(120);
      assert.equal(
        said(game).filter((l) => l === "scenes: bell played, BellSeen set").length,
        1,
        `once: ${said(game).join(" | ")}`,
      );
    },
  "flame.scene/2 writes the campaign's flags with their colon, the game's by name for starts alone; a version 1 file reads the same":
    (_game: FakeGame, assert) => {
      const shots = [{ for: 1, eye: [0, 1, 0], look: [0, 0, 1], sets: ":Lit" }];
      const v2 = (o: object) =>
        readSceneFile("s.json", {
          format: "flame.scene/2",
          id: "s",
          map: "m",
          starts: ":Go",
          seen: ":Seen",
          shots,
          ...o,
        } as unknown as Json);
      assert.deepEqual([v2({}).starts, v2({}).seen, v2({}).shots[0].sets], [":Go", "Seen", "Lit"]);
      assert.equal(v2({ starts: "Event.TestBellRung" }).starts, "Event.TestBellRung", "one of the game's, by name");
      assert.throws(() => v2({ seen: "Event.TestSeen" }), /s\.json at seen/, "seen: the campaign's alone");
      assert.throws(
        () => v2({ shots: [{ ...shots[0], sets: "Event.TestLit" }] }),
        /s\.json at shots\[0\]\.sets/,
        "a shot sets the campaign's alone",
      );
      assert.throws(() => v2({ seen: ":Go" }), /would never start/);
      const v1 = readSceneFile("s.json", {
        format: "flame.scene/1",
        id: "s",
        map: "m",
        starts: "Go",
        seen: "Seen",
        shots: [{ ...shots[0], sets: "Lit" }],
      } as unknown as Json);
      assert.deepEqual(v1, v2({}), "the same scene");
    },
  "a cinematic stopped by a map load takes its sounds with it; played to its end, they ring out": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await begin(game);
    t.flag(":SparkLit", 1);
    assert.ok(
      await until(game, () => game.audio.voices.length > 0, 2 * 60),
      `its sound rings: ${JSON.stringify([game.audio.sounds, game.audio.plays])} ${said(game).join(" | ")}`,
    );
    assert.ok(overridden(game), "the camera its own");
    game.setState({ mode: "loading" });
    await game.frames(3);
    assert.ok(!overridden(game), "the camera given back at the load");
    assert.equal(game.audio.voices.length, 0, "its sound stopped with it");
    assert.equal(t.flags[":SparkSeen"] ?? 0, 0, "not seen: it plays again");
    // (back in the yard: it plays again, to its end this time; its sound is left to end by itself)
    game.enterMap(YARD, { timeOfDay: 9 });
    assert.ok(await until(game, () => game.audio.voices.length > 0, 2 * 60), "it plays again");
    const plays = game.audio.plays.length;
    assert.ok(
      await until(game, () => t.flags[":SparkSeen"] === 1, 5 * 60),
      `played to its end: ${said(game).join(" | ")}`,
    );
    assert.equal(t.flags[":SparkDone"], 1, "its timeline's flag set");
    assert.equal(game.audio.plays.length, plays, "rung once this time");
    // (played twice: its sound loaded once and kept, a mod holding 64 sounds at most)
    assert.equal(
      game.audio.sounds.length,
      1,
      `one sound held: ${JSON.stringify(game.audio.sounds.map((x) => x.path))}`,
    );
  },

  "a long frame over a short shot: what the shot sets is set, and Link is put where it puts him": async (
    game: FakeGame,
    assert,
  ) => {
    const t = await begin(game);
    t.flag(":HitchGo", 1);
    assert.ok(await until(game, () => overridden(game), 60), "the scene on");
    await game.frames(40);
    // (a hitch: one frame of half a second, from the first shot past the whole of the second, a tenth of a second)
    await game.frames(1, { dt: 0.5 });
    await game.frames(2);
    assert.equal(t.flags[":HitchLit"], 1, `the shot passed over still set its flag: ${said(game).join(" | ")}`);
    // (the fake game gives Link no character controller, so it takes no move of his: the scene says so, which shows
    //  it asked)
    assert.ok(
      said(game).includes("scenes: hitch: Link not put at his place"),
      `and asked to put Link at its place: ${said(game).join(" | ")}`,
    );
    assert.ok(await until(game, () => t.flags[":HitchSeen"] === 1, 3 * 60), "to its end");
  },

  "a shot's NPC whose actor is made a few frames into the shot sets off from where it stands: never put part of the way":
    async (game: FakeGame, assert) => {
      const t = await begin(game);
      t.flag(":RunnerGo", 1);
      assert.ok(await until(game, () => overridden(game), 60), "the scene on");
      // (half a second into its shot of two, the runner's actor is made and told to the scenes mod)
      await game.frames(30);
      game.setActor("runner", { type: "NpcCommon", file: "Npc_Runner", position: { x: 0, y: LIFT, z: 0 } });
      await game.frames(2);
      const key = list({ file: "Npc_Runner" })[0]?.key;
      assert.ok(key, "the runner listed");
      t.npcs({ runner: key! });
      const moved = () => game.actorWrites.filter((w) => w.key === "runner" && w.position).map((w) => w.position!.x);
      assert.ok(await until(game, () => moved().length > 0, 30), "moved by the scene");
      assert.ok(moved()[0] < 0.5, `its first step a step, not a quarter of the way: ${moved().slice(0, 3).join(" ")}`);
      assert.ok(await until(game, () => t.flags[":RunnerSeen"] === 1, 3 * 60), "to the shot's end");
      assert.ok(moved().at(-1)! > 9.5, `there as the shot ends: ${moved().at(-1)}`);
      assert.ok(
        moved().every((x, i, a) => i === 0 || x - a[i - 1] < 0.5),
        "step by step all the way",
      );
    },

  "a cinematic plays a character of the game's by its actor's name (the nearest to its origin) and the campaign's NPC by its id, each held, then given back":
    async (game: FakeGame, assert) => {
      const t = await begin(game);
      // (two of the game's smiths: one at the forge, one far off, past the 60 m a cinematic looks within)
      game.setActor("smith", { type: "NpcCommon", file: "Npc_Test_Smith", position: { x: 3, y: LIFT, z: 1 } });
      game.setActor("far-smith", { type: "NpcCommon", file: "Npc_Test_Smith", position: { x: 200, y: LIFT, z: 0 } });
      game.setActor("runner", { type: "NpcCommon", file: "Npc_Runner", position: { x: -2, y: LIFT, z: 0 } });
      for (const k of ["smith", "far-smith", "runner"]) game.setFaces(k, ["Act_Hammer", "Cheer"]);
      await game.frames(2);
      const keyOf = (file: string, x: number) =>
        list({ file }).find((a) => Math.round(a.actor.info()?.position?.x ?? NaN) === x)?.key;
      const smith = keyOf("Npc_Test_Smith", 3);
      const runner = keyOf("Npc_Runner", -2);
      assert.ok(smith && runner, "listed");
      t.npcs({ runner: runner! });
      await game.frames(2);
      t.flag(":ForgeLit", 1);
      const playing = (k: string) =>
        game
          .animation(k)
          .slots.map((x) => x.name)
          .filter((n) => n === "Act_Hammer" || n === "Cheer");
      // (held: the game's own play of its body cancelled by the mod's rules)
      const gameMay = (k: string) => game.playAnimation(k, animSlots.body, "Idle");
      assert.ok(
        await until(game, () => t.flags[":ForgeStruck"] === 1, 3 * 60),
        `its timeline ran: ${said(game).join(" | ")}`,
      );
      assert.deepEqual(playing("smith"), ["Act_Hammer"], "the game's smith at the forge hammers");
      assert.deepEqual(playing("far-smith"), [], "not the one far off");
      assert.deepEqual(playing("runner"), ["Cheer"], "the campaign's NPC cheers");
      assert.deepEqual(
        [gameMay("smith"), gameMay("runner"), gameMay("far-smith")],
        [false, false, true],
        "both bodies held: the game's own plays of them cancelled; the far one's not",
      );
      assert.ok(await until(game, () => t.flags[":ForgeSeen"] === 1, 3 * 60), "to its end");
      assert.deepEqual([gameMay("smith"), gameMay("runner")], [true, true], "both given back");
      assert.equal(said(game).filter((l) => /cinematics: .* is not here/.test(l)).length, 0, said(game).join(" | "));
    },

  "a character a cinematic held is given back its own state: what its body played before, asked for again as it is let go":
    async (game: FakeGame, assert) => {
      const t = await begin(game);
      game.setActor("smith", { type: "NpcCommon", file: "Npc_Test_Smith", position: { x: 3, y: LIFT, z: 1 } });
      game.setActor("runner", { type: "NpcCommon", file: "Npc_Runner", position: { x: -2, y: LIFT, z: 0 } });
      for (const k of ["smith", "runner"]) game.setFaces(k, ["Act_Hammer", "Cheer", "Act_Saw", "Act_Stretch"]);
      await game.frames(2);
      const keyOf = (file: string) => list({ file })[0]?.key;
      const runner = keyOf("Npc_Runner");
      assert.ok(keyOf("Npc_Test_Smith") && runner, "listed");
      t.npcs({ runner: runner! });
      // (what each body plays before the cinematic, as the game's own behaviour asked: the smith saws, the runner stretches)
      assert.ok(
        game.playAnimation("smith", animSlots.body, "Act_Saw") &&
          game.playAnimation("runner", animSlots.body, "Act_Stretch"),
      );
      await game.frames(2);
      const body = (k: string) => game.animation(k).slots.find((x) => x.slot === animSlots.body)?.name ?? null;
      t.flag(":ForgeLit", 1);
      assert.ok(
        await until(game, () => body("smith") === "Act_Hammer", 3 * 60),
        `held: the smith hammers (${body("smith")})`,
      );
      assert.ok(await until(game, () => t.flags[":ForgeSeen"] === 1, 3 * 60), "to its end");
      await game.frames(2);
      // (the game's behaviour not asked meanwhile: the state is the cinematic's own asking)
      assert.deepEqual(
        [body("smith"), body("runner")],
        ["Act_Saw", "Act_Stretch"],
        "each given back what it played before",
      );
      assert.deepEqual(game.faults, []);
    },

  "a scene that cannot start while another mod holds the camera starts once it is let go, and gives the controller back":
    async (game: FakeGame, assert) => {
      const t = await begin(game);
      game.input.setPad({ buttons: { a: true } });
      t.camera(true);
      await game.frames(3);
      t.flag(":SparkLit", 1);
      await game.frames(60);
      assert.ok(!said(game).some((l) => l.startsWith("scenes: spark starts")), "not while the camera is another's");
      assert.equal(game.input.gameReads.buttons.a, true, "the controller not kept by the starts that failed");
      assert.equal(
        said(game).filter((l) => l.startsWith("scenes: spark could not start")).length,
        1,
        `said once: ${said(game).join(" | ")}`,
      );
      t.camera(false);
      assert.ok(
        await until(game, () => said(game).some((l) => l.startsWith("scenes: spark starts")), 60),
        "the camera let go: it starts",
      );
      assert.ok(await until(game, () => t.flags[":SparkSeen"] === 1, 5 * 60), "and plays to its end");
      await game.frames(3);
      assert.equal(game.input.gameReads.buttons.a, true, "the controller given back");
    },

  "a faulty cinematic is said as the mod starts, not as its scene begins": async (game: FakeGame, assert) => {
    await begin(game, "test/fixture-faulty");
    await game.frames(10);
    const errors = game.logs.filter((l) => /its cinematic/.test(l.text)).map((l) => l.text);
    assert.ok(
      errors.some((l) => /^scenes: late: its cinematic: .*events\[0\]\.t: wants a number from 0 to 2/.test(l)),
      errors.join(" | "),
    );
    assert.ok(
      errors.some((l) =>
        /^scenes: own: its cinematic: .*its timeline sets ownSeen, the scene's own starts or seen flag/.test(l),
      ),
      errors.join(" | "),
    );
  },

  "a scene whose cinematic is not in its folder is refused when the data is read": async (game: FakeGame, assert) => {
    let fault = "";
    try {
      await begin(game, "test/fixture-missing");
    } catch (e) {
      fault = String(e);
    }
    assert.match(fault, /scenes\/lost\/scene\.json at cinematic: scenes\/lost\/cinematic\.json is not in the campaign/);
  },
} satisfies Tests;
