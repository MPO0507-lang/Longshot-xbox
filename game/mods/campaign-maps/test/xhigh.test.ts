// What the extra-high code review of 2026-12-11 found (PR "Mapmaking toolbox: Maps"), each kept by a test. These run
// alone, out of Flame of Hope, over small campaigns of their own (test/fixture-*): what they check is the mod's, not
// the campaign's.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { sceneNodes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/glb.js";
import { layoutOf, readMapFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { mapGameName as gameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { lookId } from "../src/game-look.ts";
import type { CampaignMap } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/read.js";
import { startMaps } from "../src/runtime.ts";
import { struckBy, strikables } from "../src/struck.ts";
import emberfall from "./model/emberfall.json" with { type: "json" };

/** The tested mod's entry done starting: its "maps: started" line said, within 4 s. */
async function started(game: FakeGame): Promise<string[]> {
  for (let n = 0; n < 240 && !game.logs.some((l) => /^maps: started$/.test(l.text)); n++) await game.frames(1);
  return game.logs.map((l) => l.text);
}

/** The voices of a file playing now (the fake game names a voice by its sound's path). */
const playing = (game: FakeGame, file: string) => game.audio.voices.filter((v) => (v.sound ?? "").endsWith(file));

export default {
  "a map's music left behind fades out in about FADE_OUT (1.2 s), not exponentially over five or six": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture-sound");
    await game.start();
    const logs = await started(game);
    assert.ok(logs.includes("maps: started"), logs.join(" | "));
    game.enterMap(gameName("hall"));
    // (faded in over FADE_IN, 2 s)
    await game.frames(180);
    const v = playing(game, "music.ogg");
    assert.equal(v.length, 1, `the hall's music plays: ${JSON.stringify(game.audio.voices)}`);
    assert.ok(Math.abs(v[0].volume - 0.55) < 0.01, `at its volume: ${v[0].volume}`);
    game.enterMap("Elsewhere");
    // (1.2 s of fade and a few frames: gone. Recomputed from the level each frame, it was still at about a quarter)
    await game.frames(80);
    assert.deepEqual(
      playing(game, "music.ogg").map((x) => x.volume),
      [],
      "stopped once faded out",
    );
  },

  "a look that cannot be drawn is said, and the loading screen is let go all the same": async (
    game: FakeGame,
    assert,
  ) => {
    // (a build without world models: gfx.world.model throws, as a LimitError would; the look was read)
    game.removeFeature("gfx.world.model");
    game.addMod("test/fixture-sound");
    await game.start();
    const logs0 = await started(game);
    assert.ok(logs0.includes("maps: started"), logs0.join(" | "));
    game.setState({ mode: "loading" });
    await game.frames(2);
    game.enterMap(gameName("hall"));
    await game.frames(30);
    const logs = game.logs.map((l) => l.text);
    assert.ok(
      logs.some((l) => /^maps: hall: its look not drawn: .*gfx\.world\.model/.test(l)),
      logs.join(" | "),
    );
    assert.ok(
      logs.some(
        (l) => l.startsWith(`maps: ${gameName("hall")}: look and pieces drawn `) && l.endsWith("its screen let go"),
      ),
      logs.join(" | "),
    );
    assert.deepEqual(
      game.faults.map((f) => f.message),
      [],
      "no rejection left unhandled",
    );
  },

  "Time speed on a Longshot without game.setTime: said once, the day at the game's pace, no fault": async (
    game: FakeGame,
    assert,
  ) => {
    game.removeFeature("game.setTime");
    game.addMod("test/fixture-sound");
    await game.start();
    await started(game);
    game.setSetting("time_speed", 3);
    game.enterMap(gameName("hall"), { timeOfDay: 10 });
    const sets = await clockRuns(game);
    assert.deepEqual(
      game.faults.map((f) => f.message),
      [],
      "no NotAvailableError fault",
    );
    assert.ok(!game.stopped, "still running");
    assert.equal(sets, 0, "the game's own pace");
    const said = game.logs.map((l) => l.text).filter((l) => /game\.setTime/.test(l));
    assert.equal(said.length, 1, said.join(" | "));
  },

  "played with no campaign, Time speed changes nothing: the game's own day goes at its own pace": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    await started(game);
    assert.ok(game.logs.some((l) => l.text === "no campaign: this mod has no data to read, and does nothing"));
    game.setSetting("time_speed", 3);
    game.enterMap("KakarikoVillage", { timeOfDay: 10 });
    assert.equal(await clockRuns(game), 0, "the game's own pace, not 4x");
    assert.deepEqual(
      game.logs.map((l) => l.text).filter((l) => /the day at/.test(l)),
      [],
      "no clock said",
    );
  },

  "an export that moves Link, plays or draws needs that permission of its caller; the reads answer any mod": async (
    game: FakeGame,
    assert,
  ) => {
    // (mods-together.md, "Who is calling, and guarded exports": a system mod's export runs with its own permissions)
    game.addMod("test/fixture-sound");
    const caller = game.addMod("test/fixture-caller");
    await game.start();
    await started(game);
    for (let n = 0; n < 240 && caller.logs.filter((l) => l.text.startsWith("caller: ")).length < 5; n++)
      await game.frames(1);
    assert.deepEqual(
      caller.logs.map((l) => l.text).filter((l) => l.startsWith("caller: ")),
      [
        "caller: goTo: PermissionError",
        "caller: music: PermissionError",
        "caller: room: PermissionError",
        "caller: rooms: answered object",
        "caller: laid: answered object",
      ],
    );
  },

  "two maps whose ids share their first 15 letters (embers-mines-deep-a and -b) each get looks of their own: the campaign's maps are made":
    async (game: FakeGame, assert) => {
      game.addMod("test/fixture-looks");
      await game.start();
      const logs = await started(game);
      assert.equal(game.content?.error ?? null, null, `the content stage: ${game.content?.error}`);
      assert.ok(logs.includes("maps: 3 maps read, 3 made; 0 pickups, 0 shelves laid"), logs.join(" | "));
      const looks = (game.content!.plan as { decls: { kind: string; def: { id?: string } }[] }).decls
        .filter((d) => d.kind === "actor" && /^Look/.test(d.def.id ?? ""))
        .map((d) => d.def.id!);
      assert.ok(looks.length > 0, "a look drawn by the game");
      assert.equal(new Set(looks).size, looks.length, `each its own id: ${JSON.stringify(looks)}`);
      assert.ok(
        looks.every((id) => /^[A-Za-z0-9]{1,24}$/.test(id)),
        `letters and digits, at most 24: ${JSON.stringify(looks)}`,
      );
    },

  "a map is drawn by the game unless its map.json says gameLook false: then by Longshot's world layer": async (
    game: FakeGame,
    assert,
  ) => {
    game.addMod("test/fixture-looks");
    await game.start();
    await started(game);
    assert.equal(game.content?.error ?? null, null, `the content stage: ${game.content?.error}`);
    const looks = (game.content!.plan as { decls: { kind: string; def: { id?: string } }[] }).decls
      .filter((d) => d.kind === "actor" && /^Look/.test(d.def.id ?? ""))
      .map((d) => d.def.id!);
    // (embers-mines-deep-a says nothing: the default; -b says true; the hall false)
    assert.deepEqual(
      looks.sort(),
      [lookId("embers-mines-deep-a", 0), lookId("embers-mines-deep-b", 0)].sort(),
      "the game's models for the two that do not opt out",
    );
    const worldLooks = () => game.gfx.world.shapes.filter((x) => x.kind === "model" && x.maxDistance >= 2000).length;
    game.enterMap(gameName("embers-mines-deep-a"));
    await game.frames(30);
    assert.equal(worldLooks(), 0, "the default map's look.glb is not drawn again by the world layer");
    game.enterMap(gameName("hall"));
    await game.frames(30);
    assert.equal(worldLooks(), 1, "the hall's look.glb drawn by the world layer");
  },

  "goTo asked while an event plays: no false answer, then the travel taken all the same": async (
    game: FakeGame,
    assert,
  ) => {
    // (no campaign: the mod's own runtime reads none; this one runs a made-up map with the game's travel stood in for,
    // refusing while "an event is playing" as the game's does)
    await game.start();
    await started(game);
    const lane: CampaignMap = {
      data: readMapFile("lane.json", { ...(emberfall as object), id: "lane" } as Json),
      layout: layoutOf(
        "lane.glb",
        sceneNodes({ nodes: [{ name: "S", translation: [0, 0, 0], extras: { start: "S" } }] }),
      ),
    };
    let refuse = true;
    const asked: string[] = [];
    const travel = (async (map: string) => {
      asked.push(map);
      return refuse ? { done: false, map: null, why: "an event is playing" } : { done: true, map, why: null };
    }) as never;
    // (in the lane before the maps start: a test's own listeners are not told the game's map loads, so the maps take
    // the map already loaded as they start)
    game.enterMap(gameName("lane"));
    await game.frames(5);
    const run = startMaps([lane], undefined, travel);
    await game.frames(5);
    assert.equal(run.here(), "lane", "in the lane");
    const answers: boolean[] = [];
    void run.goTo("lane").then((ok) => answers.push(ok));
    await game.frames(30);
    assert.deepEqual(answers, [], `no answer while the event plays: ${JSON.stringify(answers)}`);
    assert.ok(asked.length > 1, `asked again while it plays: ${asked.length}`);
    refuse = false;
    await game.frames(5);
    const taken = asked.length;
    await game.frames(30);
    assert.equal(asked.length, taken, "the travel taken once the event ended, then asked no more");
    // (its answer is the arrival's, as any taken travel's: the load's end, which a test's own listeners are not told)
    assert.deepEqual(answers, [], `no "not taken" said of a travel taken: ${JSON.stringify(answers)}`);
  },

  "a struck placement is struck by what it drops, not by any actor appearing at it": (_game: FakeGame, assert) => {
    // (a tree's stick: `drops` names it; else its placement's own drop, Drop__DropActor. A rupee or a pot appearing at
    // it (a bomb flower's, a fairy's, a pot thrown there) is no strike)
    const nodes = [
      { name: "Gate", translation: [0, 0, 24], extras: { start: "Gate" } },
      {
        name: "RollTree",
        translation: [-19, 0, 1],
        extras: { actor: "Obj_Tree_A_01", static: 1, struck: "TreeStruck", drops: ["Obj_DekuStick"] },
      },
      {
        name: "NutTree",
        translation: [19, 0, 1],
        extras: { actor: "Obj_Tree_A_01", struck: "NutStruck", params: { Drop__DropActor: "Obj_DekuNuts" } },
      },
    ];
    const l = layoutOf("map.glb", sceneNodes({ nodes }));
    assert.deepEqual(l.actors[0].drops, ["Obj_DekuStick"]);
    const list = strikables([
      { data: readMapFile("lane.json", { ...(emberfall as object), id: "lane" } as Json), layout: l },
    ]);
    const near = (k: number) => ({ x: list[k].at[0] + 0.4, z: list[k].at[2] + 0.9 });
    const map = list[0].map;
    for (const file of ["Item_Rupee_Red", "Obj_Pot_A_01", "Enemy_Skulltula_Gold"])
      assert.equal(struckBy(list, map, file, near(0)), null, `${file} at the tree: no strike`);
    assert.equal(struckBy(list, map, "Obj_DekuStick", near(0))?.flag, "TreeStruck", "its stick: struck");
    assert.equal(
      struckBy(list, map, "Obj_DekuNuts", near(1))?.flag,
      "NutStruck",
      "its placement's own drop, Drop__DropActor",
    );
    assert.equal(struckBy(list, map, "Obj_DekuStick", near(1)), null, "not another's");
    const fails = (extras: object) => {
      try {
        layoutOf(
          "s.glb",
          sceneNodes({
            nodes: [nodes[0], { name: "T", translation: [0, 0, 0], extras: { actor: "Obj_Tree_A_01", ...extras } }],
          }),
        );
        return "";
      } catch (e) {
        return String(e);
      }
    };
    assert.ok(/drops/.test(fails({ struck: "S", drops: "Obj_DekuStick" })), "a list of the game's actors");
    assert.ok(/drops/.test(fails({ drops: ["Obj_DekuStick"] })), "with struck only");
  },
} satisfies Tests;

/** The game's clock going on at its own pace for a second of play (0.001 h a frame, as the fake game's clock stands
 *  still): how many frames found the hour other than the game's own (a mod's set). */
async function clockRuns(game: FakeGame): Promise<number> {
  const at = game.state().timeOfDay ?? 10;
  let sets = 0;
  for (let n = 1; n <= 60; n++) {
    game.setState({ timeOfDay: at + n * 0.001 });
    await game.frames(1);
    if (Math.abs((game.state().timeOfDay ?? NaN) - (at + n * 0.001)) > 1e-3) sets++;
  }
  return sets;
}
