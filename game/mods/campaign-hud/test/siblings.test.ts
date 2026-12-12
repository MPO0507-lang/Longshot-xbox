// A system with no flags mod in the game (the shared flags client, game/campaign-lib/src/flags/client.ts): it runs
// and keeps nothing. Tested here because the flags mod cannot be absent from its own tests, and this mod reads no
// campaign's data: the game holds this mod and the flags' test mod (game/mods/campaign-flags/test/user: a system that reads and sets
// flags through the client, as the test asks it), nothing else.

import type { FakeGame, Tests } from "longshot/testing";

import { absent } from "./absent.ts";

const FLAGS = "system/campaign-flags";
const USER = "local/campaign-flags-user";

export default {
  "with no flags mod in the game a system runs and keeps nothing: its flags ready at once, each unset, a set refused, said once":
    async (game: FakeGame, assert) => {
      absent(game, "flags");
      let user;
      try {
        user = game.addMod("../campaign-flags/test/user");
      } catch (e) {
        if (/No such file|no mod\.toml/.test(String(e)))
          game.skip("needs the flags mod's folder beside this one (its test/user)");
        throw e;
      }
      const driver = game.fakeMod("local/driver").on(`${USER}:said`, () => {});
      await game.start();
      game.enterMap("Field", {});
      await game.frames(5);
      const ask = async (a: unknown): Promise<unknown> => {
        const before = driver.heard.length;
        driver.emit("do", a as never);
        for (let n = 0; n < 10 && !driver.heard.slice(before).some((h) => h.name === `${USER}:said`); n++)
          await game.frames(1);
        return driver.heard.slice(before).find((h) => h.name === `${USER}:said`)?.data;
      };
      assert.deepEqual(
        await ask({ read: [":Seen"] }),
        { ready: true, kept: [], values: [0], flags: false },
        "ready, and unset",
      );
      assert.deepEqual(
        await ask({
          set: [
            [":Seen", 1],
            [":count", 3],
          ],
          read: [":Seen", ":count"],
        }),
        { ready: true, kept: [false, false], values: [0, 0], flags: false },
        "a set is refused, and reads unset after",
      );
      assert.match(
        String(((await ask({ set: [["NoColon", 1]] })) as { kept: unknown[] }).kept[0]),
        /writes its own flags only/,
        "a name that is no campaign flag still throws",
      );
      game.saveGame(0);
      game.reload();
      await game.frames(3);
      assert.deepEqual(
        await ask({ read: [":Seen"] }),
        { ready: true, kept: [], values: [0], flags: false },
        "after a load: ready still",
      );
      const lines = user.logs.map((l) => l.text);
      assert.deepEqual(
        lines.filter((l) => /is not here/.test(l)),
        ["flags is not here: keeping the campaign's flags (each reads unset, none is set) is off"],
      );
      assert.deepEqual(
        lines.filter((l) => /is not set/.test(l)),
        [`flags: ":Seen" is not set, nor any flag after it: no flags mod (${FLAGS}) is in this game to keep it`],
        "said once, at the first set",
      );
      assert.deepEqual(
        lines.filter((l) => /does not answer/.test(l)),
        [],
      );
      assert.deepEqual(user.faults, []);
    },
} satisfies Tests;
