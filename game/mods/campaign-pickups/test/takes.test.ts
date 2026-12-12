// A chest or an item the game placed, taken where it is (`takes`, pickup/2: docs/pickup.md): a field present changes
// that part of it, a field absent leaves it the game's. The reader (each refusal by name; a version-1 file reads the
// same), and the mod over a campaign of the tests' (test/fixture-takes): its outputs and the game's reward table hold
// only what the files state (one copy, two rewards, nothing of the chest only named), a flag is set as its chest is
// opened (the game's check, or the chest's own open switch going from 0 to 1 in a map: not one a save has set), a copy
// given is swapped for its item.

import type { FakeGame, Tests } from "longshot/testing";

import type { Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readItemFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import {
  checkPickups,
  gameOpenedFlag,
  pickupItem,
  readPickupFile,
  readTakenPickupFile,
  takenCopied,
  takenLocation,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/pickups/pickup.js";

import { giftOf, lookOpened, watchOpened } from "../src/takes.ts";

import { absent, beside } from "./absent.ts";

const FILE = "pickups/chest/pickup.json";
const TAKES = { map: "FakeForest", placement: "0x00A1B2C3D4E5F607" };
const taken = (more: object = {}): Json =>
  ({ format: "pickup/2", id: "chest", takes: TAKES, ...more }) as unknown as Json;
const refused = (v: Json): string => {
  try {
    readTakenPickupFile(FILE, v);
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
};
const texts = (game: FakeGame) => game.logs.map((l) => l.text);
const until = async (game: FakeGame, done: () => boolean, frames = 240): Promise<boolean> => {
  for (let n = 0; n < frames && !done(); n++) await game.frames(1);
  return done();
};

/** The fixture's chests: the bomb's (a game item, a flag), the bottle's (our words: a copy), the one only named. */
const BOMB = "00a1b2c3d4e5f607";
const BOTTLE = "0123456789abcdef";
const NAMED = "fedcba9876543210";
const COPY = pickupItem({ id: "well-chest" });
/** The bomb's chest's own open switch, as the game names it: its placement's id in decimal. */
const SWITCH = "IsTreasureBoxOpen.45514025410622983";

/** The mod over test/fixture-takes (the flags mod beside it, or none), started in a map of the game's. */
async function chests(game: FakeGame, flags: boolean, opened = 0): Promise<void> {
  absent(game, "items", ...(flags ? [] : ["flags"]));
  // (the save's own switch of the bomb's chest: shut, or open as a save loaded can have it)
  game.setFlag(SWITCH, opened);
  if (flags) beside(game, "flags");
  game.addMod("test/fixture-takes");
  game.enterMap("FakeForest", { age: "child" });
  await game.start();
  await until(game, () => texts(game).includes("pickups: started") || !!game.content?.error);
}

export default {
  "takes: with nothing else the file changes nothing; its placement as the game writes it; a version-1 file reads as it did":
    (_game: FakeGame, assert) => {
      const bare = readTakenPickupFile(FILE, taken());
      assert.deepEqual(
        bare,
        { id: "chest", takes: { map: "FakeForest", placement: BOMB } },
        "no gift, no words, no flag",
      );
      assert.equal(takenCopied(bare), false);
      assert.equal(takenLocation(bare), `FakeForest/${BOMB}`, "items.checked's and rules.rewards' name of the place");
      const own = readTakenPickupFile(FILE, taken({ gives: "rare-metal", flag: "ChestOpened" }));
      assert.deepEqual(
        [own.gives, own.name, own.flag, takenCopied(own)],
        ["rare-metal", undefined, "ChestOpened", false],
        "a gift with its own words: no copy",
      );
      const words = readTakenPickupFile(
        FILE,
        taken({ gives: "Item_Bottle", name: "Old Bottle", getMessage: "You got it!" }),
      );
      assert.equal(takenCopied(words), true, "a gift with our words: given through a copy");
      // (a pickup lying in a map is one file under version 1 or 2)
      const lying = {
        id: "bottle",
        gives: "Item_Bottle",
        name: "Bottle",
        getMessage: "You got it!",
        flag: "BottleTaken",
      };
      assert.deepEqual(
        readPickupFile(FILE, { format: "flame.pickup/1", ...lying } as unknown as Json),
        readPickupFile(FILE, { format: "flame.pickup/2", ...lying } as unknown as Json),
      );
      assert.ok(
        /at takes: takes one of the game's/.test(
          String(
            (() => {
              try {
                return readPickupFile(FILE, taken());
              } catch (e) {
                return (e as Error).message;
              }
            })(),
          ),
        ),
      );
    },

  "takes: what a taken chest cannot have is refused by name": (_game: FakeGame, assert) => {
    for (const [more, why] of [
      [
        { at: { map: "FakeForest", position: [0, 0, 0] } },
        /at at: a pickup that takes one of the game's stays where the game placed it/,
      ],
      [{ appears: "ForestChestOpened", flag: "ForestChestOpened" }, /at appears: "ForestChestOpened" is its own flag/],
      [{ name: "Old Bottle", getMessage: "You got it!" }, /at gives: wants what it gives/],
      [{ gives: "Item_Bottle", name: "Old Bottle" }, /at getMessage: wants the get box's words too/],
      [{ gives: "Item_Bottle", description: "Old." }, /at name: wants the get box's title too/],
      [{ gives: "an item" }, /at gives: "an item" is neither/],
      [{ takes: { ...TAKES, map: "emberfall" } }, /at takes\.map: "emberfall" is one of the campaign's maps/],
      [{ takes: { map: "FakeForest" } }, /at takes\.placement: wants its placement's id/],
      [{ takes: { ...TAKES, placement: "0x12" } }, /at takes\.placement/],
      [{ takes: { ...TAKES, actor: "Obj_TBox_A_01" } }, /at takes: has no field "actor"/],
      [{ flag: "a flag" }, /at flag/],
    ] as const) {
      const r = refused(taken(more));
      assert.ok(why.test(r), `${JSON.stringify(more)}: ${r}`);
    }
    assert.ok(
      /format: is version 3/.test(refused({ format: "pickup/3", id: "chest", takes: TAKES } as unknown as Json)),
    );
    // (with the others: one id and one flag a pickup, one file a placement)
    const t = (id: string, more: object = {}) => ({
      file: `pickups/${id}/pickup.json`,
      pickup: readTakenPickupFile(`pickups/${id}/pickup.json`, taken({ id, ...more })),
    });
    const lying = {
      file: "pickups/bottle/pickup.json",
      pickup: readPickupFile("p.json", {
        format: "pickup/1",
        id: "bottle",
        gives: "Item_Bottle",
        name: "B",
        getMessage: "B",
        flag: "Opened",
      } as unknown as Json),
    };
    const said = (f: () => void): string => {
      try {
        f();
      } catch (e) {
        return (e as Error).message;
      }
      return "read";
    };
    assert.ok(
      /pickups\/two\/pickup\.json at takes\.placement: 00a1b2c3d4e5f607 is taken by pickups\/one\/pickup\.json already/.test(
        said(() => checkPickups([], undefined, [t("one"), t("two")])),
      ),
    );
    assert.ok(
      /pickups\/bottle\/pickup\.json at flag: the flag "Opened" is pickups\/one\/pickup\.json's too/.test(
        said(() => checkPickups([lying], undefined, [t("one", { flag: "Opened" })])),
      ),
    );
    assert.ok(
      /at id: the id "bottle"/.test(
        said(() => checkPickups([lying], undefined, [t("bottle", { takes: { ...TAKES, placement: BOTTLE } })])),
      ),
    );
  },

  "takes: a tier of the campaign's given at a game's chest is named by its actor's name, as rules.rewards takes it": (
    _game: FakeGame,
    assert,
  ) => {
    const blade = readItemFile("items/blade/item.json", {
      format: "flame.item/1",
      id: "blade",
      kind: "weapon",
      from: "Weapon_Sword_Kokiri",
      tiers: [{ id: "blade-1", name: "Blade" }],
    } as unknown as Json);
    const gift = giftOf(readTakenPickupFile(FILE, taken({ gives: "blade-1" })), [blade]);
    assert.ok(
      /^Weapon_M[0-9a-f]{8}_Blade1$/.test(String(gift)),
      `the items mod's actor (Weapon_<its word>_Blade1), not its runtime name: ${gift}`,
    );
    assert.equal(
      giftOf(readTakenPickupFile(FILE, taken({ gives: "Item_Bomb" })), [blade]),
      "Item_Bomb",
      "a game item: its own name",
    );
  },

  "the mod alone over the game's chests taken: the outputs hold one copy (our words); the rewards two places; the chest only named nothing":
    async (game: FakeGame, assert) => {
      await chests(game, false);
      assert.equal(game.content?.error ?? null, null, String(game.content?.error));
      const c = game.content!;
      assert.deepEqual(
        c.results.map((r) => r.kind),
        ["item"],
        `one item, the bottle's copy: ${JSON.stringify(c.results)}`,
      );
      const all = JSON.stringify(c.outputs);
      assert.ok(all.includes("Old Bottle"), "the copy has our words");
      assert.ok(
        !/forest-chest|ForestChest|named-chest|NamedChest|placements/.test(all),
        "nothing made of the bomb's chest, nothing of the chest only named, no map changed",
      );
      assert.deepEqual(
        game.rewards,
        { [BOMB]: "Item_Bomb", [BOTTLE]: COPY },
        "the game's reward table: the two gifts stated, by their places",
      );
      assert.equal(
        game.dropFor(`FakeVillage/${NAMED}`, "Item_Rupee_Red"),
        "Item_Rupee_Red",
        "the chest only named gives the game's own",
      );
      assert.equal(game.dropFor(`FakeForest/${BOMB}`, "Item_Rupee_Red"), "Item_Bomb");
      assert.ok(texts(game).includes("pickups: 3 of the game's taken (2 give another thing)"), texts(game).join(" | "));
      // (the bottle's chest opened: the copy in the pouch, swapped for the bottle)
      game.setHeld(COPY, 1);
      assert.ok(
        await until(game, () => game.grants.some((g) => g.item === "Item_Bottle")),
        JSON.stringify(game.grants),
      );
      // (the bomb's chest opened: no flags mod, so its flag is not kept, said)
      game.checkPlace(BOMB, { map: "FakeForest" });
      assert.ok(
        await until(game, () =>
          texts(game).includes("pickups: forest-chest opened (ForestChestOpened is not kept: no flags mod)"),
        ),
        texts(game).join(" | "),
      );
      assert.deepEqual(game.faults, []);
      assert.deepEqual(
        texts(game).filter((l) => /fault|rror/.test(l)),
        [],
      );
    },

  "with the flags mod: the taken chest's flag is set once it is opened, and only its": async (
    game: FakeGame,
    assert,
  ) => {
    await chests(game, true);
    assert.equal(game.content?.error ?? null, null, String(game.content?.error));
    game.checkPlace(NAMED, { map: "FakeVillage" });
    game.checkPlace(BOMB, { map: "FakeForest" });
    assert.ok(
      await until(game, () => texts(game).some((l) => /^pickups: forest-chest opened/.test(l))),
      texts(game).join(" | "),
    );
    assert.ok(
      texts(game).includes("pickups: forest-chest opened: ForestChestOpened set"),
      texts(game)
        .filter((l) => /pickups/.test(l))
        .join(" | "),
    );
    assert.deepEqual(
      texts(game).filter((l) => /named-chest/.test(l)),
      [],
      "the chest only named: nothing",
    );
    assert.deepEqual(game.faults, []);
  },

  "a game chest's own open switch: its placement's id in decimal": (_game: FakeGame, assert) => {
    const t = readTakenPickupFile(FILE, taken({ flag: "ChestOpened" }));
    assert.equal(gameOpenedFlag(t), SWITCH, "IsTreasureBoxOpen.<id>, unsigned");
    const high = readTakenPickupFile(FILE, taken({ takes: { ...TAKES, placement: NAMED } }));
    assert.equal(gameOpenedFlag(high), "IsTreasureBoxOpen.18364758544493064720", "an id past 2^63 is not negative");
    assert.equal(watchOpened([readTakenPickupFile(FILE, taken())]), null, "no flag of the campaign's: nothing watched");
  },

  "with the flags mod: the chest's own switch from 0 to 1 in a map sets its flag, with no check from the game": async (
    game: FakeGame,
    assert,
  ) => {
    await chests(game, true);
    assert.equal(game.content?.error ?? null, null, String(game.content?.error));
    await game.frames(30);
    assert.deepEqual(
      texts(game).filter((l) => /forest-chest opened/.test(l)),
      [],
      "shut: nothing",
    );
    game.setFlag(SWITCH, 1);
    assert.ok(
      await until(game, () => texts(game).includes("pickups: forest-chest opened: ForestChestOpened set")),
      texts(game)
        .filter((l) => /pickups/.test(l))
        .join(" | "),
    );
    await game.frames(30);
    assert.equal(texts(game).filter((l) => /forest-chest opened/.test(l)).length, 1, "once");
    assert.deepEqual(game.faults, []);
  },

  "with the flags mod: a chest a save has open sets no flag": async (game: FakeGame, assert) => {
    await chests(game, true, 1);
    assert.equal(game.content?.error ?? null, null, String(game.content?.error));
    await game.frames(60);
    assert.deepEqual(
      texts(game).filter((l) => /forest-chest opened/.test(l)),
      [],
      "open from the start: the save's, not an opening",
    );
    assert.deepEqual(game.faults, []);
  },

  "a chest's switch is compared in play and in events only: the title, a pause and a map's load take it anew": async (
    game: FakeGame,
    assert,
  ) => {
    await chests(game, false);
    const w = watchOpened([
      readTakenPickupFile(FILE, taken({ flag: "ChestOpened" })),
      readTakenPickupFile(FILE, taken({ id: "heart", flag: "HeartTaken", takes: { ...TAKES, placement: NAMED } })),
    ])!;
    assert.deepEqual(w.names, [SWITCH, "IsTreasureBoxOpen.18364758544493064720"]);
    assert.deepEqual(lookOpened(w, { mode: "play", loading: false }), [], "the first look: read, nothing counted");
    assert.deepEqual(w.was, [0, null], "the second place has no switch (no chest): never counted");
    game.setFlag(SWITCH, 1);
    assert.deepEqual(lookOpened(w, { mode: "loading", loading: true }), [], "a map loads: nothing compared");
    assert.equal(w.was, null);
    assert.deepEqual(lookOpened(w, { mode: "play", loading: false }), [], "set while it loaded: the save's");
    game.setFlag(SWITCH, 0);
    assert.deepEqual(lookOpened(w, { mode: "title" }), [], "the title");
    assert.deepEqual(lookOpened(w, { mode: "play", loading: false }), []);
    // (a save loaded from the pause menu: the game writes its switches while Link's update is stopped)
    game.setFlag(SWITCH, 1);
    assert.deepEqual(lookOpened(w, { mode: "paused", loading: false }), [], "paused: nothing compared");
    assert.deepEqual(w.was, null);
    assert.deepEqual(lookOpened(w, { mode: "play", loading: false }), [], "set while paused: the save's");
    game.setFlag(SWITCH, 0);
    assert.deepEqual(lookOpened(w, { mode: "play", loading: false }), []);
    game.setFlag(SWITCH, 1);
    assert.deepEqual(
      lookOpened(w, { mode: "movie", loading: false }),
      ["chest"],
      "set in the chest's own event: opened",
    );
    assert.deepEqual(lookOpened(w, { mode: "play", loading: false }), [], "once");
  },
} satisfies Tests;
