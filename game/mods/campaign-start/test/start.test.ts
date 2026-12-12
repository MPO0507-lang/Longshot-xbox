// The start: a new game of the campaign skips the game's opening (its intro video), as Longshot's Skip opening does, and
// begins at the start's arrival (data/start/start.json). The game's own Skip opening is modelled in test/model/start/.

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { BEGIN_AFTER, atHour, beginningDue, mapName } from "../src/runtime.ts";
import { readStartFile, waitsOf } from "../vendor/@longshot/campaign-lib@0.1.0/dist/start/start.js";
import opening from "./model/start/skip-opening.json" with { type: "json" };
import { FLAGS, inCampaign, started } from "./campaign.ts";

export default inCampaign({
  "a new game of the campaign skips the opening, and only it": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    await game.frames(2);
    assert.deepEqual([...game.skips], ["Opening_Introduction", "Opening_LoadingKokiriForest"]);
    assert.equal(game.requestEvent("Opening_Introduction"), "skipped");
    assert.equal(game.requestEvent("Opening_LoadingKokiriForest"), "skipped");
    assert.equal(game.requestEvent("Demo_NotTheOpening"), "played", "the campaign's own events still play");
    assert.ok(
      game.logs.some((l) => /start: a new game skips Opening_Introduction, Opening_LoadingKokiriForest/.test(l.text)),
    );
  },

  "a new game opened in the start's map begins there: the beginning's flag set, once": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    await started(game);
    game.enterMap(mapName("emberfall"), { timeOfDay: 3 });
    await game.frames(Math.ceil(BEGIN_AFTER * 60) + 30);
    const said = game.logs.filter((l) => l.text.startsWith("start: a new playthrough begins"));
    assert.deepEqual(
      said.map((l) => l.text),
      ["start: a new playthrough begins in emberfall at Gate (opened there)"],
    );
    // (its hour, 9 in the campaign's start, set once through the game's own clock (game.setTime), under the first
    // load's screen: not again as it begins)
    const hour = game.logs.filter(
      (l) =>
        l.text.startsWith("start: the playthrough's hour") || l.text.startsWith("start: a new playthrough's clock"),
    );
    assert.deepEqual(
      hour.map((l) => l.text),
      ["start: a new playthrough's clock set to 9 (under its first load)"],
    );
    assert.ok(Math.abs((game.state().timeOfDay ?? -1) - 9) < 0.5, `the clock reads 9: ${game.state().timeOfDay}`);
  },

  "a new playthrough's first load is held until the clock is at the start's hour: it fades in at 9, not at night":
    async (game: FakeGame, assert) => {
      await game.start();
      await started(game);
      game.setState({ mode: "loading" });
      await game.frames(2);
      game.enterMap(mapName("emberfall"), { timeOfDay: 0.7 });
      await game.frames(3);
      // (well before the beginning, BEGIN_AFTER seconds of play later)
      assert.ok(
        Math.abs((game.state().timeOfDay ?? -1) - 9) < 0.5,
        `the clock reads 9 at once: ${game.state().timeOfDay}`,
      );
      assert.ok(game.logs.some((l) => l.text === "start: a new playthrough's clock set to 9 (under its first load)"));
      assert.equal(
        game.logs.filter((l) => l.text.startsWith("start: a new playthrough begins")).length,
        0,
        "not begun yet",
      );
    },

  "a load in a playthrough already begun is not held for the hour, and the clock is left as it is": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    await started(game);
    game.enterMap(mapName("emberfall"), { timeOfDay: 3 });
    await game.frames(Math.ceil(BEGIN_AFTER * 60) + 30);
    game.setState({ mode: "loading" });
    await game.frames(2);
    game.enterMap(mapName("emberfall"), { timeOfDay: 21 });
    await game.frames(Math.ceil(BEGIN_AFTER * 60) + 30);
    assert.ok(Math.abs((game.state().timeOfDay ?? -1) - 21) < 0.5, `the evening stays: ${game.state().timeOfDay}`);
    assert.equal(
      game.logs.filter((l) => l.text.startsWith("start: a new playthrough's clock")).length,
      1,
      "set once, for the first load",
    );
  },

  "a saved playthrough loaded keeps its clock: its first load is not set to the start's hour": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    await started(game);
    (game.mod(FLAGS) as AddedFakeMod).seedStorage("save", { flags: { "start.begun": 1 } }, { slot: 0 });
    game.loadSlot(0);
    game.enterMap(mapName("emberfall"), { timeOfDay: 21 });
    await game.frames(Math.ceil(BEGIN_AFTER * 60) + 30);
    assert.ok(
      Math.abs((game.state().timeOfDay ?? -1) - 21) < 0.5,
      `the saved evening stays: ${game.state().timeOfDay}`,
    );
    assert.equal(game.logs.filter((l) => l.text.startsWith("start: a new playthrough's clock")).length, 0, "not set");
  },

  "start: the clock at an hour, within half an hour, round midnight": (_game: FakeGame, assert) => {
    assert.ok(atHour(9.2, 9) && atHour(8.6, 9) && !atHour(9.6, 9) && !atHour(undefined, 9));
    assert.ok(atHour(23.8, 0.1) && atHour(0.2, 23.9) && !atHour(12, 0));
  },

  "start: the hour a new playthrough begins at, 0 to 24": (_game: FakeGame, assert) => {
    const f = (hour: Json) => readStartFile("x.json", { format: "flame.start/1", hour });
    assert.equal(f(9).hour, 9);
    assert.equal(f(9.5).hour, 9.5, "half past nine");
    assert.throws(() => f(24), /hour/);
    assert.throws(() => f(-1), /hour/);
    assert.equal(readStartFile("x.json", { format: "flame.start/1" }).hour, undefined, "none: the game's hour");
  },

  "a map's game name is the maps submod's word and the map id's words": (_game: FakeGame, assert) => {
    assert.match(mapName("emberfall"), /^M[0-9a-f]{8}_Emberfall$/);
    assert.match(mapName("goron-chamber"), /^M[0-9a-f]{8}_GoronChamber$/);
  },

  "start (model): Longshot's Skip opening reads": (_game: FakeGame, assert) => {
    assert.deepEqual(readStartFile("test/model/start/skip-opening.json", opening as Json).skip, [
      "Opening_Introduction",
      "Opening_LoadingKokiriForest",
    ]);
  },

  "start: an event's name is the game's, each once": (_game: FakeGame, assert) => {
    const f = (skip: Json) => readStartFile("x.json", { format: "flame.start/1", skip });
    assert.throws(() => f(["Opening Intro"]), /skip/);
    assert.throws(() => f(["A", "A"]), /twice/);
    assert.deepEqual(f([]).skip, []);
  },

  "start: the arrival is a map and its arrival point": async (game: FakeGame, assert) => {
    // (an arrival asks for the maps mod: the campaign's is in this game once it has started)
    await game.start();
    const f = (arrive: Json) => readStartFile("x.json", { format: "flame.start/1", arrive });
    assert.deepEqual(f("cinder-hall:Door").arrive, { map: "cinder-hall", start: "Door" });
    assert.throws(() => f("emberfall"), /arrive/, "a map without its arrival");
    assert.equal(
      readStartFile("x.json", { format: "flame.start/1" }).arrive,
      undefined,
      "none: where the game puts him",
    );
  },

  "start: the beginning's waits are the file's, each optional, the mod's own where it names none": (
    _game: FakeGame,
    assert,
  ) => {
    const f = (waits?: Json) =>
      readStartFile("x.json", { format: "start/1", ...(waits === undefined ? {} : { waits }) });
    assert.equal(f().waits, undefined);
    assert.deepEqual(waitsOf(f()), { begin: 2, tries: 5, hour: 4, arrive: 30 }, "today's waits");
    assert.deepEqual(waitsOf(f({ begin: 0.5, tries: 2 })), { begin: 0.5, tries: 2, hour: 4, arrive: 30 });
    assert.deepEqual(waitsOf(f({ hour: 8, arrive: 60 })), { begin: 2, tries: 5, hour: 8, arrive: 60 });
    assert.throws(() => f({ tries: 0 }), /x\.json at waits\.tries/);
    assert.throws(() => f({ tries: 1.5 }), /waits\.tries/);
    assert.throws(() => f({ hour: 11 }), /waits\.hour/, "the game lets a hold go after 10 s");
    assert.throws(() => f({ wait: 1 }), /has no field "wait"/);
    assert.ok(beginningDue({ mode: "play", loading: false }, false, 0.5, 0.5), "a start's own wait");
    assert.ok(!beginningDue({ mode: "play", loading: false }, false, 0.5), "the default: 2 s");
  },

  "the beginning is due once a playthrough is in play, and only once": (_game: FakeGame, assert) => {
    const play = { mode: "play", loading: false };
    assert.ok(beginningDue(play, false, BEGIN_AFTER), "a new game in play");
    assert.ok(!beginningDue(play, false, BEGIN_AFTER / 2), "not in the game's own new-game sequence (play just began)");
    assert.ok(!beginningDue(play, true, BEGIN_AFTER), "a playthrough already taken there (a loaded save)");
    assert.ok(!beginningDue({ mode: "title", loading: false }, false, BEGIN_AFTER), "not on the title screen");
    assert.ok(!beginningDue({ mode: "play", loading: true }, false, BEGIN_AFTER), "not while a map loads");
    assert.ok(!beginningDue({ mode: "movie", loading: false }, false, BEGIN_AFTER), "not in a movie");
  },
}) satisfies Tests;
