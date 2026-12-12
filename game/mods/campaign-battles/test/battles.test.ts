// The battles system: the Forge's Guardian waits for :FlameBladeForged, then two small foes (the game's Octorok and the Grave
// Stalfos, a copy of the game's Stalfos with two moves of the campaign's: a leap-slam and a bone throw) and the Cinder
// Golem (one of the campaign's own, carried by a Stalfos for its life, hit box and damage events, its stats as rules,
// and its Blender rig of six parts drawn on it in place of the Stalfos's look, played by its clips with its own
// sounds). The moves' steps, the reader's refusals, the cues and an own enemy's reading: steps.test.ts. Won: :GuardianDown and a hundred rupees. A
// dungeon room's two Stalfos are modelled in test/model/encounter/.

import { list } from "longshot/actors";
import { mapGameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import type { FakeGame, Tests } from "longshot/testing";

import { readEncounterFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/encounter.js";
import { readEnemyFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/battles/enemy.js";
import { angles, place, slerp } from "../vendor/@longshot/campaign-lib@0.1.0/dist/rigs/pose.js";
import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { campaignTab, inCampaign, ownPage, started, storedFlags } from "./campaign.ts";
import room from "./model/encounter/stalfos-room.json" with { type: "json" };
import octorok from "./model/enemy/stronger-octorok.json" with { type: "json" };

type Def = { id?: string; from?: string; components?: { Life?: { [k: string]: number } } };
const decls = (game: FakeGame, kind: string): Def[] =>
  (game.content!.plan as { decls: { kind: string; def: Def }[] }).decls
    .filter((d) => d.kind === kind)
    .map((d) => d.def);

/** The campaign enemies' game names, as the mod's content made them. */
const names = (game: FakeGame) => game.content!.names;
const texts = (game: FakeGame) => game.ui.findAll({ kind: "Text" }).map((n) => String(n.text ?? ""));
const flags = (game: FakeGame) => storedFlags(game);
const plays = (game: FakeGame, sound: string) => game.audio.plays.filter((p) => p.sound === sound).length;
// (the foes' models and what they throw: not the hall's own look, the map's model drawn from 2 km)
const models = (game: FakeGame) => game.gfx.world.shapes.filter((s) => s.kind === "model" && s.maxDistance < 2000);
// (a spawn is made up to a second after its ask, then a frame to make it and one to take it)
const SPAWNED = 2 * 60 + 5;
// (the arena: the Cinder Hall, a map of the campaign's, its scene lifted 100 m in the game)
const HALL = mapGameName("cinder-hall");
const near = (a: number, b: number, d = 0.01) => Math.abs(a - b) <= d;

/** The buttons of a mod's debug page that show no words: the kit's Button draws its children, and its `label` is
 *  only its name for the help box, so a Button given a label alone is an empty box. */
const emptyButtons = (game: FakeGame, mod: string): string[] =>
  game.ui
    .findAll({ kind: "Pressable" })
    .filter((b) => b.mod === game.ui.debugPage(mod)!.mod && b.props?.label && !game.ui.text(b).trim())
    .map((b) => String(b.props?.label));

/** A foe killed as the game kills one: its life to 0 (the game's `died`), then taken away. */
async function kill(game: FakeGame, key: string): Promise<void> {
  game.setActor(key, { life: 0 });
  await game.frames(1);
  game.removeActor(key);
}

async function until(game: FakeGame, done: () => boolean, frames: number): Promise<boolean> {
  for (let n = 0; n < frames; n++) {
    if (done()) return true;
    await game.frames(1);
  }
  return done();
}

/** A campaign flag set or cleared through the debug page's Flags tab, whatever it was (the tests share one playthrough). */
async function flag(game: FakeGame, name: string, on: boolean) {
  await campaignTab(game, "Flags");
  const b = game.ui.findAll({ kind: "Pressable", label: `${on ? "Set" : "Clear"} ${name}` });
  if (b.length) {
    game.ui.activate(b[0]);
    await game.frames(5);
  }
}

/** The arena's ground a metre and a half up, as a navmesh: the data's spots are at the hall's floor (100). */
const RAISED = [{ min: { x: -15, z: -15 }, max: { x: 15, z: 15 }, y: 101.5 }];

async function startBattle(game: FakeGame, navmesh: Parameters<FakeGame["navmesh"]>[0] = null) {
  await game.start();
  await started(game);
  game.loadSlot(0);
  game.enterMap(HALL, { timeOfDay: 9 });
  game.navmesh(navmesh);
  game.setPlayer({ rupees: 10, maxRupees: 500, life: 12, maxLife: 12, position: { x: 0, y: 0, z: 0 } });
  await ownPage(game);
  const stop = game.ui.findAll({ kind: "Pressable", label: "Stop forge-guardian" });
  if (stop.length) {
    game.ui.activate(stop[0]);
    await game.frames(5);
  }
  await flag(game, ":GuardianDown", false);
  await flag(game, ":FlameBladeForged", true);
  await ownPage(game);
  game.ui.activate(game.ui.find({ kind: "Pressable", label: "Start forge-guardian" }));
  game.ui.closeDebug();
  await game.frames(SPAWNED);
}

/** The first wave down; the golem made, its look given, its key. */
async function toGolem(game: FakeGame) {
  await startBattle(game);
  for (const s of game.spawned.live) await kill(game, s.testKey);
  await until(game, () => game.spawned.live.some((s) => s.state === "made"), SPAWNED);
  await game.frames(2);
  const golem = game.spawned.live[0];
  // (its model comes after the spawn: in the fake game, when the test gives it one)
  game.setActor(golem.testKey, {
    visible: true,
    life: 80,
    maxLife: 80,
    movable: true,
    body: true,
    velocity: { x: 0, y: 0, z: 0 },
  });
  await game.frames(3);
  return golem;
}

/** Where a foe stands now (the fake game's AI does not move it: a test places Link from it). */
const here = (game: FakeGame, key: string) => list({ key })[0]!.position!;

/** Link put `dz` metres from the Stalfos along z (and `y` up, when given); where he is. */
function linkFrom(game: FakeGame, key: string, dz: number, y?: number) {
  const p = here(game, key);
  const at = { x: p.x, y: y ?? p.y, z: p.z + dz };
  game.setPlayer({ position: at });
  return at;
}

const stalfos = (game: FakeGame) => game.spawned.live.find((s) => s.type === names(game).GraveStalfos)!;

export default inCampaign({
  "the golem is its own, carried by a Stalfos with eighty quarter hearts; the Stalfos a copy of the game's Stalfos":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      const golem = decls(game, "actor").find((d) => d.id === "CinderGolem");
      assert.equal(golem?.from, "Enemy_Stalfos", "its carrier: Link's sword hurts it, it stays by day");
      assert.deepEqual(golem?.components?.Life, { "LifeParameters/MaxLife": 80 });
      assert.equal(decls(game, "actor").find((d) => d.id === "GraveStalfos")?.from, "Enemy_Stalfos");
    },

  "the golem's carrier: its look hidden, its own blows nothing": async (game: FakeGame, assert) => {
    const golem = await toGolem(game);
    assert.equal(golem.type, names(game).CinderGolem);
    assert.ok(
      game.actorWrites.some((w) => (w.key === golem.key || w.key === golem.testKey) && w.visible === false),
      "the Stalfos's look hidden",
    );
    assert.deepEqual(
      game.damage({ hit: 4, sourceKind: "other", source: golem.testKey, owner: golem.testKey }).hit,
      0,
      "a Stalfos's own swipe does nothing",
    );
    assert.equal(
      game.damage({ hit: 4, sourceKind: "other", source: null, owner: null }).hit,
      4,
      "another's hit as it was",
    );
  },

  "the golem the game takes away alive is made again where it was, not won": async (game: FakeGame, assert) => {
    const golem = await toGolem(game);
    game.setActor(golem.testKey, { life: 50 });
    await game.frames(2);
    // (the game takes it away, its life left: no death)
    game.removeActor(golem.testKey);
    assert.ok(
      await until(
        game,
        () => game.spawned.live.some((s) => s.testKey !== golem.testKey && s.type === golem.type && s.state === "made"),
        SPAWNED,
      ),
      "made again where it was",
    );
    await game.frames(3);
    assert.equal(flags(game).GuardianDown ?? 0, 0, "the battle not won with the golem alive");
    assert.ok(texts(game).includes("Wave 2 / 2   1 left"), texts(game).join(" | "));
  },

  "two small foes, then the golem in its six parts; won: the flag and the rupees": async (game: FakeGame, assert) => {
    await startBattle(game);
    const first = game.spawned.live.map((s) => s.type).sort();
    assert.deepEqual(first, ["Enemy_Octorok", names(game).GraveStalfos].sort(), "the first wave");
    assert.ok(texts(game).includes("Wave 1 / 2   2 left"), texts(game).join(" | "));

    const golem = await toGolem(game);
    assert.equal(golem.type, names(game).CinderGolem, "the campaign's copy");
    assert.equal(models(game).length, 6, "its six parts");
    assert.ok(
      models(game).every((s) => s.follow !== null && s.scale === 1.4),
      JSON.stringify(models(game)[0]),
    );
    assert.ok(
      game.actorWrites.some((w) => w.visible === false),
      "its carrier's look hidden",
    );

    await kill(game, golem.testKey);
    await game.frames(3);
    assert.equal(flags(game).GuardianDown, 1);
    assert.equal(game.player()?.rupees, 110, "a hundred rupees");
    assert.equal(models(game).length, 0, "its parts let go");
  },

  "the bone trial: two Stalfos each time Link walks back into the arena, 20 rupees a win; not again while he stays":
    async (game: FakeGame, assert) => {
      await startBattle(game);
      await ownPage(game);
      game.ui.activate(game.ui.find({ kind: "Pressable", label: "Stop forge-guardian" }));
      await game.frames(5);
      await flag(game, ":FlameBladeForged", false);
      await flag(game, ":BladeFullForged", true);
      game.ui.closeDebug();
      game.setPlayer({ rupees: 10, position: { x: 0, y: 100, z: 12 } });
      await game.frames(10);
      assert.equal(game.spawned.live.length, 0, "the stopped battle's foes gone, none yet");
      for (let round = 1; round <= 2; round++) {
        game.setPlayer({ position: { x: 0, y: 100, z: 0 } });
        assert.ok(
          await until(game, () => game.spawned.live.filter((s) => s.state === "made").length === 2, SPAWNED),
          `round ${round}: two foes`,
        );
        assert.ok(
          game.spawned.live.every((s) => s.type === names(game).GraveStalfos),
          "both Grave Stalfos",
        );
        for (const st of game.spawned.live) await kill(game, st.testKey);
        await game.frames(3);
        assert.equal(game.player()?.rupees, 10 + 20 * round, `round ${round}: 20 rupees`);
        await game.frames(3 * 60);
        assert.equal(game.spawned.live.length, 0, `round ${round}: not again while Link stays in the arena`);
        game.setPlayer({ position: { x: 0, y: 100, z: 12 } });
        await game.frames(5);
      }
      await flag(game, ":BladeFullForged", false);
      game.ui.closeDebug();
    },

  "the golem walks, is hit and falls in its own clips, with its own sounds": async (game: FakeGame, assert) => {
    const golem = await toGolem(game);
    const arm = () => models(game)[0].rotation!;
    const still = arm();
    game.setActor(golem.testKey, { velocity: { x: 0, y: 0, z: 1.6 } });
    await game.frames(40);
    assert.ok(
      !near(arm().pitch, still.pitch, 2) || !near(arm().yaw, still.yaw, 2),
      `the arm swings: ${JSON.stringify([still, arm()])}`,
    );
    assert.ok(
      plays(game, "enemies/cinder-golem/sounds/step.wav") >= 1,
      `its steps heard: ${JSON.stringify(list({ key: golem.key ?? "" })[0])} ${JSON.stringify(game.audio.plays)}`,
    );

    game.setActor(golem.testKey, { velocity: { x: 0, y: 0, z: 0 } });
    game.damage({ target: golem.testKey, hit: 4, sourceKind: "player" });
    await game.frames(3);
    assert.equal(plays(game, "enemies/cinder-golem/sounds/hurt.wav"), 1, "its crack when hit");

    game.setActor(golem.testKey, { life: 0 });
    await game.frames(70);
    assert.equal(plays(game, "enemies/cinder-golem/sounds/death.wav"), 1, "its crumble");
    assert.equal(models(game).length, 6, "its parts shown while it falls");
    const body = models(game)[2];
    assert.ok(body.rotation!.pitch < -20, `its body falls forward: ${JSON.stringify(body.rotation)}`);
  },

  "the golem walks to Link itself, held where the campaign has it (no charge), and strikes the ground round it": async (
    game: FakeGame,
    assert,
  ) => {
    const golem = await toGolem(game);
    const start = golem.position;
    // (Link 8 m in front: it walks to him at its speed, turned to him, and stops 2.2 m from him)
    game.setPlayer({ life: 12, position: { x: start.x, y: start.y, z: start.z + 8 } });
    const writes = game.actorWrites.length;
    await game.frames(60);
    const moved = game.actorWrites
      .slice(writes)
      .filter((w) => w.key === golem.testKey && w.position)
      .map((w) => w.position!);
    assert.ok(moved.length > 50, `held each frame: ${moved.length}`);
    const went = moved.at(-1)!.z - start.z;
    assert.ok(went > 1.4 && went < 1.8, `1.6 m in a second: ${went}`);
    assert.ok(
      moved.every((p) => near(p.x, start.x) && near(p.y, start.y)),
      "straight to him, on its ground",
    );
    // (the game's own push, a Moblin's charge: overruled by the place it is held to the next frame)
    game.setActor(golem.testKey, { position: { x: start.x, y: start.y, z: start.z + 2.5 } });
    await game.frames(2);
    const back = game.actorWrites.filter((w) => w.key === golem.testKey && w.position).at(-1)!.position!;
    assert.ok(back.z - start.z < 2, `held, not charged: ${JSON.stringify(back)}`);
    // (near him: it stops, and a ring round it shows the slam coming; Link inside it is hit as it strikes)
    assert.ok(
      await until(game, () => game.gfx.world.shapes.some((s) => s.kind === "circle"), 8 * 60),
      "the slam's ring",
    );
    const ring = game.gfx.world.shapes.find((s) => s.kind === "circle")!;
    assert.equal(ring.radius, 3);
    const at = game.actorWrites.filter((w) => w.key === golem.testKey && w.position).at(-1)!.position!;
    const gap = start.z + 8 - at.z;
    assert.ok(
      gap >= 2.15 && gap <= 2.8,
      `it slams once he is inside its ring (2.8 m of its 3), never nearer than 2.2 m: ${gap}`,
    );
    assert.ok(await until(game, () => (game.player()?.life ?? 12) < 12, 2 * 60), "Link hit by the slam");
    assert.equal(game.player()?.life, 6, "four quarter hearts, times its attack 1.5");
    assert.ok(await until(game, () => !game.gfx.world.shapes.some((s) => s.kind === "circle"), 60), "the ring gone");
  },

  "the Stalfos leaps at Link and lands on him": async (game: FakeGame, assert) => {
    await startBattle(game);
    const st = stalfos(game);
    game.setPlayer({ life: 12 });
    // (6 m away: in the leap's range, 3 to 9 m; it walks to him meanwhile, and leaps once the leap is ready)
    const link = linkFrom(game, st.key!, 6);
    assert.ok(
      await until(game, () => game.gfx.world.shapes.some((s) => s.kind === "circle"), 5 * 60),
      "a ring where it will land",
    );
    const ring = game.gfx.world.shapes.find((s) => s.kind === "circle")!;
    assert.ok(near(ring.a.z, link.z) && ring.radius === 2.5, JSON.stringify(ring));
    assert.ok(await until(game, () => plays(game, "enemies/grave-stalfos/sounds/land.wav") === 1, 3 * 60), "it lands");
    assert.equal(plays(game, "enemies/grave-stalfos/sounds/leap.wav"), 1);
    // (its landing stomps: the controller shaken, a shockwave spreading wider than its ring)
    assert.ok(
      game.input.rumbles.some((r) => r.strength === 0.6 && r.seconds === 0.25),
      JSON.stringify(game.input.rumbles),
    );
    await game.frames(18);
    assert.ok(
      game.gfx.world.shapes.some((s) => s.kind === "circle" && (s.radius ?? 0) > 2.6),
      `the shockwave: ${JSON.stringify(game.gfx.world.shapes.filter((s) => s.kind === "circle").map((s) => s.radius))}`,
    );
    const arc = game.actorWrites.filter((w) => w.position).map((w) => w.position!.y);
    assert.ok(Math.max(...arc) > 2, `in an arc: ${JSON.stringify(game.actorWrites.slice(0, 4))} ${st.key}`);
    await game.frames(2);
    assert.ok((game.player()?.life ?? 12) <= 8, "a heart off Link (a bone may have hit him too, as it walked in)");
    assert.ok(
      game.actorWrites.some(
        (w) => (w as { key?: string; damage?: number }).key === "link" && (w as { damage?: number }).damage === 4,
      ),
      "through the game's own damage path (a hit on him), not a write of his life",
    );
    await game.frames(30);
    assert.ok(!game.gfx.world.shapes.some((s) => s.kind === "circle"), "the ring gone");
  },

  "the Stalfos is not walked by the campaign: on the map's navmesh the game's own AI moves it, its body the game's":
    async (game: FakeGame, assert) => {
      await startBattle(game);
      const st = stalfos(game);
      // (16 m away: farther than its leap and its throw reach, where a walker of the campaign's would step to him)
      linkFrom(game, st.key!, 16);
      await game.frames(30);
      assert.ok(
        !game.actorWrites.some((w) => w.key === st.testKey && w.position),
        `never placed by the campaign: ${JSON.stringify(game.actorWrites.filter((w) => w.key === st.testKey).slice(0, 3))}`,
      );
      assert.equal(
        game.playAnimation(st.testKey, 0, "Idle"),
        true,
        "the game's own plays of its body are not cancelled",
      );
    },

  "on a navmesh, the foes stand on its ground and the leap lands on the ground under Link": async (
    game: FakeGame,
    assert,
  ) => {
    await startBattle(game, RAISED);
    const ys = game.spawned.live.map((s) => s.position.y);
    assert.ok(
      ys.length === 2 && ys.every((y) => near(y, 101.5)),
      `on the ground: ${JSON.stringify(game.spawned.live)}`,
    );
    const st = stalfos(game);
    // (Link in a jump over the ground: the ring on the ground under him, not in the air)
    const link = linkFrom(game, st.key!, 6, 103);
    assert.ok(await until(game, () => game.gfx.world.shapes.some((s) => s.kind === "circle"), 5 * 60), "a ring");
    await game.frames(3);
    const ring = game.gfx.world.shapes.find((s) => s.kind === "circle")!;
    assert.ok(near(ring.a.y, 101.55) && near(ring.a.z, link.z), JSON.stringify(ring));
  },

  "the Battles tab says the navmesh is there and finds the ground under Link": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    game.enterMap(HALL, { timeOfDay: 9 });
    game.navmesh(RAISED);
    game.setPlayer({ position: { x: 0, y: 103, z: 0 } });
    await ownPage(game);
    assert.ok(
      texts(game).some((t) => t.startsWith("Navmesh: the game answers")),
      texts(game).join(" | "),
    );
    game.ui.activate(game.ui.find({ kind: "Pressable", label: "Ground under Link" }));
    await game.frames(3);
    assert.ok(texts(game).includes("ground under Link: 0.00, 101.50, 0.00 (1.50 m from him)"), texts(game).join(" | "));
  },

  "the Stalfos throws a spinning bone that hits Link from afar": async (game: FakeGame, assert) => {
    await startBattle(game);
    const st = stalfos(game);
    game.setPlayer({ life: 12 });
    linkFrom(game, st.key!, 12);
    // (its arm raised and its body twisted into the throw: its Blender clip on its bones, Spine_2 the fake game's own)
    const twist = () => game.bones(st.testKey).bones.Spine_2?.rotation.yaw ?? 0;
    let most = 0;
    assert.ok(
      await until(
        game,
        () => {
          most = Math.max(most, twist());
          return plays(game, "enemies/grave-stalfos/sounds/throw.wav") === 1;
        },
        4 * 60,
      ),
      "a throw",
    );
    await game.frames(2);
    most = Math.max(most, twist());
    assert.ok(most > 20, `the body twisted into it as the bone leaves (the clip's 25 at its release): ${most}`);
    const bone = models(game).find((s) => s.follow === null);
    assert.ok(bone, "the bone flies");
    const z0 = bone!.a.z;
    await game.frames(10);
    const now = models(game).find((s) => s.id === bone!.id);
    assert.ok(now && now.a.z > z0 + 1, "toward Link");
    assert.ok(
      await until(game, () => plays(game, "enemies/grave-stalfos/sounds/bone-hit.wav") === 1, 3 * 60),
      "it clacks on him",
    );
    await game.frames(2);
    assert.equal(
      game.player()?.life,
      10,
      `half a heart off Link: ${JSON.stringify(game.audio.plays.map((p) => [p.frame, p.sound]))}`,
    );
    assert.ok(!models(game).some((s) => s.id === bone!.id), "the bone let go");
    await game.frames(40);
    assert.equal(twist(), 0, "the clip over: the game's own animation alone");
  },

  "Link's shield up (targeting, a shield equipped) and facing the bone takes it: a clack, no hit; no shield or turned away, the bone hits him":
    async (game: FakeGame, assert) => {
      await startBattle(game);
      const st = stalfos(game);
      game.setPlayer({ life: 12 });
      // (Link 12 m off before each bone, as it walks to him; targeting, his body in the game's lock-on state, which
      // raises his shield; facing the Stalfos, -z: yaw 180; the fake game's Link has no facing: a Player of the test's
      // gives it)
      let yaw = 180;
      let shield = false;
      const standOff = () => {
        const at = linkFrom(game, st.key!, 12);
        game.setActor("link", { type: "Player", position: at, rotation: { yaw, pitch: 0, roll: 0 } });
        if (shield) game.setActor("shield", { file: "Weapon_Shield_Deku", position: { ...at, y: at.y + 0.8 } });
      };
      standOff();
      // (it walks to him between bones: put off again once within its leap's reach, 9 m, while no bone flies)
      const keepOff = () => {
        const p = here(game, st.key!);
        const l = game.player()!.position!;
        if (Math.hypot(p.x - l.x, p.z - l.z) < 9.5 && !models(game).some((m) => m.follow === null)) standOff();
      };
      game.setFaces("Player", ["LockOnWait"]);
      game.playAnimation("Player", 0, "LockOnWait");
      // (no shield equipped: the lock-on is only a stance, the bone hits)
      assert.ok(
        await until(game, () => (keepOff(), plays(game, "enemies/grave-stalfos/sounds/bone-hit.wav") === 1), 6 * 60),
        "a bone",
      );
      await game.frames(2);
      assert.equal(game.player()?.life, 10, "no shield on him: hit");
      game.setPlayer({ life: 12 });
      // (the Deku Shield equipped: the game's actor of it on him)
      shield = true;
      standOff();
      assert.ok(
        await until(game, () => (keepOff(), plays(game, "enemies/grave-stalfos/sounds/bone-hit.wav") === 2), 8 * 60),
        "it clacks on his shield",
      );
      await game.frames(2);
      assert.equal(game.player()?.life, 12, "the shield took it: no hit");
      // (turned away from it: the next bone hits)
      yaw = 0;
      standOff();
      assert.ok(
        await until(game, () => (keepOff(), plays(game, "enemies/grave-stalfos/sounds/bone-hit.wav") === 3), 8 * 60),
        "a third bone",
      );
      await game.frames(2);
      assert.equal(game.player()?.life, 10, "his back to it: half a heart off");
    },

  "a move's shieldable reads: true unless the data says false; a version 1 move reads as its steps": (
    _game: FakeGame,
    assert,
  ) => {
    const e = readEnemyFile("enemies/x/enemy.json", {
      format: "flame.enemy/1",
      id: "x",
      name: "X",
      from: "Enemy_Stalfos",
      stats: { life: 10 },
      moves: [
        { move: "leap-slam", every: 5, range: [2, 8], damage: 4 },
        { move: "leap-slam", every: 5, range: [2, 8], damage: 4, shieldable: false },
      ],
    } as Json);
    const hits = e.moves.map((m) => m.steps.find((s) => s.step === "hit"));
    assert.deepEqual(
      hits.map((h) => h?.step === "hit" && h.shieldable),
      [true, false],
    );
    assert.deepEqual(
      e.moves[0].steps.map((s) => s.step),
      ["aim", "ring", "wait", "leap", "hit", "wait"],
      "no sound step for a sound it has not",
    );
  },

  "Link falling ends it; it starts again only once he walks out of the arena and back in": async (
    game: FakeGame,
    assert,
  ) => {
    // (the game: Link fell in the arena and the battle started and ended again every frame while he lay there)
    await startBattle(game);
    assert.equal(game.spawned.live.length, 2);
    game.setPlayer({ life: 0, position: { x: 0, y: 100, z: 2 } });
    await game.frames(5);
    assert.equal(game.spawned.live.length, 0, "lost: the foes taken away");
    await game.frames(SPAWNED);
    assert.equal(game.spawned.live.length, 0, "not again while he lies in the arena");
    game.setPlayer({ life: 12, maxLife: 12 });
    await game.frames(SPAWNED);
    assert.equal(game.spawned.live.length, 0, "nor up again, still in it");
    game.setPlayer({ position: { x: 0, y: 100, z: 20 } });
    await game.frames(2);
    game.setPlayer({ position: { x: 0, y: 100, z: 2 } });
    await game.frames(SPAWNED);
    assert.equal(game.spawned.live.length, 2, "walked out and back in: it starts");
    assert.equal(flags(game).GuardianDown ?? 0, 0, "not won");
  },

  "Link leaving the map ends it and takes the foes away": async (game: FakeGame, assert) => {
    await startBattle(game);
    assert.equal(game.spawned.live.length, 2);
    game.enterMap("HyruleField");
    await game.frames(5);
    assert.equal(game.spawned.live.length, 0, "taken away");
    assert.equal(flags(game).GuardianDown ?? 0, 0, "not won");
  },

  "a rig's turns made the game's angles": (_game: FakeGame, assert) => {
    const s = Math.SQRT1_2;
    // (about +y by 90: yaw 90; about +x by 90 tips the front down: pitch -90; about +z: roll)
    assert.ok(near(angles(0, s, 0, s).yaw, 90), JSON.stringify(angles(0, s, 0, s)));
    assert.ok(near(angles(s, 0, 0, s).pitch, -90), JSON.stringify(angles(s, 0, 0, s)));
    const r = angles(0, 0, Math.sin(Math.PI / 12), Math.cos(Math.PI / 12));
    assert.ok(near(r.roll, 30) && near(r.yaw, 0) && near(r.pitch, 0), JSON.stringify(r));
    const half = slerp([0, 0, 0, 1], [0, s, 0, s], 0.5);
    assert.ok(near(angles(...half).yaw, 45), "half way");
    const p = place([1, 2, 0, 0, 0, 0, 1], 2, 90, [0, 0, 0]);
    assert.ok(near(p.at.x, 0) && near(p.at.y, 4) && near(p.at.z, -2) && near(p.rotation.yaw, 90), JSON.stringify(p));
  },

  "enemy and encounter (models): a stronger Octorok, a room of two Stalfos": (_game: FakeGame, assert) => {
    const e = readEnemyFile("test/model/enemy/stronger-octorok.json", octorok as Json);
    assert.deepEqual(e.stats, { life: 12, attack: 2, guard: 1 });
    const r = readEncounterFile("test/model/encounter/stalfos-room.json", room as Json);
    assert.deepEqual(
      r.waves.map((w) => w.foes.map((f) => f.enemy)),
      [["Enemy_Stalfos"], ["Enemy_Stalfos"]],
    );
  },

  "every button of the debug page shows its words, not an empty box": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    game.loadSlot(0);
    game.enterMap(HALL, { timeOfDay: 9 });
    await ownPage(game);
    assert.ok(
      game.ui.findAll({ kind: "Pressable" }).some((b) => b.mod === game.ui.debugPage(game.manifest.id)!.mod),
      "its buttons",
    );
    assert.deepEqual(emptyButtons(game, game.manifest.id), [], "every button shows its words");
  },
}) satisfies Tests;
