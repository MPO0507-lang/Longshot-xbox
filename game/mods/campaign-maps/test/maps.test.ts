// The maps system: a map's scene (map.glb, as Blender exports it) read into its arrival points, the game's actors,
// solid boxes, exits and seams; map.json's structure; the boxes made the map's solids (its collision).

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { gameId, mapFlags } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { mapGameName as gameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { glbJson, sceneNodes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/glb.js";
import {
  LENS_FLAG,
  LIFT,
  type Layout,
  layoutOf,
  presenceFlag,
  pieceFile,
  readMapFile,
  solidOf,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { HEIGHT, LINK_RADIUS, keptOut, present } from "../src/pieces.ts";
import { ABYSS, ABYSS_BELOW, ABYSS_PAST, abyssUnder } from "../src/abyss.ts";
import {
  memberAt,
  movedBox,
  placed,
  placesOf,
  setPlaces,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/places.js";
import { laidOf, whereLaid } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/laid.js";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { GRIP, gripAt, strongEnough } from "../src/heave.ts";
import { STRUCK_WITHIN, struckBy } from "../src/struck.ts";
import { aimedAt, onParts } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/gimmicks.js";
import { onTree, readGimmicksFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/gimmicks.js";
import { GRAVITY, allOn, fallAt, shotTarget, upOf } from "../src/gimmicks.ts";
import gimmicksFile from "./model/gimmicks.json" with { type: "json" };
import { EYE_FRONT, eyeOn, eyesOf, shotOf, takes } from "../src/eyes.ts";
import { EVERY, hoursBetween, newDrive, speedOf, tick } from "../src/clock.ts";
import eyeModel from "./model/map/eye-drops-the-ladder.json" with { type: "json" };
import lensModel from "./model/map/well-lens.json" with { type: "json" };
import lensSecrets from "./model/map/lens-secrets.json" with { type: "json" };
import waterModel from "./model/map/water-lowered.json" with { type: "json" };
import barsModel from "./model/map/bars-lifted.json" with { type: "json" };
import corridorModel from "./model/map/twisting-corridor.json" with { type: "json" };
import {
  REST,
  distanceTo,
  lookAt,
  poseOf,
  posed,
  posedBoxes,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/rooms.js";
import emberfall from "./model/emberfall.json" with { type: "json" };
import { byml } from "./byml.ts";
import {
  DEFAULT_LIGHT,
  LAMPS,
  lampsNear,
  lightAt,
  litAt,
  readLight,
  within,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/light.js";
import { At } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { FLAGS, inCampaign, ownPage, started, storedFlags } from "./campaign.ts";

const POUCH_TABLE = "UI/Pouch/PouchTable/PouchTable.game__ui__PouchTable.bgyml";

const broken = (f: () => unknown): string => {
  try {
    f();
    return "read";
  } catch (e) {
    return String((e as Error).message);
  }
};

export default inCampaign({
  "a way the map's characters walk: its empties walk = \"<path>/<k>\" in order, closed by one point's closed": (
    _game: FakeGame,
    assert,
  ) => {
    const node = (name: string, extras: { [k: string]: unknown }, translation: [number, number, number]) => ({
      name,
      extras,
      translation,
    });
    const start = node("Start", { start: "Gate" }, [0, 0, 0]);
    const l = layoutOf(
      "s.glb",
      sceneNodes({
        nodes: [
          start,
          node("W2", { walk: "yard-round/2" }, [4, 0, 4]),
          node("W0", { walk: "yard-round/0", closed: 1 }, [0, 0, 0]),
          node("W1", { walk: "yard-round/1" }, [4, 0, 0]),
        ],
      }),
    );
    assert.deepEqual(l.walks, [
      {
        name: "yard-round",
        points: [
          [0, 0, 0],
          [4, 0, 0],
          [4, 0, 4],
        ],
        closed: true,
      },
    ]);
    const broken = (nodes: unknown[]) => {
      try {
        layoutOf("s.glb", sceneNodes({ nodes: [start, ...nodes] } as never));
        return "";
      } catch (e) {
        return String(e);
      }
    };
    assert.match(
      broken([node("W0", { walk: "lane/0" }, [0, 0, 0]), node("W2", { walk: "lane/2" }, [0, 0, 2])]),
      /gap in lane/,
    );
    assert.match(broken([node("W0", { walk: "lane/0" }, [0, 0, 0])]), /lane has 1 point/);
    assert.match(
      broken([node("W0", { walk: "lane/0", closed: 1 }, [0, 0, 0]), node("W1", { walk: "lane/1" }, [0, 0, 2])]),
      /3 to go round/,
    );
    assert.match(broken([node("W0", { walk: "Lane" }, [0, 0, 0])]), /<path>\/<k>/);
  },
  "the Ember Mine draws the diver's round, pool-round: five points round the pool, closed": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    for (let n = 0; n < 1200 && !game.logs.some((l) => l.text.startsWith("maps: walk paths")); n++)
      await game.frames(1);
    const line = game.logs.find((l) => l.text.startsWith("maps: walk paths"))?.text;
    assert.equal(
      line,
      "maps: walk paths: ember-mine pool-round (5 points, round: [7,0,9] [7,0,21] [23,0,21] [23,0,-3] [7,0,-3])",
    );
  },
  "the game's eye shot with a seed drops the ladder: the model reads, the eye's flag sets the ladder's presence": (
    _game: FakeGame,
    assert,
  ) => {
    const m = eyeModel as unknown as { map: Json; nodes: unknown[] };
    const data = readMapFile("test/model/map/eye-drops-the-ladder.json", m.map);
    const l = layoutOf("eye-drops-the-ladder", sceneNodes({ nodes: m.nodes }));
    const eye = l.actors.find((a) => a.actor === "Obj_EyeSwitch_A_02")!;
    assert.deepEqual(eye.eye, { flag: "LadderDown", by: "seed" });
    assert.deepEqual(l.actors.find((a) => a.actor === "Obj_InsideTheDekuTree_FallingLadder_A_01")!.presence, {
      flag: "LadderDown",
    });
    assert.deepEqual(
      mapFlags([{ data, layout: l }]),
      ["LadderDown"],
      "the eye's flag is one of the maps' (kept in the game's flag of its name)",
    );
    setPlaces(placesOf([{ data, layout: l }]));
    const [e] = eyesOf([{ data, layout: l }]);
    assert.equal(e.map, gameName("tree-hollow"));
    assert.ok(Math.abs(e.at[1] - (6 + LIFT)) < 1e-6, "lifted as the map is");
    // (on the room's north wall, its arrow (as Blender turns an empty 180 degrees) into the room, towards the door)
    assert.ok(
      Math.abs(e.at[0] - eye.position[0]) < 1e-3 && Math.abs(e.at[2] - (eye.position[2] + EYE_FRONT)) < 1e-3,
      `its face before it, along its arrow: ${JSON.stringify([e.at, eye.position, eye.rotate])}`,
    );
    // (the shots: by the actor the game makes for each)
    assert.equal(shotOf("Shootable_DekuSeed", ""), "seed");
    assert.equal(shotOf("", "NormalArrow"), "arrow", "by its type too");
    assert.equal(shotOf("Obj_Arrow_Fire", ""), "fire");
    assert.equal(shotOf("Obj_Pot_A_01", "Pot"), null);
    assert.equal(takes("seed", "arrow"), false);
    assert.equal(takes("arrow", "fire"), true, "a fire arrow is an arrow");
    assert.equal(takes("fire", "arrow"), false, "a plain arrow is no fire");
    assert.equal(takes(undefined, "seed"), true, "no by: any shot");
    // (a hit: the game's eye shuts, an On state in its animation; open, another)
    assert.equal(eyeOn([{ name: "OnWait" }]), true);
    assert.equal(eyeOn([{ name: null }, { name: "On" }]), true);
    assert.equal(eyeOn([{ name: "OffWait" }, { name: null }]), false);
    assert.equal(eyeOn(null), false, "no controller");
    for (const [extras, why] of [
      [{ actor: "Obj_EyeSwitch_A_02", eye: "Ladder Down" }, /eye/],
      [{ actor: "Obj_EyeSwitch_A_02", eye: "LadderDown", by: "bomb" }, /by: .*wants seed, arrow, fire/],
      [{ actor: "Obj_EyeSwitch_A_02", by: "seed" }, /goes with eye/],
    ] as const) {
      const odd = [
        { name: "S", translation: [0, 0, 0], extras: { start: "S" } },
        { name: "E", translation: [0, 0, 0], extras },
      ];
      assert.ok(
        why.test(broken(() => layoutOf("s.glb", sceneNodes({ nodes: odd })))),
        `${JSON.stringify(extras)}: ${broken(() => layoutOf("s.glb", sceneNodes({ nodes: odd })))}`,
      );
    }
  },

  "the well through the Lens of Truth: the game's own lens actors as they are, lens on them refused": (
    _game: FakeGame,
    assert,
  ) => {
    const m = lensModel as unknown as { map: Json; nodes: unknown[] };
    const l = layoutOf("well-lens", sceneNodes({ nodes: m.nodes }));
    assert.deepEqual(
      l.actors.map((a) => a.actor),
      ["Obj_Well_GlassTruth_A_01", "Obj_Well_GlassTruth_A_13", "Obj_TBox_GlassTruth_A_01", "Enemy_Keese_Truth"],
    );
    for (const [extras, why] of [
      [{ actor: "Obj_TBox_A_01", lens: "shown", presence: "Open" }, /lens: and presence both/],
      [{ actor: "Obj_TBox_A_01", lens: "seen" }, /"seen" is not of the form/],
      [{ actor: "Obj_Well_GlassTruth_A_01", lens: "hidden" }, /a lens actor of the game's: leave it out/],
      [{ actor: "Npc_Invisible_Kokiri_001", lens: "shown" }, /a lens actor of the game's/],
    ] as const) {
      const odd = [
        { name: "S", translation: [0, 0, 0], extras: { start: "S" } },
        { name: "E", translation: [0, 0, 0], extras },
      ];
      assert.ok(
        why.test(broken(() => layoutOf("s.glb", sceneNodes({ nodes: odd })))),
        JSON.stringify(extras) + " -> " + broken(() => layoutOf("s.glb", sceneNodes({ nodes: odd }))),
      );
    }
  },

  "a room's secrets through the Lens of Truth: an actor, a wall, a floor and a lamp there by the game's own lens flag":
    (_game: FakeGame, assert) => {
      const m = lensSecrets as unknown as { map: Json; nodes: unknown[] };
      readMapFile("test/model/map/lens-secrets.json", m.map);
      const l = layoutOf("lens-secrets", sceneNodes(m as never));
      const chest = l.actors.find((a) => a.actor === "Obj_TBox_A_01")!;
      assert.deepEqual(chest.presence, { flag: LENS_FLAG, game: true }, "the chest there by the game's flag");
      assert.equal(
        presenceFlag(chest.presence!),
        "PlayerStatus.IsActiveGlassTruth",
        "read by its name, not as a campaign flag",
      );
      assert.deepEqual(
        l.pieces.map((p) => [p.name, p.presence.not === true, p.drawn, p.box !== null]),
        [
          ["FakeWall", true, true, false],
          ["FakeWallStop", true, false, true],
          ["TruthFloor", false, true, true],
        ],
        "the wall gone through it, the floor seen through it",
      );
      assert.equal(
        pieceFile("data/maps/lens-secrets/map.glb", l.pieces[0].presence),
        "data/maps/lens-secrets/piece-not-Lens.glb",
      );
      assert.equal(
        pieceFile("data/maps/lens-secrets/map.glb", l.pieces[2].presence),
        "data/maps/lens-secrets/piece-Lens.glb",
      );
      assert.deepEqual(
        l.lamps!.map((x) => x.presence),
        [{ flag: LENS_FLAG, game: true }],
        "the lamp lit through it",
      );
      // (the game's own flag: no flag of the campaign's to declare)
      const map = {
        data: { id: "lens-secrets", scene: "data/maps/lens-secrets/map.glb" },
        layout: l,
      } as unknown as CampaignMap;
      assert.deepEqual(mapFlags([map]), []);
      // (the pieces there as the game's flag says)
      let worn = 0;
      const flags = (name: string) => (name === LENS_FLAG ? worn : 0);
      assert.deepEqual(
        l.pieces.map((p) => present(p.presence, flags)),
        [true, true, false],
        "without the lens: the wall, no floor",
      );
      worn = 1;
      assert.deepEqual(
        l.pieces.map((p) => present(p.presence, flags)),
        [false, false, true],
        "through it: no wall, the floor",
      );
    },

  "the well room's water lowered by a flag: its look by the game's planes, its water by a flag refused as not yet": (
    _game: FakeGame,
    assert,
  ) => {
    const m = waterModel as unknown as { map: Json; nodes: unknown[] };
    readMapFile("test/model/map/water-lowered.json", m.map);
    const l = layoutOf("water-lowered", sceneNodes({ nodes: m.nodes }));
    assert.deepEqual(
      l.actors.map((a) => [a.actor, a.presence]),
      [
        ["Obj_ForestTemple_WaterPlaneDynamic_A_01", { flag: "WellLowered", not: true }],
        ["Obj_WaterPlane_Field_A_01", { flag: "WellLowered" }],
      ],
    );
    assert.equal(l.waters.length, 1, "the water Link swims in: the low one's");
    assert.ok(
      Math.abs(l.waters[0].position[1] + l.waters[0].size[1] / 2 - l.actors[1].position[1]) < 1e-6,
      "its top at the low plane",
    );
    const odd = [
      { name: "S", translation: [0, 0, 0], extras: { start: "S" } },
      { name: "W", translation: [0, 0, 0], extras: { water: 1, level: "!WellLowered" } },
    ];
    assert.ok(
      /level: is not yet: a water's level by a flag needs Longshot/.test(
        broken(() => layoutOf("s.glb", sceneNodes({ nodes: odd }))),
      ),
    );
  },

  "a water names the game's water plane drawing it (a shallow pool's), or takes the framework's": (
    _game: FakeGame,
    assert,
  ) => {
    const nodes = [
      { name: "S", translation: [0, 0, 0], extras: { start: "S" } },
      { name: "Pool", translation: [0, 0, 0], extras: { water: 1, plane: "Land_ShallowWaterPlane_A_01" } },
      { name: "Lake", translation: [0, 0, 0], extras: { water: 1 } },
    ];
    const l = layoutOf("pools.glb", sceneNodes({ nodes }));
    assert.equal(l.waters[0].plane, "Land_ShallowWaterPlane_A_01", "the pool's own plane");
    assert.equal(l.waters[1].plane, undefined, "the lake's: the framework's default");
    const bad = [nodes[0], { name: "W", translation: [0, 0, 0], extras: { water: 1, plane: "not a name" } }];
    assert.ok(
      /plane/.test(broken(() => layoutOf("s.glb", sceneNodes({ nodes: bad })))),
      "a plane's name is the game's",
    );
  },

  "the Ember Mine's eye: shut by a seed it sets MineEyeShot, by an arrow nothing": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    const line = game.logs.map((l) => l.text).find((t) => t.includes(": MineEyeShot set once a seed hits it")) ?? "";
    const w = /maps: an eye in (\S+) at ([-\d.]+),([-\d.]+),([-\d.]+)/.exec(line);
    assert.ok(w, line);
    const at = { x: Number(w![2]), y: Number(w![3]), z: Number(w![4]) };
    assert.ok(at.y > 105, `up on the cliff: ${JSON.stringify(at)}`);
    game.enterMap(w![1]);
    await game.frames(10);
    // (the game's eye there, open; a shot is the one Link readied last: its ammunition actor, then the eye shut)
    game.setActor("eye", { file: "Obj_EyeSwitch_A_02", position: { x: at.x, y: at.y, z: at.z - 0.2 } });
    game.setFaces("eye", ["OffWait", "OnWait"]);
    game.playAnimation("eye", 0, "OffWait");
    await game.frames(12);
    const shoot = async (ammo: string, file: string) => {
      game.setActor(ammo, { file, position: { x: at.x, y: 102.5, z: at.z + 6 } });
      await game.frames(2);
      game.playAnimation("eye", 0, "OnWait");
      await game.frames(12);
    };
    await shoot("arrow", "NormalArrow");
    assert.equal(storedFlags(game).MineEyeShot ?? 0, 0, "an arrow: the eye takes a seed");
    assert.ok(
      game.logs.some((l) => /NormalArrow \(a arrow\) hit the eye of MineEyeShot, which takes a seed/.test(l.text)),
      "said",
    );
    await game.frames(12);
    assert.equal(storedFlags(game).MineEyeShot ?? 0, 0, "still shut: no second hit");
    game.playAnimation("eye", 0, "OffWait");
    await game.frames(12);
    await shoot("seed", "Shootable_DekuSeed");
    assert.equal(
      storedFlags(game).MineEyeShot,
      1,
      `the seed shuts it: ${game.logs
        .map((l) => l.text)
        .filter((t) => /eye/.test(t))
        .join(" | ")}`,
    );
    // (the eye and the chest it brings, in the mine's placements: the chest there by the eye's flag)
    const files = Object.entries(game.content!.outputs)
      .filter(([path]) => path.includes(`/${w![1]}_`))
      .map(([, v]) => String(v))
      .join("");
    for (const name of ["Obj_EyeSwitch_A_02", "TBox_Rupee_Red", "MineEyeShot"])
      assert.ok(files.includes(name), `the mine places ${name}`);
  },

  "the Ember Mine's lens chest: the game's own, seen only through the lens": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    const files = Object.entries(game.content!.outputs)
      .map(([, v]) => String(v))
      .join("");
    assert.ok(files.includes("Obj_TBox_GlassTruth_A_01"), "the mine places the game's lens chest");
  },

  "a tree struck sets its flag, and the Gold Skulltula in it is there only once it is": (_game: FakeGame, assert) => {
    // (Emberfall's tree: rolled into, it drops its stick at its trunk; the Gold Skulltula in its crown has the game's
    // Presence on the flag that sets)
    const nodes = [
      { name: "Gate", translation: [0, 0, 24], extras: { start: "Gate" } },
      {
        name: "RollTree",
        translation: [-19, 0, 1],
        extras: { actor: "Obj_Tree_A_01", static: 1, struck: "TreeStruck" },
      },
      {
        name: "TreeSkulltula",
        translation: [-19, 7.7, 1],
        extras: { actor: "Enemy_Skulltula_Gold", static: 1, presence: "TreeStruck" },
      },
      { name: "Lamp", translation: [3, 0, 3], extras: { actor: "Obj_Lamp", presence: "!LampOut" } },
    ];
    const l = layoutOf("map.glb", sceneNodes({ nodes }));
    assert.equal(l.actors[0].struck, "TreeStruck");
    assert.deepEqual(l.actors[1].presence, { flag: "TreeStruck" });
    assert.deepEqual(l.actors[2].presence, { flag: "LampOut", not: true }, "! for while it is not set");
    assert.deepEqual(mapFlags([{ data: emberfall as never, layout: l }]), ["TreeStruck", "LampOut"], "each flag once");
    for (const bad of ["", "1Tree", "Tree Struck", "!!A"]) {
      const odd = [nodes[0], { name: "T", translation: [0, 0, 0], extras: { actor: "Obj_Tree_A_01", presence: bad } }];
      assert.ok(/presence/.test(broken(() => layoutOf("s.glb", sceneNodes({ nodes: odd })))), bad);
    }
    const list = [{ map: "Me_Emberfall", at: [-19, 100, 1] as const, actor: "Obj_Tree_A_01", flag: "TreeStruck" }];
    assert.equal(
      struckBy(list, "Me_Emberfall", "Obj_DekuStick", { x: -19.4, z: 1.9 })?.flag,
      "TreeStruck",
      "its stick at its trunk",
    );
    assert.equal(
      struckBy(list, "Me_Emberfall", "Obj_DekuStick", { x: -19 + STRUCK_WITHIN + 0.5, z: 1 }),
      null,
      "too far",
    );
    assert.equal(struckBy(list, "Me_Other", "Obj_DekuStick", { x: -19, z: 1 }), null, "another map");
    assert.equal(
      struckBy(list, "Me_Emberfall", "Obj_Tree_A_01", { x: -19, z: 1 }),
      null,
      "the tree itself, made again",
    );
  },

  "a scene as Blender exports it is its arrivals, actors, solid boxes, water, field grass and ways out": (
    _game: FakeGame,
    assert,
  ) => {
    // (Blender's glTF: +Y up, a 1 m cube's POSITION bounds ±1 as Blender writes cubes, scaled by the object)
    const cube = { min: [-1, -1, -1], max: [1, 1, 1] };
    const gltf = {
      scene: 0,
      scenes: [{ nodes: [0, 1, 2, 3, 4, 5, 6, 7, 8] }],
      accessors: [cube],
      meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
      nodes: [
        { name: "Ground", mesh: 0, translation: [0, -0.25, 0], scale: [30, 0.25, 30] },
        { name: "Gate", translation: [0, 0, 24], rotation: [0, 1, 0, 0], extras: { start: "Gate" } },
        { name: "Pot", translation: [-4, 0, -4], extras: { actor: "Obj_Pot_A_01" } },
        { name: "WallWest", mesh: 0, translation: [-30, 3, 0], scale: [0.25, 3, 30], extras: { wall: 1 } },
        { name: "ToMine", mesh: 0, translation: [0, 3, -30], scale: [6, 3, 0.5], extras: { join: "ember-mine" } },
        {
          name: "ToHall",
          mesh: 0,
          translation: [8, 1.5, -13],
          scale: [1, 1.5, 0.25],
          extras: { exit: "cinder-hall:Door" },
        },
        {
          name: "ToCave",
          mesh: 0,
          translation: [-8, 1.5, -13],
          scale: [1, 1.5, 0.25],
          extras: { exit: "cave:In", open: "WebBurnt" },
        },
        { name: "Pool", mesh: 0, translation: [10, -2, 5], scale: [3, 2, 4], extras: { water: 1 } },
        {
          name: "Field",
          mesh: 0,
          translation: [-15, 0, 10],
          rotation: [0, Math.sin(Math.PI / 12), 0, Math.cos(Math.PI / 12)],
          scale: [10, 1, 6],
          extras: { turf: "Default" },
        },
      ],
    };
    const l = layoutOf("map.glb", sceneNodes(gltf));
    assert.deepEqual(l.starts, [{ name: "Gate", position: [0, 0, 24], turn: 180 }], "a half turn about the up axis");
    // (the map kit's arrival: an arrow empty tipped flat, -90 degrees about X; as Blender exports it, its arrow glTF's -Z)
    const tipped = layoutOf(
      "map.glb",
      sceneNodes({
        nodes: [
          {
            name: "In",
            translation: [0, 0, 0],
            rotation: [-Math.SQRT1_2, 0, 0, Math.SQRT1_2],
            extras: { start: "In" },
          },
        ],
      }),
    );
    assert.equal(tipped.starts[0].turn, 180, "Link faces along the arrow: into the map, along -Z");
    assert.deepEqual(l.actors, [{ actor: "Obj_Pot_A_01", position: [-4, 0, -4] }]);
    assert.deepEqual(
      l.solids.map((b) => b.size),
      [
        [60, 0.5, 60],
        [0.5, 6, 60],
      ],
      "the ground (a look mesh) and the wall",
    );
    assert.deepEqual(
      l.joins.map((j) => [j.to, j.size]),
      [["ember-mine", [12, 6, 1]]],
    );
    assert.deepEqual(
      l.exits.map((e) => `${e.to}:${e.start}:${e.open ?? ""}`),
      ["cinder-hall:Door:", "cave:In:WebBurnt"],
      "an exit open by a flag",
    );
    assert.deepEqual(l.looks, ["Ground"], "the pool's box and the field's turf are not drawn");
    assert.equal(l.turfs.length, 1, "the field's grass is read");
    assert.deepEqual(
      [l.turfs[0].kind, l.turfs[0].position, l.turfs[0].size.map((v) => +v.toFixed(6))],
      ["Default", [-15, 0, 10], [20, 2, 12]],
      "its kind, its place, its size",
    );
    assert.ok(Math.abs(l.turfs[0].turn - 30) < 1e-6, "turned 30 degrees about the up axis");
    assert.ok(!l.pieces.some((p) => p.name === "Field"), "the turf stand-in is not a piece of the look");
    const kindless = {
      name: "Odd",
      position: [0, 0, 0],
      rotate: [0, 0, 0],
      turn: 0,
      facing: 0,
      scale: [1, 1, 1],
      extras: { turf: "Tall" },
      bounds: null,
    } as const;
    assert.match(
      broken(() => layoutOf("s.glb", [kindless])) ?? "",
      /turf: wants one of Default, Fresh, FreshHalf/,
      "a kind the game's field has not is refused",
    );
    assert.deepEqual(
      l.waters.map((b) => [b.position, b.size]),
      [
        [
          [10, -2, 5],
          [6, 4, 8],
        ],
      ],
      "a box of water, no solid",
    );
    assert.deepEqual(solidOf(l.solids[1]), { position: [-30, 3 + LIFT, 0], size: [0.5, 6, 60] }, "lifted, unturned");
    assert.equal(solidOf({ position: [0, 0, 0], size: [1, 1, 1], turn: 30 }).turn, 30);
  },

  "a wall's presets (the game's lava) and a map's pit floor under all its solids, falling out the game's way": (
    _game: FakeGame,
    assert,
  ) => {
    const cube = { min: [-1, -1, -1], max: [1, 1, 1] };
    const gltf = {
      accessors: [cube],
      meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
      nodes: [
        { name: "In", translation: [0, 0, 0], extras: { start: "In" } },
        { name: "Ground", mesh: 0, translation: [0, -0.25, 0], scale: [20, 0.25, 20] },
        {
          name: "LavaBurns",
          mesh: 0,
          translation: [5, -0.1, 0],
          scale: [1, 0.15, 8],
          extras: { wall: 1, presets: "HotStone" },
        },
      ],
    };
    const l = layoutOf("map.glb", sceneNodes(gltf));
    assert.deepEqual(
      l.solids.map((b) => b.presets ?? null),
      [null, ["HotStone"]],
      "the lava's wall of the game's lava preset, the ground the ground's",
    );
    const bad = {
      ...gltf,
      nodes: [...gltf.nodes.slice(0, 2), { ...gltf.nodes[2], extras: { wall: 1, presets: "Material Lava!" } }],
    };
    assert.throws(() => layoutOf("map.glb", sceneNodes(bad)), /presets/, "a preset's name only");
    // (the pit floor: 25 m under the lowest solid, past all of them by 60 m, the game's pit floor's presets)
    const pit = abyssUnder([
      { position: [0, 99.75, 0], size: [40, 0.5, 40] },
      { position: [30, 103, 0], size: [2, 6, 2] },
    ]);
    assert.deepEqual(pit?.presets, ABYSS, "the game's pit floor");
    assert.equal(pit?.position[1], 99.5 - ABYSS_BELOW, "under the lowest solid's bottom");
    assert.ok(
      pit!.size[0] >= 50 + 2 * ABYSS_PAST && pit!.size[2] >= 40 + 2 * ABYSS_PAST && pit!.navmesh === false,
      JSON.stringify(pit),
    );
    assert.equal(abyssUnder([]), null, "none for a map of no solid");
  },

  "a map's navmesh: its solids but those of navmesh = 0, and its navmesh = 1 areas' triangles as the exporter writes them":
    (_game: FakeGame, assert) => {
      const cube = { min: [-1, -1, -1], max: [1, 1, 1] };
      const gltf = {
        accessors: [cube],
        meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
        nodes: [
          { name: "In", translation: [0, 0, 0], extras: { start: "In" } },
          { name: "Ground", mesh: 0, translation: [0, -0.25, 0], scale: [20, 0.25, 20] },
          { name: "Counter", mesh: 0, translation: [4, 0.5, 2], scale: [2, 0.5, 0.5], extras: { navmesh: 0 } },
          {
            name: "PoolEdge",
            mesh: 0,
            translation: [-6, 0.25, 0],
            scale: [3, 0.25, 0.2],
            extras: { wall: 1, navmesh: 0 },
          },
          // (a ramp, as export_map.py writes a nav_area: its triangles, the game's axes, no mesh)
          { name: "Ramp", extras: { nav: [0, 0, 10, 2, 0, 10, 2, 1, 14, 0, 0, 10, 2, 1, 14, 0, 1, 14] } },
        ],
      };
      const l = layoutOf("map.glb", sceneNodes(gltf));
      assert.deepEqual(
        l.solids.map((b) => b.navmesh ?? true),
        [true, false, false],
        "the ground on it, the counter and the pool's edge left out",
      );
      assert.deepEqual(l.looks, ["Ground", "Counter"], "the counter still drawn");
      assert.deepEqual(
        l.navAreas,
        [
          [
            [0, 0, 10],
            [2, 0, 10],
            [2, 1, 14],
          ],
          [
            [0, 0, 10],
            [2, 1, 14],
            [0, 1, 14],
          ],
        ],
        "the ramp's two triangles",
      );
      assert.ok(!l.looks.includes("Ramp") && l.solids.length === 3, "the area neither drawn nor solid");
      const odd = (extras: Record<string, unknown>, mesh = true) =>
        broken(() =>
          layoutOf(
            "s.glb",
            sceneNodes({
              ...gltf,
              nodes: [gltf.nodes[0], { name: "X", ...(mesh ? { mesh: 0 } : {}), translation: [0, 0, 0], extras }],
            }),
          ),
        ) ?? "";
      assert.match(
        odd({ navmesh: 1 }),
        /export_map/,
        "a stand-in exported as a mesh is refused: the exporter writes its triangles",
      );
      assert.match(odd({ navmesh: 2 }), /is 0 .* or 1/);
      assert.match(odd({ actor: "Obj_Pot_A_01", navmesh: 0 }, false), /on a wall or a mesh of the look/);
      assert.match(odd({ nav: [0, 0, 0, 1, 0, 0] }, false), /nine numbers/);
    },

  "a piece by a flag: a mesh of the look or a wall there while its flag says so, not the map's look nor its solids": (
    _game: FakeGame,
    assert,
  ) => {
    const cube = { min: [-1, -1, -1], max: [1, 1, 1] };
    const node = (name: string, extras: Record<string, unknown>) => ({
      name,
      mesh: 0,
      translation: [0, 1.5, -10],
      scale: [2, 1.5, 0.2],
      extras,
    });
    const gltf = (nodes: unknown[]) => ({
      accessors: [cube],
      meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
      nodes: [{ name: "In", translation: [0, 0, 0], extras: { start: "In" } }, ...nodes],
    });
    const l = layoutOf(
      "map.glb",
      sceneNodes(
        gltf([
          node("GateBars", { presence: "!GateOpen", solid: 0 }),
          node("GateWall", { presence: "!GateOpen", wall: 1 }),
          node("Bridge", { presence: "GateOpen" }),
          node("Floor", {}),
        ]),
      ),
    );
    assert.deepEqual(
      l.pieces.map((p) => [p.name, p.presence, p.drawn, p.box?.size ?? null]),
      [
        ["GateBars", { flag: "GateOpen", not: true }, true, null],
        ["GateWall", { flag: "GateOpen", not: true }, false, [4, 3, 0.4]],
        ["Bridge", { flag: "GateOpen" }, true, [4, 3, 0.4]],
      ],
      "the bars only draw, the wall only holds, the bridge both",
    );
    assert.deepEqual(l.looks, ["Floor"], "a piece is drawn from its own file, not the look's");
    assert.equal(l.solids.length, 1, "nor among the solids written once as the map's collision");
    assert.equal(
      pieceFile("data/maps/m/map.glb", { flag: "GateOpen", not: true }),
      "data/maps/m/piece-not-GateOpen.glb",
    );
    assert.equal(pieceFile("data/maps/m/map.glb", { flag: "GateOpen" }), "data/maps/m/piece-GateOpen.glb");
    for (const [extras, why] of [
      [{ exit: "m:In", presence: "GateOpen" }, /open/],
      [{ water: 1, presence: "GateOpen" }, /not yet/],
      [{ presence: "a flag" }, /presence/],
    ] as const) {
      assert.ok(
        why.test(broken(() => layoutOf("s.glb", sceneNodes(gltf([node("Odd", extras)]))))),
        JSON.stringify(extras),
      );
    }
    const m = { data: { id: "m", scene: "data/maps/m/map.glb" }, layout: l } as unknown as CampaignMap;
    assert.ok(mapFlags([m]).includes("GateOpen"), "its flag one of the content's");
  },

  "a doorway barred until its floor switch is pressed: the bars and the wall behind them pieces by the switch's flag": (
    _game: FakeGame,
    assert,
  ) => {
    const m = barsModel as unknown as { map: Json; nodes: unknown[] };
    readMapFile("test/model/map/bars-lifted.json", m.map);
    const l = layoutOf("bars-lifted", sceneNodes(m as never));
    assert.deepEqual(
      l.actors.map((a) => [a.actor, a.on]),
      [["Obj_StepSwitch_A_02", "BarsLifted"]],
      "the game's switch, its tree setting the flag",
    );
    assert.deepEqual(
      l.pieces.map((p) => [p.name, p.presence.not === true, p.drawn, p.box !== null]),
      [
        ["BarsDown", true, true, false],
        ["BarsWall", true, false, true],
        ["BarsUp", false, true, false],
      ],
      "the bars down and their wall while it is not set, raised once it is",
    );
    assert.deepEqual(l.looks, ["Floor"]);
    assert.equal(l.exits.length, 1, "the way on, past the bars");
  },

  "rooms: a corridor that twists about its length, moving with its walls; a drawbridge lowered by its flag": (
    _game: FakeGame,
    assert,
  ) => {
    const m = corridorModel as unknown as { map: Json; nodes: unknown[] };
    readMapFile("test/model/map/twisting-corridor.json", m.map);
    const l = layoutOf("twisting-corridor", sceneNodes(m as never));
    const [bridge, corridor] = [
      l.rooms!.find((r) => r.name === "Bridge")!,
      l.rooms!.find((r) => r.name === "Corridor")!,
    ];
    assert.deepEqual(l.rooms!.map((r) => r.name).sort(), ["Bridge", "Corridor"]);
    assert.deepEqual(l.looks, ["Hall"], "the rooms' meshes drawn from their own files, not the look");
    assert.equal(corridor.boxes.length, 2, "the moving corridor's floor and wall its own");
    assert.equal(l.solids.length, 2, "the hall's floor, and the fixed bridge's mesh the map's");
    assert.deepEqual(corridor.pivot, [0, 2, 0]);
    assert.deepEqual(bridge.when, [{ flag: "BridgeDown", anim: "Lower" }]);
    // (its animation mixed between its keys)
    const half = poseOf(corridor.anims.Twist, 1.5);
    assert.ok(Math.abs(half.roll - 67.5) < 1e-9 && half.yaw === 0, `between its keys: ${JSON.stringify(half)}`);
    assert.equal(poseOf(corridor.anims.Twist, 9).roll, 90, "past its end: its last key");
    // (a quarter turn about its length: the wall to the side, 2 m from the pivot, now 2 m over it)
    const twisted = poseOf(corridor.anims.Twist, 2);
    const wall = posed(corridor, twisted, [2, 2, 0]);
    assert.ok(Math.abs(wall[0]) < 1e-9 && Math.abs(wall[1] - 4) < 1e-9, `the wall over: ${wall}`);
    const floor = posed(corridor, twisted, [0, -0.25, 0]);
    assert.ok(Math.abs(floor[0] - 2.25) < 1e-9 && Math.abs(floor[1] - 2) < 1e-9, `the floor to the side: ${floor}`);
    setPlaces(new Map());
    const boxes = posedBoxes("twisting-corridor", corridor, twisted);
    assert.ok(Math.abs(boxes[1].position[1] - 4) < 1e-9, "its boxes follow it");
    // (its look drawn at its file's origin posed: the origin, 2 m under the pivot, turned to its side)
    const look = lookAt("twisting-corridor", corridor, twisted);
    assert.ok(
      Math.abs(look.at[0] - 2) < 1e-9 && Math.abs(look.at[1] - (2 + LIFT)) < 1e-9 && look.roll === 90,
      JSON.stringify(look),
    );
    // (near: from its bounds)
    assert.equal(distanceTo("twisting-corridor", corridor, REST, { x: 0, y: LIFT + 1, z: 0 }), 0, "inside it");
    assert.ok(distanceTo("twisting-corridor", corridor, REST, { x: 0, y: LIFT, z: 60 }) > 30, "far from it");
    // (the drawbridge lowered about its hinge toward the corridor: its top, 6 m up, down on the corridor's end)
    const down = posed(bridge, poseOf(bridge.anims.Lower, 3), [0, 6, -14]);
    assert.ok(Math.abs(down[1]) < 1e-9 && Math.abs(down[2] + 8) < 1e-9, `lowered: ${down}`);
    // (a room's mistakes said)
    const room = (extras: object) => ({
      name: "RoomX",
      translation: [0, 0, 0],
      extras: { room: { name: "X", bounds: { min: [0, 0, 0], max: [1, 1, 1] }, ...extras } },
    });
    const start = { name: "In", translation: [0, 0, 0], extras: { start: "In" } };
    const gltf = (nodes: unknown[]) =>
      ({
        accessors: [{ min: [-1, -1, -1], max: [1, 1, 1] }],
        meshes: [{ primitives: [{ attributes: { POSITION: 0 } }] }],
        nodes,
      }) as never;
    assert.ok(
      /names no animation of the room/.test(
        broken(() => layoutOf("s.glb", sceneNodes(gltf([start, room({ when: { F: "Open" } })])))),
      ),
    );
    assert.ok(
      /names no room of the scene/.test(
        broken(() =>
          layoutOf(
            "s.glb",
            sceneNodes(gltf([start, { name: "W", translation: [0, 0, 0], extras: { wall: 1, room: "Y" } }])),
          ),
        ),
      ),
    );
    assert.ok(
      /a room is shown from code, a piece by its flag/.test(
        broken(() =>
          layoutOf(
            "s.glb",
            sceneNodes(
              gltf([
                start,
                room({}),
                { name: "W", translation: [0, 0, 0], extras: { wall: 1, room: "X", presence: "F" } },
              ]),
            ),
          ),
        ),
      ),
    );
  },

  "a solid piece keeps Link out of it while it is there: put at its nearer side, not over it nor under it": (
    _game: FakeGame,
    assert,
  ) => {
    const b = { position: [0, 1.7, 0] as const, size: [4, 3.4, 0.4] as const, turn: 0 };
    const at = (x: number, y: number, z: number) => keptOut(b, { x, y: y + LIFT, z });
    assert.equal(at(0, 0, 2), null, "in front of it");
    assert.deepEqual(at(0.5, 0, 0.1), { x: 0.5, y: LIFT, z: 0.2 + LINK_RADIUS }, "out by its nearer face");
    assert.deepEqual(at(0.5, 0, -0.05), { x: 0.5, y: LIFT, z: -(0.2 + LINK_RADIUS) });
    assert.deepEqual(at(1.95, 0, 0), { x: 2 + LINK_RADIUS, y: LIFT, z: 0 }, "by its end");
    assert.equal(at(0, 3.4, 0), null, "standing over it");
    assert.equal(at(0, -HEIGHT - 0.1, 0), null, "under it, his head below it");
    // (turned a quarter turn: its width along z)
    const q = keptOut({ ...b, turn: 90 }, { x: 0.1, y: LIFT, z: 1 });
    assert.ok(q && Math.abs(q.x - (0.2 + LINK_RADIUS)) < 1e-9 && Math.abs(q.z - 1) < 1e-9, JSON.stringify(q));
    assert.ok(
      present({ flag: "A", not: true }, () => 0) &&
        !present({ flag: "A" }, () => 0) &&
        present({ flag: "A" }, (n) => (n === ":A" ? 1 : 0)),
    );
  },

  "the Ember Mine's portcullis: down while MineFire is not set, Link kept out of it; raised once it is": async (
    game: FakeGame,
    assert,
  ) => {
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
    await game.start();
    await started(game);
    assert.equal(game.content!.error, null, String(game.content!.error));
    for (const f of [":MineFire", ":MineFireOn1"]) game.setFlag(f, 0);
    game.enterMap(gameName("emberfall"));
    await game.frames(30);
    const models = () => game.gfx.world.shapes.filter((s) => s.kind === "model" && s.maxDistance >= 2000);
    // (every map's look is the game's models (the default): the world layer draws the mine's two pieces' files alone)
    assert.equal(
      models().length,
      2,
      `the mine's two pieces' files: ${JSON.stringify(models().map((s) => [s.a, s.visible]))}`,
    );
    assert.equal(models().filter((s) => !s.visible).length, 1, "one of the two pieces hidden: the raised gate");
    const raised = models().find((s) => !s.visible)!.id;
    // (the gate in the mine, the mine 55 m north of Emberfall's origin: its mouth at z -54.35 - 20.45, the terrace 2 m up)
    game.setPlayer({ position: { x: -8, y: LIFT + 2, z: -55 - 19.9 + 0.05 } });
    await game.frames(5);
    // (the fake game takes no player.setPosition of a mod's: the runtime says it kept him out, and where to)
    const kept = () =>
      game.logs
        .map((l) => l.text)
        .filter((t) => t.includes("maps: Link kept out of MineGateWall in ember-mine (there by !MineFire)"));
    assert.equal(kept().length, 1, "kept out of the shut gate, said once while he pushes on it");
    game.setPlayer({ position: { x: -8, y: LIFT + 2, z: -55 - 19.9 + 0.2 + LINK_RADIUS + 0.01 } });
    await game.frames(5);
    game.setPlayer({ position: { x: -8, y: LIFT + 2, z: -55 - 19.9 - 0.1 } });
    await game.frames(5);
    assert.equal(kept().length, 2, "and again when he walks into it again, from the mine's side");
    // (the floor switch pressed: its tree sets its own flag, the gimmicks MineFire)
    game.setFlag(":MineFireOn1", 1);
    await game.frames(30);
    assert.equal(storedFlags(game).MineFire, 1, "MineFire set by the switch");
    assert.equal(models().filter((s) => !s.visible).length, 1, "one piece hidden still");
    assert.ok(models().find((s) => s.id === raised)?.visible, "the raised gate shown now");
    assert.notEqual(models().find((s) => !s.visible)!.id, raised, "and the shut one hidden");
    game.setPlayer({ position: { x: -8, y: LIFT + 2, z: -55 - 19.9 + 0.2 + LINK_RADIUS + 0.01 } });
    await game.frames(3);
    game.setPlayer({ position: { x: -8, y: LIFT + 2, z: -55 - 19.9 } });
    await game.frames(5);
    assert.equal(kept().length, 2, "raised: Link walks under it");
  },

  "the content stage reads the five maps Blender exported, and makes the pickup": async (game: FakeGame, assert) => {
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
    await game.start();
    await started(game);
    assert.equal(game.content!.error, null, `the content module ran: ${String(game.content!.error)}`);
    const logs = game.logs.map((l) => JSON.stringify(l));
    assert.ok(
      logs.some((l) => l.includes("maps: 5 maps read, 5 made; 2 pickups, 1 shelves laid")),
      logs.filter((l) => l.includes("maps read")).join(" | "),
    );
    // (the chests kept opened: an opened copy of each chest actor, named as the runtime looks for it, IsOpened true)
    assert.ok(
      logs.some((l) =>
        l.includes(
          "chest(s) kept opened by the campaign's flags (Obj_TBox_A_01, Obj_TBox_GlassTruth_A_01 opened copies)",
        ),
      ),
      logs.filter((l) => l.includes("kept opened")).join(" | "),
    );
    assert.ok(!logs.some((l) => l.includes("opened copy is")), "named as the runtime looks for it");
    const copies = Object.entries(game.content!.outputs)
      .filter(([path]) => /OpenedChest\d/.test(path))
      .map(([path]) => path);
    assert.ok(copies.length >= 2, `the opened copies made: ${copies.join(", ")}`);
    // (placed in the maps beside the game's chests, each there by its chest's flag)
    const dynamic = Object.entries(game.content!.outputs)
      .filter(([path]) => path.endsWith("_Dynamic.bcett.byml.zs"))
      .map(([, v]) => String(v))
      .join("");
    assert.ok(/OpenedChest1/.test(dynamic) && /OpenedChest2/.test(dynamic), "the opened copies placed");
  },

  "the kids' hole: Emberfall's rock over it, gone for good once lifted; under it the kids' hideout, a map of its own: the game's grotto, the Heart Container, the Deku Shield's chest up under its roof":
    async (game: FakeGame, assert) => {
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
      await game.start();
      await started(game);
      // (each map's placements as the game reads them: their names written in the file)
      const placed = (id: string): string => {
        const file = Object.entries(game.content!.outputs).find(([path]) =>
          path.endsWith(`/${gameName(id)}_Dynamic.bcett.byml.zs`),
        );
        assert.ok(file, `${id}'s placements made`);
        return String(file![1]);
      };
      const field = placed("emberfall");
      assert.ok(field.includes("Obj_LiftRock_A_01"), "the game's liftable rock in Emberfall");
      assert.ok(field.includes("KidsRockLifted"), "there while the rock is not lifted (its presence)");
      const fixedOf = (id: string): string =>
        String(
          Object.entries(game.content!.outputs).find(([path]) =>
            path.endsWith(`/${gameName(id)}_Static.bcett.byml.zs`),
          )?.[1] ?? "",
        );
      // (the hole's joint in Emberfall, nothing of the grotto: the hideout is a map of its own, the hole's loading zone into it)
      const fieldFixed = fixedOf("emberfall");
      assert.ok(
        field.includes("Land_HrlField_HidingHoleJoint_A_01") ||
          fieldFixed.includes("Land_HrlField_HidingHoleJoint_A_01"),
        "the hole's joint",
      );
      for (const name of [
        "Land_HidingHole_Base_A_01",
        "Obj_Plant_MagicBeanLeaf_A_02",
        "HidingHole_Entry_01",
        "TBox_Shield_Deku",
        "Obj_Heart_Container",
      ]) {
        assert.ok(!fieldFixed.includes(name) && !field.includes(name), `Emberfall has no ${name}`);
      }
      // (the hideout: the game's grotto, its way out the game's logic module over its pieces; its chests, the Heart
      // Container's and the Deku Shield's up under its roof, the web under it there until it is gone)
      const den = placed("kids-hideout");
      const fixed = fixedOf("kids-hideout");
      for (const name of [
        "Land_HidingHole_Base_A_01",
        "Obj_Plant_MagicBeanLeaf_A_02",
        "HidingHole_Exit_01",
        "Gimmick_GetOnMagicBeanLeaf_A_02_Move_65e4",
        "Area_c89a",
        "Obj_TBox_A_01",
        "Obj_Heart_Container",
        "TBox_Shield_Deku",
        "Obj_InsideTheDekuTree_SpiderWeb_A_02",
        "ShieldWebCleared",
      ]) {
        assert.ok(fixed.includes(name) || den.includes(name), `the hideout has ${name}`);
      }
      assert.ok(!fixed.includes("hideout-planks") && !den.includes("RoofWebCleared"), "the roof den is gone");
      assert.equal(game.content!.error, null, String(game.content!.error));
    },

  "the kids' hideout's leaf rises into an exit: the game's grotto way out ends at the shaft's top and the travel's fade is at once while LeafLeaves is set, set in that map only":
    async (game: FakeGame, assert) => {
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
      await game.start();
      await started(game);
      assert.equal(game.content!.error, null, String(game.content!.error));
      // (the flow patch: before the exit's warp (Event90), the check of LeafLeaves, which ends the way out there)
      const flow = Object.values(game.content!.outputs).find(
        (o) => typeof o !== "string" && o.target === "Event/EventFlow/GimmickFlow_Common.bfevfl.zs",
      ) as
        | { flow?: { op: string; before?: string; flag?: string; then?: string; next?: string; id?: string }[] }
        | undefined;
      assert.ok(flow?.flow, `the grotto flow patched: ${Object.keys(game.content!.outputs).join(" | ")}`);
      const branch = flow!.flow!.find((o) => o.op === "branch");
      assert.ok(branch && branch.before === "Event90" && branch.flag === ":LeafLeaves", JSON.stringify(flow!.flow));
      const end = flow!.flow!.find((o) => o.id === branch!.then);
      assert.ok(end && end.op === "action" && end.next === undefined, "its end: an action with no next");
      // (and the travel's own fade out (Dm_SY_BancChangeGo's Event1) black at once while it is set)
      const go = Object.values(game.content!.outputs).find(
        (o) => typeof o !== "string" && o.target === "Event/EventFlow/Dm_SY_BancChangeGo.bfevfl.zs",
      ) as typeof flow;
      const black = go?.flow?.find((o) => o.op === "branch");
      assert.ok(black && black.before === "Event1" && black.flag === ":LeafLeaves", JSON.stringify(go?.flow));
      const fade = go!.flow!.find((o) => o.id === black!.then) as
        | { action?: string; params?: { Length?: number } }
        | undefined;
      assert.ok(fade && fade.action === "EventEventFadeOut" && fade.params?.Length === 0, "a fade out in no time");
      // (set in the hideout, clear in Emberfall: the game's flag (the content's, as the fake makes it))
      game.setFlag(":LeafLeaves", 0);
      game.enterMap(gameName("kids-hideout"));
      await game.frames(5);
      assert.equal(game.flag(":LeafLeaves"), 1, "in the hideout: set");
      game.enterMap(gameName("emberfall"));
      await game.frames(5);
      assert.equal(game.flag(":LeafLeaves"), 0, "in Emberfall: clear");
      assert.equal(storedFlags(game).LeafLeaves, undefined, "never the playthrough's");
    },

  "Emberfall's Goron stall: the game's shopkeeper placed with its goods for sale, each there while it is offered":
    async (game: FakeGame, assert) => {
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
      await game.start();
      await started(game);
      assert.equal(game.content!.error, null, String(game.content!.error));
      const file = (kind: string) =>
        String(
          Object.entries(game.content!.outputs).find(([path]) =>
            path.endsWith(`/${gameName("emberfall")}_${kind}.bcett.byml.zs`),
          )?.[1] ?? "",
        );
      const fixed = file("Static");
      const dynamic = file("Dynamic");
      // (as Goron City's: the keeper and its goods static, the keeper linked to them, each goods its index in the keeper's list)
      for (const name of [
        "Npc_Goron_011_Shop_Child",
        "Shop_BombBundle_01",
        "Shop_Bottle_RedPotion",
        "Shop_Heart",
        "Shop_Board_Bundle_05",
        "AnchorAction1",
        "DestinationAnchor",
        "ForSale",
        "ShopItemIndex",
      ]) {
        assert.ok(fixed.includes(name), `the stall's static placements have ${name}`);
      }
      // (each goods there while the shops' runtime says it is offered; the potion's sold-out board once it is sold out)
      for (const flag of ["OnShelfGoronStall0", "OnShelfGoronStall1", "OnShelfGoronStall2"])
        assert.ok(fixed.includes(flag), `a goods there by ${flag}`);
      assert.ok(
        dynamic.includes("Shop_Board_SoldOut") && dynamic.includes("SoldOutGoronStall1"),
        "the sold-out board, by its flag",
      );
    },

  "the kids' rock, too big for the game to lift, is heaved with the bracelet through the game's small rock hidden at its side":
    async (game: FakeGame, assert) => {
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
      await game.start();
      await started(game);
      const line = game.logs.map((l) => l.text).find((t) => t.includes(": KidsRockLifted set once it is gone")) ?? "";
      const w = /maps: (\S+) watched in (\S+) at ([-\d.]+),([-\d.]+),([-\d.]+)/.exec(line);
      assert.ok(w, line);
      const at = { x: Number(w![3]), y: Number(w![4]), z: Number(w![5]) };
      game.enterMap(w![2]);
      await game.frames(10);
      game.setPlayer({ position: { x: at.x, y: at.y, z: at.z + 4 } });
      game.setActor("link", {
        type: "Player",
        position: { x: at.x, y: at.y, z: at.z + 4 },
        rotation: { yaw: 180, pitch: 0, roll: 0 },
      });
      game.setActor("rock", { file: w![1], position: at, scale: { x: 3.5, y: 3.5, z: 3.5 }, body: true, lift: null });
      await game.frames(20);
      const grips = () => game.spawned.live.filter((s) => s.type === GRIP);
      assert.equal(grips().length, 0, "no bracelet: nothing to lift it by");
      game.setHeld("Item_Gauntlet_Goron", 1);
      await game.frames(60);
      assert.equal(
        grips().length,
        1,
        `the bracelet: the game's small rock at its side: ${game.logs
          .map((l) => l.text)
          .filter((t) => /not made|made no/.test(t))
          .join(" | ")}`,
      );
      const grip = grips()[0];
      assert.ok(
        Math.abs(grip.position.z - (at.z + 1.505)) < 0.01 && Math.abs(grip.position.x - at.x) < 0.01,
        `at its edge nearest Link: ${JSON.stringify(grip.position)}`,
      );
      // (the game's rock as it comes, seen and liftable: hidden at once)
      game.setActor(grip.testKey, { file: GRIP, position: grip.position, visible: true, lift: "free", body: true });
      await game.frames(5);
      assert.ok(
        game.actorWrites.some((x) => x.key === grip.testKey && x.visible === false),
        `hidden: ${JSON.stringify(game.actorWrites.slice(-3))}`,
      );
      // (Link lifts the small one: the big one over his head)
      game.setActor(grip.testKey, { lift: "carried", lifter: "link" });
      await game.frames(5);
      const over = game.attached.live.find((a) => a.child === "rock");
      assert.ok(over && over.parent === "link" && over.bone === "Head", `carried: ${JSON.stringify(game.attached)}`);
      // (thrown: the big one flies along over it)
      game.setActor(grip.testKey, { lift: "thrown", position: { x: at.x, y: at.y + 1, z: at.z + 6 } });
      await game.frames(5);
      assert.ok(
        game.attached.ended.some((a) => a.child === "rock" && a.why === "detached"),
        "let go of his head",
      );
      const moved = game.actorWrites.filter(
        (x) => x.key === "rock" && x.position && Math.abs(x.position.z - (at.z + 6)) < 0.01,
      );
      assert.ok(
        moved.some((x) => Math.abs(x.position!.y - (at.y + 1 + 1.05)) < 0.01),
        `flies over the small one: ${JSON.stringify(moved.slice(-2))}`,
      );
      // (the small one breaks where it lands: the big one gone with it, its flag set)
      game.removeActor(grip.testKey);
      await game.frames(60);
      assert.equal(storedFlags(game).KidsRockLifted, 1, "the rock gone: the hole open");
      assert.equal(
        strongEnough("Item_Gauntlet_Goron", (i) => (i === "Item_Gauntlet_Gold" ? 1 : 0)),
        true,
        "a better gauntlet does",
      );
      assert.equal(
        strongEnough("Item_Gauntlet_Silver", (i) => (i === "Item_Gauntlet_Goron" ? 1 : 0)),
        false,
        "a weaker one does not",
      );
      assert.deepEqual(gripAt({ x: 0, y: 0, z: 0 }, { x: 3, z: 4 }, 1), { x: 0.6, y: 0, z: 0.8 });
    },

  "a placement with on is the game's switch or torch, its tree a copy that sets its own flag; the flag once all are": (
    _game: FakeGame,
    assert,
  ) => {
    const g = readGimmicksFile("gimmicks.json", gimmicksFile as Json);
    const nodes = [
      { name: "Gate", translation: [0, 0, 0], extras: { start: "Gate" } },
      { name: "Switch", translation: [1, 0, 1], extras: { actor: "Obj_StepSwitch_A_02", on: "Fire" } },
      { name: "TorchA", translation: [2, 0, 1], extras: { actor: "Obj_CandleStick_A_02", on: "Lit" } },
      { name: "TorchB", translation: [3, 0, 1], extras: { actor: "Obj_CandleStick_A_02", on: "Lit" } },
      {
        name: "Web",
        translation: [4, 2, 1],
        extras: { actor: "Obj_InsideTheDekuTree_SpiderWeb_A_02", shot: "WebShot", presence: "!WebShot" },
      },
    ];
    const layout = layoutOf("map.glb", sceneNodes({ nodes }));
    assert.equal(layout.actors[0].on, "Fire");
    assert.equal(layout.actors[3].shot, "WebShot");
    const maps = [{ data: { ...(emberfall as object), id: "here" } as never, layout }];
    assert.deepEqual(
      mapFlags(maps),
      ["Fire", "Lit", "WebShot"],
      "on and shot flags are the campaign's, kept with the playthrough",
    );
    const parts = onParts(maps, g);
    assert.deepEqual(
      parts.map((p) => [p.index, p.flag, p.part, p.recipe.actor]),
      [
        [0, "Fire", "FireOn1", "Obj_StepSwitch_A_02"],
        [1, "Lit", "LitOn1", "Obj_CandleStick_A_02"],
        [2, "Lit", "LitOn2", "Obj_CandleStick_A_02"],
      ],
    );
    // (the switch's tree: its On branch's third child run beside the flag's set, the game's own class)
    const t = onTree(parts[0], "Mword.FireOn1");
    assert.equal(t.from, "AI/Obj_StepSwitch_A_02.root.ainb");
    assert.deepEqual(t.add[0], {
      id: "Tell",
      class: "OneShotSetNonStructGameDataBool",
      inputs: { GameDataFullName: "Mword.FireOn1", Value: true, GameDataIndex: -1 },
    });
    assert.deepEqual(t.add[1], { id: "Both", kind: "simultaneous", children: ["Tell", 68] });
    assert.deepEqual(t.patch, [{ op: "link", node: 67, link: 2, to: "Both" }]);
    assert.deepEqual(
      onTree(parts[1], "x").patch,
      [{ op: "link", node: 2, link: 0, to: "Both" }],
      "the torch: its IsBurning's True",
    );
    // (the flag: every part on)
    const lit = parts.filter((p) => p.flag === "Lit");
    assert.equal(
      allOn(lit, (f) => (f === "LitOn1" ? 1 : 0)),
      false,
      "one of two torches",
    );
    assert.equal(
      allOn(lit, () => 1),
      true,
      "both",
    );
    assert.equal(
      allOn([], () => 1),
      false,
      "none: never",
    );
    // (a placement whose actor has no recipe, a broken file)
    const odd = layoutOf(
      "map.glb",
      sceneNodes({
        nodes: [nodes[0], { name: "Pot", translation: [0, 0, 0], extras: { actor: "Obj_Pot_A_01", on: "Pot" } }],
      }),
    );
    assert.ok(
      /Obj_Pot_A_01 is placed with on = "Pot", and maps\/gimmicks.json has no recipe/.test(
        broken(() => onParts([{ data: maps[0].data, layout: odd }], g)),
      ),
    );
    assert.ok(
      /on/.test(
        broken(() =>
          layoutOf(
            "s.glb",
            sceneNodes({
              nodes: [nodes[0], { name: "S", translation: [0, 0, 0], extras: { actor: "A", on: "x".repeat(19) } }],
            }),
          ),
        ),
      ),
      "an on flag leaves room for its parts'",
    );
    assert.equal(
      broken(() =>
        readGimmicksFile("g.json", {
          format: "flame.gimmicks/1",
          on: [{ actor: "A", tree: "AI/A.root.ainb", node: 1, link: 0 }],
        }),
      ),
      "g.json at on[0].child: wants a number",
    );
    assert.ok(
      /again/.test(
        broken(() =>
          readGimmicksFile("g.json", {
            format: "flame.gimmicks/1",
            on: [...(gimmicksFile.on as Json[]), gimmicksFile.on[0] as Json],
          }),
        ),
      ),
      "one recipe an actor",
    );
    // (a shot: aimed at a target within near, ahead, within far; the nearest unset one)
    const eye = { x: 0, y: 1, z: 0 };
    assert.equal(aimedAt(eye, { x: 0, y: 1, z: 10 }, { x: 0.5, y: 0.5, z: 8 }, 1.2, 40), true);
    assert.equal(aimedAt(eye, { x: 0, y: 1, z: 10 }, { x: 3, y: 0.5, z: 8 }, 1.2, 40), false, "beside the line");
    assert.equal(aimedAt(eye, { x: 0, y: 1, z: 10 }, { x: 0, y: 0.5, z: -8 }, 1.2, 40), false, "behind");
    assert.equal(aimedAt(eye, { x: 0, y: 1, z: 10 }, { x: 0, y: 0.5, z: 50 }, 1.2, 40), false, "too far");
    const targets = [
      { map: "M", at: [0, 0.5, 20] as const, flag: "Far" },
      { map: "M", at: [0, 0.5, 8] as const, flag: "Near" },
      { map: "N", at: [0, 0.5, 4] as const, flag: "Other" },
    ];
    assert.equal(
      shotTarget(targets, "M", eye, { x: 0, y: 1, z: 10 }, 1.2, 40, () => false)?.flag,
      "Near",
      "the nearest",
    );
    assert.equal(
      shotTarget(targets, "M", eye, { x: 0, y: 1, z: 10 }, 1.2, 40, (f) => f === "Near")?.flag,
      "Far",
      "one set already is passed",
    );
  },

  "the Ember Mine's floor switch: pressed, its own flag set by its tree, MineFire set and the torch by the web lit by the game's fire":
    async (game: FakeGame, assert) => {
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
      await game.start();
      await started(game);
      assert.equal(game.content!.error, null, String(game.content!.error));
      const decls = (
        game.content!.plan as { decls: { kind: string; def: { id?: string; from?: string; components?: unknown } }[] }
      ).decls;
      const tree = decls.find((d) => d.kind === "tree" && d.def.id === "MineFireOn1T");
      assert.ok(
        tree,
        `its tree: ${JSON.stringify(decls.map((d) => [d.kind, d.def.id]).filter((d) => String(d[1]).includes("On")))}`,
      );
      assert.equal(tree!.def.from, "AI/Obj_StepSwitch_A_02.root.ainb");
      const copy = decls.find((d) => d.kind === "actor" && d.def.id === "MineFireOn1");
      assert.ok(copy && copy.def.from === "Obj_StepSwitch_A_02", "a copy of the game's switch");
      // (the mine joined to Emberfall: one map of the game, the group's, named in the log)
      const line =
        game.logs.map((l) => l.text).find((t) => t.includes("maps: MineFire set once its placement is on, in ")) ?? "";
      const map = /, in (\S+)$/.exec(line)?.[1];
      assert.ok(map, line);
      const placed = String(
        Object.entries(game.content!.outputs).find(([path]) => path.endsWith(`/${map}_Dynamic.bcett.byml.zs`))?.[1] ??
          "",
      );
      assert.ok(placed.includes("MineFireOn1"), "the copy placed in the mine");
      assert.ok(!placed.includes("Obj_CandleStick_A_01"), "no burning torch by presence: the one torch is lit");
      // (the content's flags, as the game has them: the fake game has a flag once it is set)
      for (const f of [":MineFire", ":MineFireOn1"]) game.setFlag(f, 0);
      game.enterMap(map!);
      await game.frames(30);
      assert.equal(storedFlags(game).MineFire ?? 0, 0, "not pressed yet");
      // (the switch's tree sets its own flag when it is on)
      const fires = () =>
        [...game.spawned.live, ...game.spawned.ended].filter(
          (s) => s.type === "Obj_ChemicalCollision_For_CandleStick_A_01",
        ).length;
      assert.equal(fires(), 0, "the torch cold");
      game.setFlag(":MineFireOn1", 1);
      await game.frames(90);
      assert.equal(storedFlags(game).MineFire, 1, "pressed: MineFire kept with the playthrough");
      assert.equal(game.flag(":MineFire"), 1, "and the game's flag");
      assert.equal(fires(), 1, "the torch lit by the game's fire, once");
      // (a load: the game's torch out again, lit again as the map is entered)
      game.enterMap("Elsewhere");
      await game.frames(30);
      game.enterMap(map!);
      await game.frames(90);
      assert.equal(fires(), 2, "lit again after the load");
    },

  "the Goron Chamber's torches: each one lit stays lit, alone, after a load; all three lit set ChamberLit and the bomb flowers there":
    async (game: FakeGame, assert) => {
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
      await game.start();
      await started(game);
      assert.equal(game.content!.error, null, String(game.content!.error));
      const own = ["ChamberLitSE", "ChamberLitNW", "ChamberLitNE"];
      const decls = (game.content!.plan as { decls: { kind: string; def: { id?: string; from?: string } }[] }).decls;
      for (const id of own) {
        assert.equal(
          decls.find((d) => d.kind === "tree" && d.def.id === `${id}T`)?.def.from,
          "AI/BurnAndLockOnAttentionControlCandlestick.root.ainb",
          `${id}'s tree`,
        );
        assert.equal(
          decls.find((d) => d.kind === "actor" && d.def.id === id)?.def.from,
          "Obj_CandleStick_A_02",
          `${id}, the game's puzzle torch`,
        );
      }
      const line =
        game.logs
          .map((l) => l.text)
          .find((t) => t.includes("maps: ChamberLit set once its 3 placements are on, in ")) ?? "";
      const map = /, in (\S+)$/.exec(line)?.[1];
      assert.ok(map, line);
      const placed = String(
        Object.entries(game.content!.outputs).find(([path]) => path.endsWith(`/${map}_Dynamic.bcett.byml.zs`))?.[1] ??
          "",
      );
      for (const name of [...own, "Obj_CandleStick_A_01", "Obj_BombFlower_A_03"])
        assert.ok(placed.includes(name), `the chamber places ${name}`);
      assert.equal(placed.split("Obj_CandleStick_A_01").length - 1, 1, "one burning torch, the tunnel's: no lit twins");
      const parts = own.map((id) => `:${id}`);
      for (const f of [":ChamberLit", ...parts]) game.setFlag(f, 0);
      game.enterMap(map!);
      await game.frames(30);
      const fires = () =>
        [...game.spawned.live, ...game.spawned.ended].filter(
          (s) => s.type === "Obj_ChemicalCollision_For_CandleStick_A_01",
        );
      assert.equal(fires().length, 0, "all cold: none lit");
      // (Link lights two: their trees set their own flags, kept with the playthrough)
      game.setFlag(parts[0], 1).setFlag(parts[1], 1);
      await game.frames(30);
      assert.equal(storedFlags(game).ChamberLit ?? 0, 0, "two of three: no bomb flower yet");
      assert.deepEqual(
        own.map((id) => storedFlags(game)[id] ?? 0),
        [1, 1, 0],
        "each lit one's own flag kept",
      );
      // (left and back: the game's torches are out, the two lit ones are lit again, each by the game's fire)
      game.enterMap("Elsewhere");
      await game.frames(30);
      game.enterMap(map!);
      await game.frames(10);
      assert.deepEqual(
        parts.map((f) => game.flag(f)),
        [0, 0, 0],
        "entered: their game flags cleared, the trees tell again",
      );
      await game.frames(90);
      assert.equal(fires().length, 2, "the two lit ones lit again, the third left cold");
      // (they catch: their trees tell; no more fires)
      game.setFlag(parts[0], 1).setFlag(parts[1], 1);
      await game.frames(150);
      assert.equal(fires().length, 2, "caught: not lit again");
      game.setFlag(parts[2], 1);
      await game.frames(30);
      assert.equal(storedFlags(game).ChamberLit, 1, "all three: ChamberLit kept with the playthrough");
      assert.equal(game.flag(":ChamberLit"), 1, "the bomb flowers' Presence");
    },

  "a chest kept opened (a stopgap: the game sets no done flag in a mod's map): its opening sets the campaign's flag, which the map places it by; a chest of its own flag opened before is taken away as its map is entered":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      const line = game.logs
        .map((l) => l.text)
        .filter((t) => t.includes("chest kept opened by the campaign's flags:"))
        .join("\n");
      const all = [
        ...line.matchAll(
          /(Obj_TBox_\w+)=(Opened[0-9a-f]{8}) at ([-\d.]+),([-\d.]+),([-\d.]+) in (\S+)( \(there by its own flag\))?/g,
        ),
      ];
      assert.ok(
        all.length >= 5,
        `every chest of the maps with a done flag listed (the mine's cave chest too): ${line}`,
      );
      const at = (m: RegExpMatchArray) => ({ x: Number(m[3]), y: Number(m[4]), z: Number(m[5]) });
      // (the hideout's heart chest: Link before it; opened the game's way, its animation)
      const m = all.find((x) => x[6].includes("Hideout"))!;
      const flag = m[2];
      // (the content's flags, as the game has them: the fake game has a flag once it is set)
      game.setFlag(`:${flag}`, 0);
      game.setActor("chest", { file: "Obj_TBox_A_01", position: at(m), rotation: { yaw: 90, pitch: 0, roll: 0 } });
      game.enterMap(m[6]);
      game.setPlayer({ position: { x: at(m).x - 1.3, y: at(m).y, z: at(m).z } });
      await game.frames(30);
      assert.equal(storedFlags(game)[flag] ?? 0, 0, "not opened yet");
      game.setFaces("chest", ["Open_Front_Small", "OpenWait"]);
      assert.ok(game.playAnimation("chest", 0, "Open_Front_Small"), "the chest opens");
      await game.frames(30);
      assert.equal(storedFlags(game)[flag], 1, "its opening sets the campaign's flag");
      assert.equal(game.flag(`:${flag}`), 1, "the game's flag of it too: the map's Presence reads it");
      // (not one of its own flag: the map places it by the campaign's, nothing taken away)
      game.enterMap("Elsewhere");
      await game.frames(5);
      game.enterMap(m[6]);
      await game.frames(30);
      assert.ok(game.actors({ type: "Obj_TBox_A_01" }).length > 0, "left to the map's Presence");
      // (the mine's eye chest, there by the eye's flag: opened, left, entered again: taken away, its opened copy the map's)
      const eye = all.find((x) => x[7])!;
      game.setFlag(`:${eye[2]}`, 0);
      game.setActor("eyechest", { file: "Obj_TBox_A_01", position: at(eye) });
      game.enterMap(eye[6]);
      game.setPlayer({ position: { x: at(eye).x - 1.3, y: at(eye).y, z: at(eye).z } });
      await game.frames(30);
      game.setFaces("eyechest", ["Open_Front_Small"]);
      game.playAnimation("eyechest", 0, "Open_Front_Small");
      await game.frames(30);
      assert.equal(storedFlags(game)[eye[2]], 1, "opened");
      assert.ok(
        !game.logs.some((l) => l.text.includes(`chest ${eye[2]} in `) && l.text.includes("taken away")),
        "not taken away while Link is there",
      );
      game.enterMap("Elsewhere");
      await game.frames(5);
      game.setActor("eyechest", { file: "Obj_TBox_A_01", position: at(eye) });
      game.enterMap(eye[6]);
      await game.frames(60);
      assert.ok(
        game.logs.some((l) => l.text.includes(`chest ${eye[2]} in `) && l.text.includes("taken away")),
        "said",
      );
    },

  "the hideout's grotto: the Deku Shield's chest hangs at the roof on a hidden carrier; a seed aimed at the web clears it, one beside it does not; the chest falls to its floor and is let go there":
    async (game: FakeGame, assert) => {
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
      await game.start();
      await started(game);
      const texts = game.logs.map((l) => l.text);
      const num = (m: RegExpExecArray, i: number) => ({ x: Number(m[i]), y: Number(m[i + 1]), z: Number(m[i + 2]) });
      const w = /at ([-\d.]+),([-\d.]+),([-\d.]+) in (\S+)$/.exec(
        texts.find((t) => t.includes("maps: ShieldWebCleared set by a shot at ")) ?? "",
      );
      const f =
        /falls once ShieldWebCleared is set, from ([-\d.]+),([-\d.]+),([-\d.]+) to ([-\d.]+),([-\d.]+),([-\d.]+); ShieldChestDown/.exec(
          texts.find((t) => t.includes("falls once ShieldWebCleared")) ?? "",
        );
      assert.ok(w && f, texts.filter((t) => t.includes("Shield")).join(" | "));
      const web = num(w!, 1);
      const roof = num(f!, 1);
      const floor = num(f!, 4);
      assert.ok(
        roof.y - floor.y > 2 && Math.hypot(roof.x - floor.x, roof.z - floor.z) < 0.01,
        "its mark straight over its place",
      );
      // (the game places the chest on its floor; the map loaded, it is hung up: the rock made over the mark, the chest bound to it)
      game.setFlag(":ShieldWebCleared", 0);
      game.setActor("chest", { file: "Obj_TBox_A_01", position: floor });
      game.enterMap(w![4]);
      game.setHeld("Item_DekuSeed", 10);
      // (the fake lists the chest at a frame's poll, after the load: hung up by the next pass)
      for (let i = 0; i < 30 && !game.spawned.live.length; i++) await game.frames(10);
      const rock = game.spawned.live.find((x) => x.type === "Obj_LiftRock_A_01");
      assert.ok(
        rock && Math.abs(rock.position.y - (roof.y + 0.6)) < 0.01,
        `the carrier made over the mark: ${JSON.stringify(game.spawned)}`,
      );
      const bound = game.attached.live.find((x) => x.child === "chest");
      assert.ok(
        bound && bound.parent === rock!.testKey && bound.bone === "Root" && bound.mode === "position",
        `the chest bound to it: ${JSON.stringify(game.attached)}`,
      );
      // (Link on the floor 3 m off, aiming up at the web's middle, laid flat: its feet's side to the north, its middle south of them)
      const eye = { x: floor.x - 3, y: floor.y + 1.6, z: floor.z };
      const shoot = async (key: string, target: { x: number; y: number; z: number }, held: number): Promise<void> => {
        game.camera.set({ position: eye, target });
        game.setActor(key, { file: "Shootable_DekuSeed", position: eye });
        await game.frames(3);
        game.setHeld("Item_DekuSeed", held);
        await game.frames(2);
        game.removeActor(key);
        await game.frames(5);
      };
      await shoot("seed1", { x: web.x + 4, y: web.y, z: web.z }, 9);
      assert.equal(storedFlags(game).ShieldWebCleared ?? 0, 0, "aimed 4 m beside it: the web stays");
      const held = game.actorWrites.filter((x) => x.key === rock!.testKey && x.position).map((x) => x.position!.y);
      assert.ok(
        held.length > 5 && held.every((y) => Math.abs(y - (roof.y + 0.6)) < 0.01),
        "the web there: the carrier held at the mark",
      );
      await shoot("seed2", { x: roof.x, y: web.y, z: roof.z }, 8);
      assert.equal(storedFlags(game).ShieldWebCleared, 1, "aimed at its middle: cleared, kept with the playthrough");
      assert.equal(game.flag(":ShieldWebCleared"), 1, "and the web's Presence");
      // (the fall: the carrier down under gravity, faster and faster; down, the chest let go and the carrier taken away)
      const from = game.actorWrites.length;
      await game.frames(120);
      const ys = game.actorWrites
        .slice(from)
        .filter((x) => x.key === rock!.testKey && x.position)
        .map((x) => x.position!.y - 0.6);
      assert.ok(ys.length > 10, `moved each frame: ${ys.length}`);
      assert.ok(
        ys.every((y, i) => i === 0 || y <= ys[i - 1] + 1e-9),
        "only down",
      );
      assert.ok(ys[1] - ys[2] < ys[ys.length - 3] - ys[ys.length - 2], "faster as it falls");
      assert.ok(
        Math.abs(ys[ys.length - 1] - floor.y) < 0.2,
        `near its floor at the last frame carried: ${ys[ys.length - 1]}`,
      );
      assert.ok(
        game.attached.ended.some((x) => x.child === "chest") && !game.attached.live.some((x) => x.child === "chest"),
        "the chest let go",
      );
      assert.ok(!game.spawned.live.some((x) => x.type === "Obj_LiftRock_A_01"), "the carrier taken away");
      assert.equal(storedFlags(game).ShieldChestDown, 1, "down: kept with the playthrough");
      // (a later visit: the chest on its floor as the game places it, nothing hung up)
      game.removeActor("chest");
      game.setActor("chest2", { file: "Obj_TBox_A_01", position: floor });
      game.enterMap(w![4]);
      await game.frames(20);
      assert.ok(!game.spawned.live.some((x) => x.type === "Obj_LiftRock_A_01"), "no carrier once down");
    },

  "arriving in the hideout by a load (as a teleport does), the Deku Shield's chest is hung up as the screen goes: not said to stay on its floor":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      const texts = game.logs.map((l) => l.text);
      const f =
        /([^ ]+) falls once ShieldWebCleared is set, from ([-\d.]+),([-\d.]+),([-\d.]+) to ([-\d.]+),([-\d.]+),([-\d.]+); ShieldChestDown/.exec(
          texts.find((t) => t.includes("falls once ShieldWebCleared")) ?? "",
        );
      const w = /in (\S+)$/.exec(texts.find((t) => t.includes("maps: ShieldWebCleared set by a shot at ")) ?? "");
      assert.ok(f && w, texts.filter((t) => t.includes("Shield")).join(" | "));
      const floor = { x: Number(f![5]), y: Number(f![6]), z: Number(f![7]) };
      game.setFlag(":ShieldWebCleared", 0);
      // (the real game's order at a teleport's arrival: the map's load ends (mapLoaded) while the game is not in play
      // yet, its loading screen up; the game's chest listed then, but nothing made or bound outside play (the game run's
      // log: the attachment refused, "not in play"). Here: the load's end told with Link not there yet (the fake game's
      // state then is not "play", and it makes no spawn), then Link in the map, in play)
      game.setState({ mode: "loading" });
      await game.frames(2);
      game.setActor("chest", { file: "Obj_TBox_A_01", position: floor });
      game.setState({ map: w![1], mode: "loading" });
      await game.frames(10);
      game.setState({ mode: "play" });
      await game.frames(30);
      const before = game.logs.length;
      // (the load's end: in play)
      game.enterMap(w![1]);
      // (in play: the carrier made (a spawn is made up to a second after its ask) and the chest bound to it at once,
      // not a pass later)
      let n = 0;
      for (; n < 180 && !game.attached.live.some((x) => x.child === "chest"); n++) await game.frames(1);
      const said = game.logs.map((l) => l.text);
      assert.deepEqual(
        said.filter((l) => l.includes("not hung up")),
        [],
        `never said to stay on its floor: ${said.filter((l) => / Obj_TBox_A_01|actors\.attach/.test(l)).join(" | ")}`,
      );
      assert.ok(
        game.attached.live.some((x) => x.child === "chest"),
        `bound to its carrier once in play: ${JSON.stringify(game.attached)} | ${said.slice(before).join(" | ")}`,
      );
      assert.ok(n <= 2 * 60 + 5, `as soon as its carrier is made: ${n} frames`);
    },

  "a placement's up axis: turned by its rotate (X, then Y, then Z); a fall's place by the second": (
    _game: FakeGame,
    assert,
  ) => {
    assert.deepEqual(upOf(undefined), [0, 1, 0]);
    // (a layout's rotate: radians, as map.ts reads the empty's degrees)
    const q = Math.PI / 2;
    assert.deepEqual(
      upOf([q, 0, 0]).map((v) => Math.round(v * 1e6) / 1e6),
      [0, 0, 1],
      "laid flat: its up to the south",
    );
    assert.deepEqual(
      upOf([q, q, 0]).map((v) => Math.round(v * 1e6) / 1e6),
      [1, 0, 0],
      "then turned a quarter",
    );
    const f = { roof: [0, 10, 0] as const, floor: [0, 5.1, 0] as const };
    assert.deepEqual(fallAt(f, 0), { at: [0, 10, 0], down: false });
    assert.ok(Math.abs(fallAt(f, 0.5).at[1] - (10 - GRAVITY / 8)) < 1e-9, "g t² / 2 down");
    assert.deepEqual(fallAt(f, 1), { at: [0, 5.1, 0], down: true }, "4.9 m by a second: on its floor");
  },

  "a map file says where and why it is broken": (_game: FakeGame, assert) => {
    assert.equal(readMapFile("m.json", emberfall as Json).base, "SageRoom");
    assert.equal(
      broken(() => readMapFile("m.json", { ...(emberfall as object), id: "Bad Id" } as Json)),
      'm.json at id: "Bad Id" is not of the form ^[a-z][a-z0-9]*(-[a-z0-9]+)*$',
    );
    // (a map drawn by the game as its own models whatever the setting: map.json's gameLook, true or false only)
    assert.equal(readMapFile("m.json", { ...(emberfall as object), gameLook: true } as Json).gameLook, true);
    assert.equal(readMapFile("m.json", emberfall as Json).gameLook, undefined);
    assert.ok(
      broken(() => readMapFile("m.json", { ...(emberfall as object), gameLook: "yes" } as Json)).includes("gameLook"),
    );
    assert.equal(
      broken(() => layoutOf("s.glb", [])),
      "s.glb: has no arrival point (an empty with the custom property start)",
    );
    const both = {
      name: "Odd",
      position: [0, 0, 0],
      rotate: [0, 0, 0],
      turn: 0,
      facing: 0,
      scale: [1, 1, 1],
      extras: { actor: "Obj_Pot_A_01", wall: 1 },
      bounds: null,
    } as const;
    assert.equal(
      broken(() => layoutOf("s.glb", [both])),
      "s.glb at Odd: is both actor and wall: one kind an object",
    );
    assert.equal(gameId("ember-mine"), "EmberMine");
  },
  "joined maps are one map of the game, side by side, their seams on each other": (_game: FakeGame, assert) => {
    const box = (position: [number, number, number], size: [number, number, number]) => ({ position, size, turn: 0 });
    const layout = (joins: Layout["joins"], starts: string[], solids: Layout["solids"]): Layout => ({
      starts: starts.map((name) => ({ name, position: [0, 0, 0], turn: 0 })),
      actors: [],
      solids,
      waters: [],
      turfs: [],
      navAreas: [],
      exits: [],
      joins,
      groups: [],
      looks: [],
      pieces: [],
    });
    const data = (id: string, joins: string[]) => ({
      ...readMapFile(`${id}.json`, { ...(emberfall as object), id, joins } as Json),
    });
    const village = {
      data: data("village", ["mine"]),
      layout: layout([{ ...box([0, 3, -30], [12, 6, 1]), to: "mine" }], ["Gate"], [box([0, -0.25, 0], [60, 0.5, 60])]),
    };
    const mine = {
      data: data("mine", ["village"]),
      layout: layout(
        [{ ...box([0, 3, 25], [12, 6, 1]), to: "village" }],
        ["FromVillage"],
        [box([0, -0.25, 0], [50, 0.5, 50])],
      ),
    };
    const hall = { data: data("hall", []), layout: layout([], ["Door"], [box([0, -0.25, 0], [36, 0.5, 36])]) };
    const places = placesOf([hall, mine, village], "village");
    assert.equal(
      JSON.stringify(places.get("mine")),
      JSON.stringify({ game: "Village", offset: [0, 0, -55], turn: 0, members: ["village", "mine"] }),
      "the mine's seam on the village's",
    );
    assert.equal(JSON.stringify(places.get("village")?.offset), "[0,0,0]", "laid out from the village");
    assert.equal(places.get("hall")?.game, "Hall", "a map joined to none is its own");
    // (a seam is the attach point: a mine whose seam faces east, at its east edge, is turned a quarter so its seam lies
    // on the village's north one, its ground beyond it)
    const east = {
      data: data("mine", ["village"]),
      layout: layout(
        [{ ...box([25, 3, 0], [12, 6, 1]), turn: 90, to: "village" }],
        ["FromVillage"],
        [box([0, -0.25, 0], [50, 0.5, 50])],
      ),
    };
    const turnedPlaces = placesOf([east, village], "village");
    const t = turnedPlaces.get("mine")!;
    assert.equal(t.turn, -90, "turned a quarter");
    assert.ok(
      Math.abs(t.offset[0]) < 1e-9 && Math.abs(t.offset[2] + 55) < 1e-9,
      `its middle 55 m beyond: ${JSON.stringify(t.offset)}`,
    );
    setPlaces(turnedPlaces);
    const seam = placed("mine", [25, 0, 0]);
    assert.ok(Math.abs(seam[0]) < 1e-9 && Math.abs(seam[2] + 30) < 1e-9, `its seam on the village's: ${seam}`);
    const corner = placed("mine", [0, 0, -20]);
    assert.ok(
      Math.abs(corner[0] - 20) < 1e-9 && Math.abs(corner[2] + 55) < 1e-9,
      `its east now north (toward the village), its -z side east: ${corner}`,
    );
    assert.equal(movedBox("mine", box([0, 0, 0], [1, 1, 1])).turn, -90, "its boxes turned with it");
    setPlaces(new Map());
    const narrow = {
      ...east,
      layout: layout(
        [{ ...box([25, 3, 0], [6, 6, 1]), turn: 90, to: "village" }],
        ["FromVillage"],
        [box([0, -0.25, 0], [50, 0.5, 50])],
      ),
    };
    assert.ok(
      /12\.00 m wide and mine's back 6\.00 m/.test(broken(() => placesOf([narrow, village], "village"))),
      broken(() => placesOf([narrow, village], "village")),
    );
    // (which map Link is in, by where he stands: as the runtime has the places set)
    setPlaces(places);
    assert.equal(memberAt([village, mine], { x: 0, z: 10 }), "village");
    assert.equal(memberAt([village, mine], { x: 0, z: -60 }), "mine");
    assert.equal(memberAt([village, mine], { x: 0, z: -200 }), null);
    // (the same, from the maps as the maps submod hands them over (its export laid): plain values, through a JSON trip
    // as a call between mods takes them, set as another mod's places)
    const laid = JSON.parse(JSON.stringify(laidOf([hall, mine, village] as unknown as CampaignMap[])));
    setPlaces(new Map());
    setPlaces(new Map(laid.places));
    assert.equal(
      JSON.stringify(placesOf([hall, mine, village], "village").get("mine")),
      JSON.stringify(new Map(laid.places).get("mine")),
      "the places handed over",
    );
    const village_ = gameName("village");
    assert.equal(
      whereLaid(laid, village_, { x: 0, z: 10 }),
      "village",
      "Link in the village, from the maps handed over",
    );
    assert.equal(whereLaid(laid, village_, { x: 0, z: -60 }), "mine", "and in the mine");
    assert.equal(whereLaid(laid, village_, { x: 0, z: -200 }), "village", "nowhere on a ground: the group's first");
    assert.equal(whereLaid(laid, village_, null), "village", "not known: the group's first");
    assert.equal(whereLaid(laid, gameName("hall"), { x: 0, z: 0 }), "hall", "a map of its own");
    assert.equal(whereLaid(laid, "KakarikoVillage", { x: 0, z: 0 }), undefined, "a map of the game's");
    setPlaces(new Map());
    const twice = { ...mine, layout: layout(mine.layout.joins, ["Gate"], mine.layout.solids) };
    assert.equal(
      broken(() => placesOf([village, twice])),
      "data/maps: mine and village are one map of the game (joined), and both have an arrival named Gate",
    );
    const noSeam = { ...mine, layout: layout([], ["FromVillage"], mine.layout.solids) };
    assert.equal(
      broken(() => placesOf([village, noSeam])),
      "data/maps: mine and village are joined, but mine has no seam box to village (an object with the custom property join)",
    );
  },
  "the looks of joined maps are drawn together while Link is in them, each at its place": async (
    game: FakeGame,
    assert,
  ) => {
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
    await game.start();
    await started(game);
    // (each map's place, once: its look and its pieces' files are drawn there)
    const looks = () =>
      [
        ...new Set(
          game.gfx.world.shapes
            .filter((s) => s.kind === "model" && s.maxDistance >= 2000)
            .map((s) => [s.a.x, s.a.y, s.a.z].join(",")),
        ),
      ].sort();
    game.enterMap(gameName("emberfall"));
    await game.frames(30);
    // (the looks are the game's models (the default): the world layer draws the mine's pieces, beyond Emberfall's seam)
    assert.equal(
      JSON.stringify(looks()),
      JSON.stringify([`0,${LIFT},-55`]),
      "the mine's pieces, beyond Emberfall's seam",
    );
    game.enterMap("test-field");
    await game.frames(30);
    assert.equal(looks().length, 0, "let go in a map of the game's");
    game.enterMap(gameName("cinder-hall"));
    await game.frames(30);
    // (the Cinder Hall opts out ("gameLook": false: its walls near black at noon in the game's models, 2026-12-11))
    assert.equal(
      JSON.stringify(looks()),
      JSON.stringify([`0,${LIFT},0`]),
      "the Cinder Hall's alone, by the world layer",
    );
  },

  "a map's light: its keys read by their hour, mixed between two round the clock, one key at every hour": (
    _game: FakeGame,
    assert,
  ) => {
    const at = new At("data/maps/x/map.json").field("light");
    const keys = readLight(
      [
        {
          hour: 18,
          elevation: 10,
          azimuth: 170,
          color: "#000000",
          strength: 0,
          ambient: "#204060",
          ambientStrength: 0.2,
        },
        {
          hour: 6,
          elevation: 30,
          azimuth: -170,
          color: "#FFFFFF",
          strength: 1,
          ambient: "#ffffff",
          ambientStrength: 0.6,
        },
      ],
      at,
    );
    assert.equal(keys.map((k) => k.hour).join(","), "6,18", "by their hour");
    assert.equal(
      JSON.stringify(lightAt(keys, 6)),
      JSON.stringify({
        elevation: 30,
        azimuth: -170,
        color: "#ffffff",
        strength: 1,
        ambient: "#ffffff",
        ambientStrength: 0.6,
      }),
      "at a key's hour, the key",
    );
    const noon = lightAt(keys, 12);
    assert.equal(
      [noon.elevation, noon.color, noon.strength, noon.ambientStrength].join(" "),
      "20 #808080 0.5 0.4",
      "halfway: half of each",
    );
    assert.equal(Math.abs(noon.azimuth), 180, "the azimuth turned the short way (-170 to 170 through 180)");
    assert.equal(lightAt(keys, 0).strength, 0.5, "round the clock: 18 runs into 6");
    assert.equal(lightAt(keys, 24 + 6).color, "#ffffff", "an hour past 24 taken round");
    const torch = readLight([{ color: "#ffb070", strength: 0.45 }], at);
    assert.equal(
      JSON.stringify(lightAt(torch, 3)),
      JSON.stringify(lightAt(torch, 15)),
      "one key: the same at every hour",
    );
    assert.equal(lightAt(torch, 9).elevation, DEFAULT_LIGHT.elevation, "a field left out: the default's");
    assert.equal(
      broken(() => readLight([{ hour: 6 }, { hour: 6 }], at)),
      "data/maps/x/map.json at light: two keys at the hour 6",
    );
    assert.ok(/color/.test(broken(() => readLight([{ color: "orange" }], at))), "a colour #rrggbb");
    assert.ok(/strength/.test(broken(() => readLight([{ strength: 5 }], at))), "a strength 0 to 4");
  },

  "a map's Blender lights: its Sun's keys and its lamps read from the scene, the lamps lit by their flag, the nearest eight":
    (_game: FakeGame, assert) => {
      const nodes = [
        { name: "Gate", translation: [0, 0, 0], extras: { start: "Gate" } },
        {
          name: "Sun",
          extras: {
            sun: [
              {
                hour: 12,
                elevation: 70,
                azimuth: 30,
                color: "#fff4e0",
                strength: 0.6,
                ambient: "#d0dcff",
                ambientStrength: 0.4,
              },
              { hour: 0, elevation: -20, strength: 0.05 },
            ],
          },
        },
        { name: "ForgeFire", translation: [8, 1, -2], extras: { lamp: { color: "#ff9040", strength: 3, range: 9 } } },
        {
          name: "SwitchTorch",
          translation: [2, 1.5, 4],
          extras: { lamp: { color: "#ffb070", strength: 2, range: 6 }, presence: "MineFire" },
        },
      ];
      const l = layoutOf("lit", sceneNodes({ nodes }));
      assert.deepEqual(
        l.sun!.map((k) => k.hour),
        [0, 12],
        "the Sun's keys by their hour",
      );
      assert.equal(l.sun![1].color, "#fff4e0");
      assert.deepEqual(
        l.lamps!.map((x) => [x.name, x.position, x.presence ?? null]),
        [
          ["ForgeFire", [8, 1, -2], null],
          ["SwitchTorch", [2, 1.5, 4], { flag: "MineFire" }],
        ],
      );
      assert.deepEqual(
        mapFlags([{ data: { id: "lit" } as unknown as CampaignMap["data"], layout: l }]),
        ["MineFire"],
        "a lamp's flag is one of the maps'",
      );
      const all = l.lamps!.map((lamp) => ({ lamp, at: lamp.position }));
      const off = lampsNear(all, { x: 0, y: 0, z: 0 }, (x) => !x.presence);
      assert.deepEqual(
        off.map((x) => x.color),
        ["#ff9040"],
        "the torch unlit while its flag is unset",
      );
      const on = lampsNear(all, { x: 0, y: 0, z: 0 }, () => true);
      assert.deepEqual(
        on.map((x) => x.color),
        ["#ffb070", "#ff9040"],
        "both, the nearest first",
      );
      assert.deepEqual(on[0], { at: { x: 2, y: 1.5, z: 4 }, color: "#ffb070", strength: 2, range: 6 });
      const many = Array.from({ length: 12 }, (_, k) => ({ lamp: l.lamps![0], at: [k, 0, 0] as const }));
      assert.equal(lampsNear(many, { x: 11, y: 0, z: 0 }, () => true).length, LAMPS, "eight at most");
      assert.equal(lampsNear(many, { x: 11, y: 0, z: 0 }, () => true)[0].at.x, 11, "the nearest kept");
      // (a lantern's hours: lit at dusk, out in the morning, across midnight)
      const lantern = layoutOf(
        "lit",
        sceneNodes({
          nodes: [nodes[0], { name: "Lantern", translation: [0, 2, 0], extras: { lamp: { hours: [18, 6] } } }],
        }),
      ).lamps![0];
      assert.deepEqual(lantern.hours, [18, 6]);
      assert.deepEqual(
        [0, 5.9, 6, 9, 17.9, 18, 23].map((h) => litAt(lantern, h)),
        [true, true, false, false, false, true, true],
        "18:00 to 6:00",
      );
      assert.ok(litAt(l.lamps![0], 12) && litAt(l.lamps![0], 0), "no hours: at every hour");
      assert.ok(within([9, 17], 12) && !within([9, 17], 17), "a day's hours, not across midnight");
      for (const [extras, why] of [
        [{ sun: [] }, /at least 1/],
        [{ lamp: { strength: 99 } }, /at most 16/],
        [{ lamp: { color: "red" } }, /not of the form/],
        [{ lamp: { hours: [6, 6] } }, /two different hours/],
        [{ lamp: { hours: [18] } }, /at least 2/],
      ] as const) {
        const bad = [nodes[0], { name: "Odd", extras }];
        assert.ok(
          why.test(broken(() => layoutOf("s.glb", sceneNodes({ nodes: bad })))),
          `${JSON.stringify(extras)}: ${broken(() => layoutOf("s.glb", sceneNodes({ nodes: bad })))}`,
        );
      }
    },

  "the campaign's meshes lit by their map's light at the game's hour, the default outside; its lanterns at night only":
    async (game: FakeGame, assert) => {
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
      await game.start();
      await started(game);
      const lights = () => [
        ...new Set(
          game.gfx.world
            .items()
            .filter((i) => i.kind === "model" && i.light)
            .map((i) => JSON.stringify(i.light)),
        ),
      ];
      const lit = () =>
        JSON.parse(lights()[0] ?? "null") as {
          toward: { y: number };
          color: { x: number; z: number };
          ambient: { x: number; z: number };
        } | null;
      // (the lamps the looks are lit by: their ranges, so each is told)
      const lamps = () =>
        (
          (
            game.gfx.world.items().find((i) => i.kind === "model" && i.light) as
              | { lamps?: { range: number }[] }
              | undefined
          )?.lamps ?? []
        )
          .map((l) => l.range)
          .sort((a, b) => a - b);
      // (a playthrough under way: one not begun yet is a new game, whose first load the start submod holds to set its
      // clock to the start's hour, 9, before Emberfall shows)
      (game.mod(FLAGS) as AddedFakeMod).seedStorage("save", { flags: { "start.begun": 1 } }, { slot: 0 });
      game.loadSlot(0);
      game.enterMap(gameName("emberfall"), { timeOfDay: 12 });
      await game.frames(60);
      assert.equal(lights().length, 1, "every look and piece by one light");
      const noon = lit()!;
      assert.ok(
        Math.abs(noon.toward.y - Math.sin((70 * Math.PI) / 180)) < 1e-3,
        `noon: the sun 70 degrees up (${noon.toward.y})`,
      );
      assert.ok(noon.color.x > 0.6 && noon.ambient.x > 0.3, `noon: bright (${JSON.stringify(noon)})`);
      // (the lamps of Emberfall and of the Ember Mine it joins: the mine's cart ore (4) and lava pool (10) too)
      assert.deepEqual(
        lamps(),
        [4, 7, 8, 10],
        "noon: the fires only (the fire ring, the hearth, the mine's ore and lava), the lanterns out",
      );
      game.enterMap(gameName("emberfall"), { timeOfDay: 0 });
      await game.frames(60);
      const night = lit()!;
      assert.ok(
        night.color.x < 0.1 && night.ambient.x < 0.06 && night.ambient.z > night.ambient.x,
        `midnight: dim and blue (${JSON.stringify(night)})`,
      );
      const late = lamps();
      assert.equal(
        late.length,
        LAMPS,
        `midnight: the lanterns lit too, the nearest eight of the nine (${JSON.stringify(late)})`,
      );
      assert.equal(late.filter((r) => r === 5).length, 2, "the forge's two lanterns (hours 18 to 6)");
      assert.ok(
        late.filter((r) => r === 7).length >= 3,
        `the gate's and the well's lanterns besides the fire ring (${JSON.stringify(late)})`,
      );
      game.enterMap(gameName("cinder-hall"), { timeOfDay: 0 });
      await game.frames(60);
      const hall = lit()!;
      assert.ok(
        hall.color.x > hall.color.z * 2,
        `the Cinder Hall (its look the world layer's): its torches' warm light at midnight too (${JSON.stringify(hall)})`,
      );
    },

  "the debug page's Maps: each map's teleports and objects, each with Go, said when not taken": async (
    game: FakeGame,
    assert,
  ) => {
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
    await game.start();
    await started(game);
    game.loadSlot(0);
    game.enterMap(gameName("emberfall"));
    await game.frames(30);
    await ownPage(game);
    const texts = game.ui.findAll({ kind: "Text" }).map((t) => String(t.text));
    for (const id of ["emberfall", "ember-mine", "cinder-hall"])
      assert.ok(
        texts.some((t) => t.startsWith(`${id}: `)),
        `${id}'s section`,
      );
    assert.ok(
      texts.includes("emberfall: Emberfall (Link is here)"),
      texts.filter((t) => /emberfall/.test(t)).join(" | "),
    );
    // (the campaign's start arrives at Emberfall's Gate)
    assert.equal(game.ui.findAll({ kind: "Pressable", label: "Teleport: Gate" }).length, 1, "a teleport a start");
    // (a teleport the game turns down is said, and faults nothing: the fake game lists no campaign map as a destination)
    game.ui.activate(game.ui.find({ kind: "Pressable", label: "Teleport: Gate" }));
    await game.frames(3);
    assert.ok(
      game.ui.findAll({ kind: "Text" }).some((t) => /^Teleport to emberfall, Gate: not taken/.test(String(t.text))),
      "said",
    );
    // (Emberfall's first object, by its name and where it stands: the first row after its section's title)
    const row = texts.indexOf("Object", texts.indexOf("emberfall: Emberfall (Link is here)"));
    assert.ok(row >= 0 && texts[row + 3], `Emberfall places objects: ${texts.slice(0, 12).join(" | ")}`);
    const at = texts[row + 4].split(", ").map(Number) as [number, number, number];
    assert.ok(Number.isFinite(at[0] + at[1] + at[2]), `where it stands: ${texts[row + 4]}`);
    // (Go: Link put a step in front of it. The fake game gives Link no character controller, so it takes no move of
    // his: the page says so, and nothing faults. In the game: Link moved there)
    game.ui.activate(game.ui.findAll({ kind: "Pressable", label: "Go emberfall 1" })[0]);
    await game.frames(5);
    assert.ok(
      game.ui
        .findAll({ kind: "Text" })
        .some(
          (t) =>
            String(t.text) ===
            `Go to ${texts[row + 3]} in emberfall: not taken (an event, a load, another map change?)`,
        ),
      "said",
    );
    assert.equal(game.faults.length, 0, JSON.stringify(game.faults));
  },
  "the day at the player's speed: the game's own going on, times the speed, set every half second; stood still, jumped and midnight the game's":
    (_game: FakeGame, assert) => {
      // (the game's pace: a 12-minute day, 2 minutes of the hour a second; 60 frames a second)
      const PACE = 24 / 720;
      const run = (speed: number, seconds: number, from = 9, pace = PACE): number => {
        const d = newDrive();
        let h = from;
        for (let f = 0; f < seconds * 60; f++) {
          const to = tick(d, h, true, 1 / 60, speed);
          if (to !== null) {
            h = to;
            d.set = to;
          }
          h = (h + pace / 60) % 24;
        }
        return hoursBetween(from, h);
      };
      for (const k of [0.5, 1, 2, 4]) {
        const went = run(k, 60);
        assert.ok(
          Math.abs(went - k * PACE * 60) < 0.01,
          `${k}x: a minute of play is ${k * 2} hours of the day: ${went.toFixed(3)}`,
        );
      }
      assert.equal(run(4, 60, 9, 0), 0, "a clock standing still stands still at any speed");
      // (a jump of the game's own (a sleep to the morning): taken as it is, not multiplied)
      const d = newDrive();
      tick(d, 20, true, 1 / 60, 4);
      assert.equal(tick(d, 6, true, 1 / 60, 4), null, "a jump: nothing set");
      assert.equal(d.own, 0, "a jump not counted");
      // (out of play: nothing counted, nothing set)
      tick(d, 6.1, false, 1 / 60, 4);
      assert.equal(d.last, null, "out of play forgotten");
      // (midnight: going on, stopped a second short; going back, at it)
      const late = newDrive();
      let to: number | null = null;
      for (let f = 0; f < 4 * EVERY * 60 && to === null; f++)
        to = tick(late, (23.95 + (f * PACE) / 60) % 24, true, 1 / 60, 4);
      assert.ok(to !== null && to < 24 && to > 23.999, `never over midnight: stopped a second short: ${to}`);
      const early = newDrive();
      to = null;
      for (let f = 0; f < 4 * EVERY * 60 && to === null; f++)
        to = tick(early, (23.99 + (f * PACE) / 60) % 24, true, 1 / 60, 0.5);
      assert.equal(to, 0, "never back over midnight: at it");
      assert.equal(speedOf(3), 4, "the fourth choice: 4x");
      assert.equal(speedOf(9), 1, "an unknown choice: the game's own pace");
    },
}) satisfies Tests;
