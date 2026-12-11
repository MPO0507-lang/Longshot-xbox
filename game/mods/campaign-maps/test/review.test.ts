// What the code review of 2026-12-09 found, each kept by a test: the units of a placement's rotation and of a joined
// map's turn, a room's `when` flag on arriving, the maps started with a map already loaded, a struck placement's drops, several heavy rocks in a map, a room's lava, an exit to an arrival there is not, a
// torch lit with no rule. Made-up maps but where one of the campaign's is entered.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { sceneNodes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/glb.js";
import { LIFT, layoutOf, readMapFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { mapGameName as gameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { type Place, setPlaces } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { EYE_FRONT, eyesOf } from "../src/eyes.ts";
import { targets } from "../src/gimmicks.ts";
// (what the review added, by its module: one not there yet fails its own test alone)
import * as heave from "../src/heave.ts";
import * as placing from "../src/placing.ts";
import * as rooms from "../src/rooms.ts";
import * as struck from "../src/struck.ts";
import * as reads from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { byml } from "./byml.ts";
import { inCampaign, started, storedFlags } from "./campaign.ts";
import emberfall from "./model/emberfall.json" with { type: "json" };

const POUCH_TABLE = "UI/Pouch/PouchTable/PouchTable.game__ui__PouchTable.bgyml";
const pouch = (game: FakeGame) =>
  game.romfs.add(
    POUCH_TABLE,
    byml({
      EquipmentArray: [{ BtnName: "Pa_Sword", Actor: [{ ActorShort: "Weapon_Sword_Kokiri" }] }],
      ItemArray: [
        {
          BtnName: "Pa_SlingShot",
          Actor: [{ ActorShort: "Weapon_Range_SlingShot", PouchActorShort: "Pouch_Range_SlingShot" }],
        },
        { BtnName: "Pa_Trade", Actor: [{ ActorShort: "Item_AlarmCucco" }] },
      ],
    }),
  );

const START = { name: "S", translation: [0, 0, 0], extras: { start: "S" } };
/** A made-up map of these nodes (and an arrival). */
const mapOf = (id: string, nodes: unknown[]): CampaignMap => ({
  data: readMapFile(`${id}.json`, { ...(emberfall as object), id } as Json),
  layout: layoutOf(`${id}.glb`, sceneNodes({ nodes: [START, ...nodes] })),
});
/** A map alone in its game map, turned `turn` degrees there (as a joined map turned so its seam lies on its neighbour's). */
const turnedBy = (id: string, turn: number): Map<string, Place> =>
  new Map([[id, { game: "Group", offset: [0, 0, 0], turn, members: [id] }]]);
const near = (a: readonly number[], b: readonly number[], eps = 1e-3) =>
  a.length === b.length && a.every((v, k) => Math.abs(v - b[k]) < eps);
const broken = (f: () => unknown): string => {
  try {
    f();
    return "read";
  } catch (e) {
    return String((e as Error).message);
  }
};

const withCampaign = inCampaign({
  "a shot's target laid flat has its middle along its own up axis: a placement's rotate is read in radians": (
    _game: FakeGame,
    assert,
  ) => {
    // (the game's wall web laid flat under a roof at half its size: `rotate = [90, 0, 0]` on its empty, degrees there,
    // radians in the layout; read as degrees again, its up stayed straight up and its middle was over its feet)
    const m = mapOf("grotto", [
      {
        name: "Web",
        translation: [2, 5, 10],
        scale: [0.5, 0.5, 0.5],
        extras: { actor: "Obj_InsideTheDekuTree_SpiderWeb_A_02", rotate: [90, 0, 0], shot: "WebCleared" },
      },
    ]);
    setPlaces(new Map());
    const [t] = targets([m]);
    assert.equal(t.flag, "WebCleared");
    assert.ok(
      t.up && near(t.up, [0, 0, 0.5]),
      `its up along the ground, to the south, half as long: ${JSON.stringify(t.up)}`,
    );
    // (and turned with its map: a quarter turn takes its south to the east)
    setPlaces(turnedBy("grotto", 90));
    const [q] = targets([m]);
    assert.ok(q.up && near(q.up, [0.5, 0, 0]), `turned with its map: ${JSON.stringify(q.up)}`);
    setPlaces(new Map());
  },

  "a placement in a joined map that is turned: its rotation is in radians, the map's turn in degrees": (
    _game: FakeGame,
    assert,
  ) => {
    const { rotateIn, yawIn } = placing;
    setPlaces(new Map());
    assert.equal(rotateIn("mine", undefined), undefined, "not turned, in a map that is not: none");
    assert.deepEqual(rotateIn("mine", [0.1, 0.2, 0.3]), [0.1, 0.2, 0.3], "its own, as it is");
    setPlaces(turnedBy("mine", -90));
    const r = rotateIn("mine", [0, 0.5, 0])!;
    assert.ok(
      near(r, [0, 0.5 - Math.PI / 2, 0], 1e-9),
      `a quarter turn back added to its yaw, in radians: ${JSON.stringify(r)}`,
    );
    assert.ok(
      near(rotateIn("mine", undefined)!, [0, -Math.PI / 2, 0], 1e-9),
      "one facing along +z turned with its map",
    );
    assert.ok(Math.abs(yawIn("mine", [0, 0.5, 0]) - (0.5 - Math.PI / 2)) < 1e-9);
    setPlaces(new Map());
  },

  "an eye's face is before it along its arrow, turned with its map": (_game: FakeGame, assert) => {
    const m = mapOf("hollow", [
      { name: "Eye", translation: [3, 6, 0], extras: { actor: "Obj_EyeSwitch_A_02", static: 1, eye: "Seen" } },
    ]);
    setPlaces(new Map());
    assert.ok(
      near(eyesOf([m])[0].at, [3, 6 + LIFT, EYE_FRONT]),
      `along +z in a map not turned: ${JSON.stringify(eyesOf([m])[0].at)}`,
    );
    // (the map turned a quarter: the eye at (3, 0) is at (0, -3), and what faced +z faces +x)
    setPlaces(turnedBy("hollow", 90));
    assert.ok(
      near(eyesOf([m])[0].at, [EYE_FRONT, 6 + LIFT, -3]),
      `turned with its map: ${JSON.stringify(eyesOf([m])[0].at)}`,
    );
    setPlaces(new Map());
  },

  "a room's when flag on arriving: set before or while Link was away, its animation's end; unset again, its start": (
    _game: FakeGame,
    assert,
  ) => {
    const { arriving } = rooms;
    assert.equal(arriving(undefined, true), "end", "set before the first visit: as if played before");
    assert.equal(
      arriving(false, true),
      "end",
      "set while Link was in another map (seen unset at the last visit): at its end, not left at rest",
    );
    assert.equal(arriving(true, true), null, "seen set before: as it was left");
    assert.equal(arriving(true, false), "start", "unset again (another playthrough loaded): back at its start");
    assert.equal(arriving(undefined, false), null);
    assert.equal(arriving(false, false), null);
  },

  "a campaign map already loaded as the maps start is taken as loaded: the grotto's leaf flag set there": async (
    game: FakeGame,
    assert,
  ) => {
    pouch(game);
    await game.start();
    // (a new game's map can load while the maps are still read: no mapLoaded is heard for it)
    game.setFlag(":LeafLeaves", 0);
    game.enterMap(gameName("kids-hideout"));
    assert.ok(!game.logs.some((l) => l.text === "maps: started"), "the maps not started yet");
    await started(game);
    await game.frames(10);
    assert.equal(game.flag(":LeafLeaves"), 1, "in the hideout from the start: set, as after its load");
  },

  "a struck placement's drop: not its neighbours appearing as the map loads, nor the seed Link readies beside it":
    async (game: FakeGame, assert) => {
      pouch(game);
      await game.start();
      await started(game);
      const line = game.logs.map((l) => l.text).find((t) => t.includes(": TreeStruck set once it is struck")) ?? "";
      const w = /maps: \S+ watched in (\S+) at ([-\d.]+),([-\d.]+),([-\d.]+)/.exec(line);
      assert.ok(w, `the tree named at the start: ${line}`);
      const at = { x: Number(w![2]), y: Number(w![3]), z: Number(w![4]) };
      game.enterMap(w![1]);
      game.setActor("pot", { file: "Obj_Pot_A_01", position: { x: at.x + 1, y: at.y, z: at.z } });
      await game.frames(10);
      assert.equal(storedFlags(game).TreeStruck ?? 0, 0, "a pot by the tree appearing as the map loads: no strike");
      await game.frames(70);
      game.setActor("seed", { file: "Shootable_DekuSeed", position: { x: at.x + 1.5, y: at.y + 1, z: at.z } });
      await game.frames(5);
      assert.equal(
        storedFlags(game).TreeStruck ?? 0,
        0,
        "the seed in Link's sling as he aims beside the tree: no strike",
      );
      game.setActor("stick", { file: "Obj_DekuStick", position: { x: at.x + 0.4, y: at.y, z: at.z + 0.9 } });
      await game.frames(5);
      assert.equal(storedFlags(game).TreeStruck, 1, "its stick dropped at its trunk: struck");
    },

  "a drop is not Link's ammunition nor an actor the maps make themselves": (_game: FakeGame, assert) => {
    const { isDrop } = struck;
    const own = new Set(["Obj_LiftRock_A_01", "Obj_ChemicalCollision_For_CandleStick_A_01"]);
    assert.equal(isDrop("Obj_DekuStick", "", own), true);
    assert.equal(isDrop("Shootable_DekuSeed", "", own), false, "the slingshot's seed");
    assert.equal(isDrop("", "NormalArrow", own), false, "an arrow, by its type");
    assert.equal(isDrop("Obj_LiftRock_A_01", "", own), false, "a heavy rock's grip");
    assert.equal(isDrop("Obj_ChemicalCollision_For_CandleStick_A_01", "", own), false, "a torch's fire");
  },

  "several heavy rocks in a map: the one Link is nearest, of those not gone": (_game: FakeGame, assert) => {
    const { heaviesNear } = heave;
    const rock = (name: string, x: number, gone: string | null, map = "Me_Yard") => ({
      map,
      at: [x, 100, 0] as const,
      actor: name,
      scale: 3.5,
      needs: "Item_Gauntlet_Goron",
      gone,
    });
    const list = [
      rock("First", 0, "FirstGone"),
      rock("Second", 20, "SecondGone"),
      rock("Elsewhere", 19, null, "Me_Other"),
    ];
    const names = (link: number, gone: string[] = []) =>
      heaviesNear(list, "Me_Yard", { x: link, z: 0 }, (f) => gone.includes(f)).map((h) => h.actor);
    assert.deepEqual(names(18), ["Second", "First"], "by the second: it is the one lifted, not the map's first");
    assert.deepEqual(names(2), ["First", "Second"]);
    assert.deepEqual(names(2, ["FirstGone"]), ["Second"], "the first gone for good: the second alone");
    assert.deepEqual(
      heaviesNear(list, "Me_None", { x: 0, z: 0 }, () => false),
      [],
    );
  },

  "a room's wall keeps its presets: a fixed room's lava is lava": (_game: FakeGame, assert) => {
    const cube = { min: [-1, -1, -1], max: [1, 1, 1] };
    const l = layoutOf(
      "vault.glb",
      sceneNodes({
        accessors: [cube],
        meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
        nodes: [
          START,
          {
            name: "Lava",
            mesh: 0,
            translation: [0, -0.5, 4],
            scale: [2, 0.5, 2],
            extras: { wall: 1, navmesh: 0, presets: "HotStone", room: "Vault" },
          },
          {
            name: "RoomVault",
            translation: [0, 0, 4],
            extras: { room: { name: "Vault", bounds: { min: [-2, -1, 2], max: [2, 0, 6] } } },
          },
        ],
      }),
    );
    const lava = l.solids.find((s) => s.position[2] === 4);
    assert.ok(lava, `the room's wall one of the map's solids: ${JSON.stringify(l.solids)}`);
    assert.deepEqual(lava!.presets, ["HotStone"], "with its presets");
    assert.equal(lava!.navmesh, false, "and left out of the navmesh, as before");
    assert.ok(
      /presets/.test(
        broken(() =>
          layoutOf(
            "vault.glb",
            sceneNodes({
              accessors: [cube],
              meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
              nodes: [
                START,
                {
                  name: "Lava",
                  mesh: 0,
                  translation: [0, -0.5, 4],
                  extras: { wall: 1, presets: "Hot Stone", room: "Vault" },
                },
                {
                  name: "RoomVault",
                  translation: [0, 0, 4],
                  extras: { room: { name: "Vault", bounds: { min: [-2, -1, 2], max: [2, 0, 6] } } },
                },
              ],
            }),
          ),
        ),
      ),
      "a preset that is no name is refused there too",
    );
  },

  "an exit to an arrival its map does not have is refused, naming both": (_game: FakeGame, assert) => {
    const { checkWays } = reads;
    const cube = { min: [-1, -1, -1], max: [1, 1, 1] };
    const door = (to: string) => ({
      name: "Door",
      mesh: 0,
      translation: [0, 1.5, -10],
      scale: [1, 1.5, 0.25],
      extras: { exit: to },
    });
    const scene = (nodes: unknown[]) =>
      layoutOf(
        "s.glb",
        sceneNodes({
          accessors: [cube],
          meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
          nodes: [START, ...nodes],
        }),
      );
    const data = (id: string) => readMapFile(`${id}.json`, { ...(emberfall as object), id, joins: [] } as Json);
    const hall = {
      data: data("hall"),
      layout: scene([{ name: "Door", translation: [0, 0, 5], extras: { start: "Door" } }]),
    };
    const yard = (to: string) => ({ data: data("yard"), layout: scene([door(to)]) });
    assert.equal(
      broken(() => checkWays([hall, yard("hall:Door")])),
      "read",
    );
    assert.ok(
      /yard: an exit leads to hall:Dor, and hall has no arrival Dor \(it has S, Door\)/.test(
        broken(() => checkWays([hall, yard("hall:Dor")])),
      ),
      broken(() => checkWays([hall, yard("hall:Dor")])),
    );
    assert.ok(
      /leads to the map cellar, which the campaign does not have/.test(
        broken(() => checkWays([hall, yard("cellar:In")])),
      ),
      "a map there is not, as before",
    );
  },
});

export default {
  ...withCampaign,

  "a torch placed with lit whose actor has no lights rule: the content stage says so, in words": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture-lit");
    await game.start();
    await game.frames(30).catch(() => undefined);
    assert.ok(
      /maps\/hall: Obj_CandleStick_A_02 is placed with lit = "HallFire", and maps\/gimmicks\.json has no "lights" rule for it/.test(
        String(game.content?.error),
      ),
      `said at the start: ${String(game.content?.error)}`,
    );
  },

  "a campaign with no grotto leaf: no word of the leaf's flag as its maps load": async (game: FakeGame, assert) => {
    game.addMod("test/fixture");
    await game.start();
    for (let n = 0; n < 240 && !game.logs.some((l) => /started$/.test(l.text)); n++) await game.frames(1);
    game.enterMap(gameName("emberfall"));
    await game.frames(30);
    const logs = game.logs.map((l) => l.text);
    assert.ok(logs.includes("maps: started"), logs.join(" | "));
    assert.deepEqual(
      logs.filter((l) => /LeafLeaves|fault|rror/.test(l)),
      [],
      "the flag is declared only for a campaign with such a grotto",
    );
  },
} satisfies Tests;
