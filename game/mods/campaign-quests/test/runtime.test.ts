// The quests' runtime with no campaign but the fixtures (test/fixture, test/fixture-talks): the steps done with no
// talk, and a carriable from its hand-over to its loss, played by the mod itself over the fake game. The playthrough's
// flags and the maps as laid are stand-ins of the flags and maps mods; Link's purse and the carriable's actor are the
// fake game's. (A carriable brought to its NPC needs the NPCs mod's copy in the map: its rule is tested as a rule.)

import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { LIFT } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/map.js";
import { mapGameName as gameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { readQuestFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import type { Quest } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import { challengeFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import { hash } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/names.js";
import { anyByItself } from "../src/by-itself.ts";
import { TRIES, broughtTo, lostBelow } from "../src/carry.ts";
import { ARCHIVES, inLanguage } from "../src/declare.ts";
import { fakeOnly } from "./fake.ts";

// (what the fixture's NPCs ask of the sibling mods, each stood in where the test has not: a hider's seek is the
// minigames mod's, a place in a campaign map the maps mod's, a keeper's sale the shops mod's, a show the items mod's; and a quest's step is done with an NPC, the NPCs mod's)
function standIns(game: FakeGame): void {
  const maps = { laid: () => null, music: () => false };
  for (const [name, exports] of [
    ["minigames", {}],
    ["maps", maps],
    ["shops", {}],
    ["items", {}],
    ["npcs", {}],
  ] as const) {
    const id = MODS[name];
    if (!game.mod(id)) game.fakeMod(id, { exports: exports as never });
  }
}

const FLAGS = MODS.flags;
const MAPS = MODS.maps;
const said = (game: FakeGame) => game.logs.map((l) => l.text);

/** The mod started over a fixture campaign, the flags and maps mods stood in: `flags` the playthrough's as the flags
 *  mod keeps them (the mod's own writes among them), `flag` one set as the flags mod tells it, `loaded` another
 *  playthrough's flags after a load. */
async function begin(game: FakeGame, fixture: string, start: { [name: string]: number } = {}) {
  const flags: { [name: string]: number } = { ...start };
  const mod = game.fakeMod(FLAGS, {
    exports: { all: () => ({ ...flags }), set: (name: string, value: number) => ((flags[name] = value), true) },
  });
  game.fakeMod(MAPS, { exports: { laid: () => ({ places: [], grounds: [] }), music: () => false } });
  standIns(game);
  game.addMod(fixture);
  await game.start();
  for (let n = 0; n < 240 && !said(game).some((l) => /; started$/.test(l)); n++) await game.frames(1);
  // (a playthrough loaded: the flags mod tells its flags again, as it does at each load)
  game.loadSlot(0);
  mod.emit("reset", { flags: { ...flags } });
  await game.frames(3);
  return {
    flags,
    flag(name: string, value: number) {
      flags[name] = value;
      mod.emit("changed", { name, value });
    },
    loaded(now: { [name: string]: number }) {
      for (const k of Object.keys(flags)) delete flags[k];
      Object.assign(flags, now);
      mod.emit("reset", { flags: { ...flags } });
    },
  };
}

/** The carriable's actor as the mod spawned it. */
const cuccos = (game: FakeGame) => game.spawned.live.filter((s) => s.type === "Animal_Cucco" && s.state !== "removing");
async function cucco(game: FakeGame) {
  for (let n = 0; n < 240 && !cuccos(game).some((s) => s.key); n++) await game.frames(1);
  const it = cuccos(game).find((s) => s.key);
  if (!it) throw new Error(`no cucco spawned: ${JSON.stringify(game.spawned)} ${said(game).join(" | ")}`);
  return it;
}

export default {
  ...fakeOnly({
    "a talk's step with past flags is gone past in a campaign with no step done by itself": async (
      game: FakeGame,
      assert,
    ) => {
      const { flags, flag } = await begin(game, "test/fixture-talks");
      game.enterMap("TestVillage", { timeOfDay: 9 });
      await game.frames(60);
      assert.equal(flags[":quest.the-web"] ?? 0, 0, "its talk not had, the story not past it");
      flag(":WebBurnt", 1);
      await game.frames(60);
      assert.equal(flags[":quest.the-web"], 1, `gone past with no talk: ${said(game).join(" | ")}`);
      assert.equal(flags[":Told"], 1, "what it sets is set");
      // (the rule: a quest of talks alone is watched as soon as one of its steps has past flags)
      const q = (steps: unknown[]) =>
        readQuestFile("q.json", { format: "flame.quest/4", id: "q", name: "Q", steps } as unknown as Json);
      assert.equal(anyByItself([q([{ id: "a", npc: "x" }])]), false);
      assert.equal(anyByItself([q([{ id: "a", npc: "x", past: [":F"] }])]), true);
      assert.equal(anyByItself([q([{ id: "a", needs: { flags: [":F"] } }])]), true);
    },
    "two steps done by themselves are never paid with the same rupees: one look pays one": async (
      game: FakeGame,
      assert,
    ) => {
      const { flags, flag } = await begin(game, "test/fixture");
      game.enterMap("TestVillage", { timeOfDay: 9 });
      game.setPlayer({ rupees: 50 });
      await game.frames(30);
      flag(":TollOpen", 1);
      await game.frames(60);
      assert.deepEqual(
        [flags[":quest.the-toll"] ?? 0, flags[":quest.the-other-toll"] ?? 0].sort(),
        [0, 1],
        `one toll paid with 50 rupees: ${said(game).join(" | ")}`,
      );
    },
    "a step writes the game's own flag its file opts in to, and no other: one only read is never written": async (
      game: FakeGame,
      assert,
    ) => {
      game.setFlag("Event.TestBridgeDown", 0, { kind: "bool" });
      game.setFlag("Event.TestGateOpen", 0, { kind: "bool" });
      const { flags, flag } = await begin(game, "test/fixture");
      game.enterMap("TestVillage", { timeOfDay: 9 });
      await game.frames(30);
      flag(":GateKey", 1);
      await game.frames(30);
      assert.equal(flags[":quest.the-gate"] ?? 0, 0, "the game's bridge not down yet: waiting");
      game.setFlag("Event.TestBridgeDown", 1, { kind: "bool" });
      await game.frames(60);
      assert.equal(flags[":quest.the-gate"], 1, `done by itself: ${said(game).join(" | ")}`);
      assert.equal(flags[":GateDone"], 1, "the campaign's flag set");
      assert.equal(game.flag("Event.TestGateOpen"), 1, "the game's flag its file names, written");
      const written = game.writes
        .filter((w) => w.call === "game.flags.set")
        .map((w) => `${w.flag}=${w.value} ${w.result}`);
      assert.deepEqual(
        written,
        ["Event.TestGateOpen=1 ok"],
        "the one game flag the file opts in to, and no other (the bridge only read)",
      );
    },
    "a step on a map reached is done once Link is in that map, as the game names it (either age's file), and not before":
      async (game: FakeGame, assert) => {
        const { flags } = await begin(game, "test/fixture");
        game.enterMap("TestVillage", { timeOfDay: 9 });
        await game.frames(60);
        assert.equal(flags[":quest.the-harbour"] ?? 0, 0, "in the village: waiting");
        game.enterMap("TestHarbourside_Adult", { timeOfDay: 9 });
        await game.frames(60);
        assert.equal(flags[":quest.the-harbour"] ?? 0, 0, "a map whose name only begins the same: not it");
        game.enterMap("TestHarbour_Adult", { timeOfDay: 9 });
        await game.frames(60);
        assert.equal(flags[":quest.the-harbour"], 1, `done by itself in the harbour: ${said(game).join(" | ")}`);
        assert.equal(flags[":HarbourReached"], 1);
        // (the reader: a map's name or a campaign map's id; a step with no npc may wait on a map alone)
        const q = (needs: object) =>
          readQuestFile("q.json", {
            format: "flame.quest/6",
            id: "q",
            name: "Q",
            steps: [{ id: "a", needs }],
          } as unknown as Json);
        assert.equal(q({ map: "emberfall" }).steps[0].needs.map, "emberfall");
        assert.throws(() => q({ map: "Ember Fall" }), /needs\.map/);
        assert.deepEqual(
          readQuestFile("q.json", {
            format: "flame.quest/5",
            id: "q",
            name: "Q",
            steps: [{ id: "a", needs: { flags: [":F"] } }],
          } as unknown as Json).steps[0].needs.map,
          undefined,
          "a version 5 file reads as it did",
        );
      },
    "a carriable out lies at its home; carried down a height it is not lost; fallen that far from his hands it is, and lies at its home again":
      async (game: FakeGame, assert) => {
        await begin(game, "test/fixture", { ":quest.the-errand": 1 });
        game.setPlayer({ position: { x: 30, y: LIFT, z: 30 } });
        game.enterMap(gameName("meadow"), { timeOfDay: 9 });
        const it = await cucco(game);
        assert.deepEqual(
          [it.position.x, it.position.y, it.position.z],
          [4, LIFT, 6],
          "at its home, in the map's own metres, lifted as the map is",
        );
        // (Link lifts it, and carries it 20 m down: more than the 15 m it may fall)
        game.setActor(it.testKey, { lift: "carried" });
        await game.frames(5);
        game.setActor(it.testKey, { position: { x: 4, y: LIFT - 20, z: 6 }, lift: "carried" });
        await game.frames(30);
        assert.ok(
          cuccos(game).some((s) => s.testKey === it.testKey),
          `carried down, not lost: ${said(game).join(" | ")}`,
        );
        // (set down there, it lies; thrown into a pit from there, 20 m below, it is lost)
        game.setActor(it.testKey, { lift: "free" });
        await game.frames(30);
        assert.ok(
          cuccos(game).some((s) => s.testKey === it.testKey),
          "set down where he carried it",
        );
        game.setActor(it.testKey, { position: { x: 4, y: LIFT - 41, z: 6 }, lift: "free" });
        await game.frames(10);
        assert.ok(said(game).includes("quests: lost-cucco taken away (lost below)"), said(game).join(" | "));
        const again = await cucco(game);
        assert.deepEqual([again.position.x, again.position.y, again.position.z], [4, LIFT, 6], "at its home again");
        // (the rule)
        assert.equal(lostBelow(true, 80, 100, 15), false, "in his hands");
        assert.equal(lostBelow(false, 80, 100, 15), true);
        assert.equal(lostBelow(false, 80, null, 15), false, "never lifted");
      },
    "an actor the game does not make is asked for again, a few times a visit of its map": async (
      game: FakeGame,
      assert,
    ) => {
      await begin(game, "test/fixture", { ":quest.the-errand": 1 });
      game.setPlayer({ position: { x: 30, y: LIFT, z: 30 } });
      game.refuseSpawn("Animal_Cucco");
      game.enterMap(gameName("meadow"), { timeOfDay: 9 });
      await game.frames(15 * 60);
      const refused = said(game).filter((l) => l === "quests: the game made no Animal_Cucco for lost-cucco").length;
      assert.equal(
        refused,
        TRIES,
        `asked ${TRIES} times, then left until the map is entered again: ${JSON.stringify(game.spawned)} ${said(game).join(" | ")}`,
      );
    },
    "after a load, a carriable that is out lies at its home, never at Link's feet: no step handed it just now": async (
      game: FakeGame,
      assert,
    ) => {
      const { loaded } = await begin(game, "test/fixture");
      game.setPlayer({ position: { x: 30, y: LIFT, z: 30 } });
      game.enterMap(gameName("meadow"), { timeOfDay: 9 });
      await game.frames(60);
      assert.equal(cuccos(game).length, 0, "not handed yet in this playthrough");
      // (another save loaded, where the errand's first step was done long ago)
      game.loadSlot(1);
      loaded({ ":quest.the-errand": 1 });
      game.enterMap(gameName("meadow"), { timeOfDay: 9 });
      const it = await cucco(game);
      assert.deepEqual(
        [it.position.x, it.position.z],
        [4, 6],
        `at its home: ${said(game)
          .filter((l) => l.includes("lost-cucco"))
          .join(" | ")}`,
      );
    },
    "a carriable whose bringing step the story went past (its past flags) is brought: no longer out, its actor gone":
      async (game: FakeGame, assert) => {
        const { flags, flag } = await begin(game, "test/fixture", { ":quest.the-errand": 1 });
        game.setPlayer({ position: { x: 30, y: LIFT, z: 30 } });
        game.enterMap(gameName("meadow"), { timeOfDay: 9 });
        await cucco(game);
        flag(":ErrandPast", 1);
        await game.frames(60);
        assert.equal(flags[":quest.the-errand"], 2, `its step gone past: ${said(game).join(" | ")}`);
        assert.equal(flags[":brought.lost-cucco"], 1, "brought, as its step is done");
        assert.equal(cuccos(game).length, 0, `its actor taken away: ${JSON.stringify(game.spawned.live)}`);
      },
    "a quest whose requires are no longer all set leaves the game's quest log again, its steps still at 0": async (
      game: FakeGame,
      assert,
    ) => {
      // (Nessa's secret requires :KidsFound. Set, it shows in the log (Ready); cleared again with none of its steps done
      // (another quest's Reset on the debug page, another save loaded), it is NotReady again: out of the log)
      const flag = challengeFlag({ id: "nessas-secret" } as Quest);
      // (the game's flag, as the content module makes it: an enum, out of the log)
      game.setFlag(flag, hash("NotReady"), { kind: "enum" });
      const { flag: set } = await begin(game, "test/fixture", { ":KidsFound": 1 });
      game.enterMap("TestVillage", { timeOfDay: 9 });
      await game.frames(30);
      assert.equal(game.flag(flag), hash("Ready"), `in the log: ${said(game).join(" | ")}`);
      set(":KidsFound", 0);
      await game.frames(30);
      assert.equal(game.flag(flag), hash("NotReady"), `out of the log again: ${said(game).join(" | ")}`);
    },
  }),
  // (rules with no game: they run in the real game's test mode too)
  "a carriable is brought only once Link has carried it: handed beside the NPC that wants it back, it is not brought there and then":
    (_game: FakeGame, assert) => {
      const npc = { x: 0, y: 0, z: 0 };
      assert.equal(broughtTo(false, { x: 0.8, y: 0, z: 0 }, npc, 2.5), false, "handed at Link's feet, by the NPC");
      assert.equal(broughtTo(true, { x: 0.8, y: 0, z: 0 }, npc, 2.5), true, "lifted, then set down by it");
      assert.equal(broughtTo(true, { x: 4, y: 0, z: 0 }, npc, 2.5), false, "too far");
      assert.equal(broughtTo(true, { x: 0, y: 0, z: 0 }, null, 2.5), false, "the NPC not in the map");
    },
  "a quest's texts are read in each archive's language, its region's first": (_game: FakeGame, assert) => {
    const t = { en: "The Last Fire", fr: "Le dernier feu", "pt-BR": "O Último Fogo", "fr-CA": "Le dernier feu (CA)" };
    const of = (archive: string) => inLanguage(t, ARCHIVES.find(([a]) => a === archive)![1]);
    assert.deepEqual(
      [of("USen"), of("EUfr"), of("USfr"), of("USpt"), of("EUde")],
      ["The Last Fire", "Le dernier feu", "Le dernier feu (CA)", "O Último Fogo", "The Last Fire"],
    );
    assert.equal(inLanguage("Plain", ["fr"]), "Plain");
  },
} satisfies Tests;
