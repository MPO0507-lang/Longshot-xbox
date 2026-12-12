// The flags as another system has them: test/user is a mod beside this one that reads and writes them through the
// shared client (`@longshot/campaign-lib/flags/client`, as every system of a campaign does) or calls this mod's exports
// itself, as the test asks it (its event "do"), and answers what it got (its event "said").

import type { FakeGame, FakeModStandIn, Tests } from "longshot/testing";

const FLAGS = "system/campaign-flags";
const USER = "local/campaign-flags-user";

type Ask = {
  set?: [string, number][];
  call?: [string, number][];
  setGame?: [string, number][];
  watch?: string[];
  read?: string[];
};
type Said = { ready: boolean; kept: (boolean | string)[]; values: number[]; flags: boolean };

/** The user mod beside the flags, a playthrough begun (a map entered); `ask` has it do what a test wants and gives
 *  its answer; `changes` are the flags' `changed` events any mod heard, in order. */
async function playing(
  game: FakeGame,
): Promise<{ ask: (a: Ask) => Promise<Said>; changes: () => unknown[]; driver: FakeModStandIn }> {
  game.addMod("test/user");
  const driver = game
    .fakeMod("local/driver")
    .on(`${USER}:said`, () => {})
    .on(`${USER}:watched`, () => {})
    .on(`${FLAGS}:changed`, () => {});
  await game.start();
  game.enterMap("Field", {});
  await game.frames(5);
  const ask = async (a: Ask): Promise<Said> => {
    const before = driver.heard.length;
    driver.emit("do", a);
    for (let n = 0; n < 10 && !driver.heard.slice(before).some((h) => h.name === `${USER}:said`); n++)
      await game.frames(1);
    const said = driver.heard.slice(before).find((h) => h.name === `${USER}:said`);
    if (!said) throw new Error("the user mod did not answer");
    // (a frame more: what its writes made the flags say is heard)
    await game.frames(2);
    return said.data as unknown as Said;
  };
  return { ask, changes: () => driver.heard.filter((h) => h.name === `${FLAGS}:changed`).map((h) => h.data), driver };
}

export default {
  "a flag set by a system is read back at once, kept in the playthrough's data and said to the others once": async (
    game,
    assert,
  ) => {
    const { ask, changes } = await playing(game);
    assert.deepEqual(
      await ask({ read: [":Seen", ":count"] }),
      { ready: true, kept: [], values: [0, 0], flags: true },
      "never set: 0",
    );
    assert.deepEqual(
      await ask({
        set: [
          [":Seen", 1],
          [":count", 3],
        ],
        read: [":Seen", ":count"],
      }),
      { ready: true, kept: [true, true], values: [1, 3], flags: true },
    );
    assert.deepEqual(game.storedData("save"), { flags: { Seen: 1, count: 3 } }, "kept by id");
    assert.deepEqual(changes(), [
      { name: ":Seen", value: 1 },
      { name: ":count", value: 3 },
    ]);
    await ask({ set: [[":Seen", 1]] });
    assert.equal(changes().length, 2, "set to what it is: nothing said");
    assert.deepEqual(game.faults, []);
  },

  "a flag set through the mod's own export reaches a system's copy; a name or a value it does not keep is refused":
    async (game, assert) => {
      const { ask } = await playing(game);
      const said = await ask({
        call: [
          [":by-call", 2],
          ["NoColon", 1],
          [":half", 0.5],
        ],
      });
      assert.equal(said.kept[0], true);
      assert.match(String(said.kept[1]), /a campaign flag is ":" and its id/);
      assert.match(String(said.kept[2]), /not a whole number/);
      assert.deepEqual(
        (await ask({ read: [":by-call", ":half"] })).values,
        [2, 0],
        "heard by the system's copy (changed)",
      );
      assert.deepEqual(game.storedData("save"), { flags: { "by-call": 2 } });
    },

  "a flag the store would not keep is refused as it is set, not kept in the system's copy alone": async (
    game,
    assert,
  ) => {
    const { ask } = await playing(game);
    const long = `:${"x".repeat(70)}`;
    const said = await ask({
      set: [
        [long, 1],
        [":half", 0.5],
        [":1st", 1],
        [":ok", 1],
      ],
      read: [long, ":half", ":1st", ":ok"],
    });
    assert.match(String(said.kept[0]), /a campaign flag is/, "a name past the store's 64");
    assert.match(String(said.kept[1]), /not a whole number/);
    assert.match(String(said.kept[2]), /a campaign flag is/);
    assert.equal(said.kept[3], true);
    assert.deepEqual(said.values, [0, 0, 0, 1], "none of them read back as set");
    assert.deepEqual(game.storedData("save"), { flags: { ok: 1 } });
  },

  "a save keeps the flags, going back to it drops what came after, another slot has its own, the title none": async (
    game,
    assert,
  ) => {
    game.seedStorage("save", { flags: { Old: 3 } }, { slot: 1 });
    const { ask, driver } = await playing(game);
    await ask({ set: [[":A", 1]] });
    game.saveGame(0);
    assert.deepEqual((await ask({ set: [[":A", 2]], read: [":A"] })).values, [2]);
    game.reload();
    await game.frames(1);
    assert.deepEqual((await ask({ read: [":A"] })).values, [1], "back to the save: the flag as it was saved");
    // (the frame of a load: the copy is not the new playthrough's yet, and nothing is written over the old one)
    game.loadSlot(1);
    const before = driver.heard.length;
    driver.emit("do", { set: [[":A", 7]], read: [":A", ":Old"] });
    await game.frames(1);
    const during = driver.heard.slice(before).find((h) => h.name === `${USER}:said`)?.data as unknown as
      | Said
      | undefined;
    assert.deepEqual(during?.kept, [false], "a write in the load's own frame is refused");
    assert.deepEqual(
      await ask({ read: [":A", ":Old"] }),
      { ready: true, kept: [], values: [0, 3], flags: true },
      "the other slot's flags",
    );
    assert.deepEqual(game.storedData("save"), { flags: { Old: 3 } });
    assert.deepEqual(game.storedData("save", 0), { flags: { A: 1 } }, "the first slot's save untouched");
    game.toTitle();
    await game.frames(2);
    assert.deepEqual(
      await ask({ set: [[":A", 9]], read: [":A", ":Old"] }),
      { ready: true, kept: [false], values: [0, 0], flags: true },
      "the title screen: no flag, none set",
    );
    assert.deepEqual(game.storedData("save"), {}, "nothing written at the title");
  },

  "a game flag is written only by setGameFlag, in play, as the game takes it; watchFlag hears a change of either kind":
    async (game, assert) => {
      game.setFlag("Event.TestDoorOpen", 0, { kind: "bool" });
      game.setFlag("Event.TestCount", 2, { kind: "int" });
      const { ask, driver } = await playing(game);
      const watched = () => driver.heard.filter((h) => h.name === `${USER}:watched`).map((h) => h.data);
      await ask({ watch: ["Event.TestDoorOpen", ":Seen"] });
      await game.frames(2);
      const said = await ask({
        setGame: [
          ["Event.TestDoorOpen", 1],
          ["Event.TestCount", 5],
          ["Event.NotInTheGame", 1],
          [":Seen", 1],
        ],
        set: [["Event.TestCount", 1]],
      });
      assert.match(
        String(said.kept[0]),
        /writes its own flags only/,
        "setFlag refuses a game name: only setGameFlag writes one",
      );
      assert.deepEqual(
        said.kept.slice(1, 4),
        [true, true, false],
        "the door and the count written; a name the game has not, refused",
      );
      assert.match(String(said.kept[4]), /is set with setFlag/, "a campaign flag is not setGameFlag's");
      await game.frames(2);
      assert.equal(game.flag("Event.TestDoorOpen"), 1);
      assert.equal(game.flag("Event.TestCount"), 5);
      const user = game.mod(USER) as unknown as { logs: { text: string }[] };
      assert.equal(
        user.logs.filter((l) => /the game's flag Event\.NotInTheGame is not written/.test(l.text)).length,
        1,
        user.logs.map((l) => l.text).join(" | "),
      );
      // (heard: the game's door as the game's flagChanged sees it, the campaign's flag as the flags mod says it)
      await ask({ set: [[":Seen", 1]] });
      await game.frames(3);
      assert.deepEqual(watched(), [
        { name: "Event.TestDoorOpen", value: 1 },
        { name: ":Seen", value: 1 },
      ]);
      // (the title screen: nothing written)
      game.toTitle();
      await game.frames(2);
      assert.deepEqual((await ask({ setGame: [["Event.TestDoorOpen", 0]] })).kept, [false], "not in play: not written");
      assert.equal(game.flag("Event.TestDoorOpen"), 1);
      assert.deepEqual(game.faults, []);
    },

  "once the flags mod has stopped, a system's copy says so (not ready) and takes no more writes, with one line in its log":
    async (game, assert) => {
      const { ask } = await playing(game);
      assert.deepEqual(await ask({ set: [[":A", 1]], read: [":A"] }), {
        ready: true,
        kept: [true],
        values: [1],
        flags: true,
      });
      game.stop();
      await game.frames(2);
      // (the write goes out as the flags mod no longer answers: it is found out the frame after)
      await ask({ set: [[":B", 1]] });
      assert.deepEqual(
        await ask({ set: [[":C", 1]], read: [":C"] }),
        { ready: false, kept: [false], values: [0], flags: true },
        "nothing keeps a flag now: the copy is not ready, and no flag is said to be set",
      );
      const user = game.mod(USER) as unknown as { logs: { text: string }[]; faults: unknown[] };
      assert.equal(
        user.logs.filter((l) => /flags: .* does not answer/.test(l.text)).length,
        1,
        user.logs.map((l) => l.text).join(" | "),
      );
      assert.deepEqual(user.faults, []);
    },
} satisfies Tests;
