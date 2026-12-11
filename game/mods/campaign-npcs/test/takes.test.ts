// A character the game placed, taken where it stands (`takes`, npc/3: docs/npc.md): a field present changes that part
// of it, a field absent leaves it the game's. The reader (each refusal by name; a version-2 file reads the same), and
// the mod over a campaign of the tests' (test/fixture-taken): the outputs hold only what the files state (no actor, no
// pack, no placement), the taken characters are told where Link is. Its day keeps the character's own talk: Longshot
// copies it to the day's new places (`content.schedule.copyTalk`: no `keepTalk` asked), or on a Longshot without the
// copy refuses where it would not answer (`keepTalk`); on a Longshot with neither a day with no dialog is refused by name.

import * as longshot from "longshot";
import type { FakeGame, Tests } from "longshot/testing";
import { fakeOnly } from "./fake.ts";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { At, type Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { asks, checkTakers, copies } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/catalog.js";
import { sharingSchedule } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { type Npc, ownDay, readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { takeOne } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/take.js";
import { absent } from "./absent.ts";
import taken0 from "./model/npc/carpenter-taken.json" with { type: "json" };

const FILE = "npcs/villager/npc.json";
const TAKES = { actor: "Npc_Test_Villager", map: "TestVillage", placement: "0x00A1B2C3D4E5F607" };
const taken = (more: object = {}): Json =>
  ({ format: "npc/3", id: "villager", takes: TAKES, age: "child", ...more }) as unknown as Json;
/** What a file of this data is refused for ("read" when it is not). */
function refused(v: Json): string {
  try {
    asks(readNpcFile(FILE, v), new At(FILE));
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
}
const said = (game: FakeGame) => game.logs.map((l) => l.text);
const FLAGS = { all: () => ({}), set: () => true };

/** The mod over the fixture's taken characters, alone but for the flags (`alone`: with no flags mod either); started. */
async function village(game: FakeGame, alone = false): Promise<void> {
  // (on a Longshot without hasMod every sibling is taken as there: the fixture asks for none of them, so it reads the same)
  if (typeof (longshot as { hasMod?: unknown }).hasMod === "function")
    absent(game, "items", "maps", "minigames", "start", "shops", "quests", "dialogs", ...(alone ? ["flags"] : []));
  else if (alone) game.skip("this Longshot has no hasMod: a mod cannot tell a sibling is absent");
  if (!alone) game.fakeMod(MODS.flags, { exports: FLAGS as never });
  game.addMod("test/fixture-taken");
  await game.start();
  for (let n = 0; n < 240 && !said(game).includes("npcs: started") && !game.content?.error; n++) await game.frames(1);
}

export default fakeOnly({
  "takes: with nothing else the file changes nothing; a version-2 file reads as it did": (_game: FakeGame, assert) => {
    const bare = readNpcFile(FILE, taken());
    assert.deepEqual(
      bare.takes,
      { actor: "Npc_Test_Villager", map: "TestVillage", placement: "00a1b2c3d4e5f607" },
      "its placement as the game writes it",
    );
    assert.deepEqual(
      [bare.look, bare.name, bare.renamed, ownDay(bare)],
      ["Npc_Test_Villager", "Npc_Test_Villager", undefined, true],
      "its own body, its own name, its own day",
    );
    assert.deepEqual(
      bare.day,
      [{ at: 0, map: "TestVillage", gait: "walk", own: true }],
      "the game's own day, in its map",
    );
    assert.equal(copies(bare).size, 0, "no copy of it is made");
    assert.equal(refused(taken()), "read");
    // (a look NPC of version 2 and of version 3 are one file)
    const look = { id: "x", name: "X", look: "Npc_Test", age: "child", day: [{ map: "TestVillage", go: [0, 0, 0] }] };
    assert.deepEqual(
      readNpcFile(FILE, { format: "flame.npc/2", ...look } as unknown as Json),
      readNpcFile(FILE, { format: "flame.npc/3", ...look } as unknown as Json),
    );
    assert.equal(readNpcFile(FILE, { format: "npc/2", ...look } as unknown as Json).takes, undefined);
  },
  "takes: a name and a day are its own parts; its day's actions are in its map": (_game: FakeGame, assert) => {
    const named = readNpcFile(FILE, taken({ name: { en: "Old Mutoh" } }));
    assert.deepEqual(
      [named.name, named.renamed, ownDay(named)],
      [{ en: "Old Mutoh" }, true, true],
      "a name alone: its day still the game's",
    );
    const day = readNpcFile(
      FILE,
      taken({
        day: [
          { id: "site", at: "6:00", go: [1, 0, 2] },
          {
            at: "12:00",
            map: "TestVillage",
            walk: [
              [0, 0, 0],
              [4, 0, 0],
            ],
          },
        ],
      }),
    );
    assert.deepEqual(
      day.day.map((a) => [a.map, a.at, a.id]),
      [
        ["TestVillage", 6, "site"],
        ["TestVillage", 12, undefined],
      ],
    );
    assert.equal(ownDay(day), false);
    assert.equal(day.renamed, undefined, "no name given: the game's own stays");
  },
  "takes: what a taken character cannot have is refused by name": (_game: FakeGame, assert) => {
    const go = { at: "6:00", go: [0, 0, 0] };
    for (const [more, why] of [
      [{ look: "Npc_Test" }, /at look: a taken character has its own body/],
      [{ moves: { walk: { play: "Def_Move_Walk", speed: 1 } } }, /at moves: the game walks a taken character/],
      [{ unseen: true }, /at unseen: a taken character is the game's/],
      [{ takes: { ...TAKES, map: "emberfall" } }, /at takes\.map: "emberfall" is a map of the campaign's/],
      [{ takes: { actor: TAKES.actor, map: TAKES.map } }, /at takes\.placement: wants its placement's id/],
      [{ takes: { ...TAKES, placement: "12" } }, /at takes\.placement/],
      [{ age: "both" }, /at age: wants "child" or "adult"/],
      [{ day: [{ ...go, map: "OtherVillage" }] }, /at day\[0\]\.map: is "TestVillage", the map it is taken in/],
      [{ day: [{ ...go, pose: "Ball_Wait" }] }, /at day\[0\]\.pose: is a campaign map's/],
      [{ day: [{ ...go, expression: "Face_Sad" }] }, /at day\[0\]\.expression/],
      [{ day: [{ ...go, by: "lane" }] }, /at day\[0\]\.by/],
      [{ day: [{ ...go, out: [0, 0, 0] }] }, /at day\[0\]\.out/],
      [{ day: [{ at: "6:00", path: "lane" }] }, /at day\[0\]\.path/],
      [{ day: [{ ...go, while: "freed" }] }, /at day\[0\]\.while: is not yet for a taken character/],
      [{ day: [go, { hide: "seek" }] }, /at day\[1\]: hides in a seek: not a taken character/],
      [{ day: [go, { at: "5:00", go: [1, 0, 1] }] }, /at day\[1\]\.at: comes before/],
    ] as const) {
      const r = refused(taken(more));
      assert.ok(why.test(r), `${JSON.stringify(more)}: ${r}`);
    }
    // (neither a look nor a taken character)
    assert.ok(
      /wants one of "look".*and "takes"/.test(
        refused({
          format: "npc/3",
          id: "villager",
          name: "X",
          age: "child",
          day: [{ map: "TestVillage", go: [0, 0, 0] }],
        } as unknown as Json),
      ),
    );
  },
  "npc (model): the game's carpenters' boss taken where he stands, his name and whole day ours": (
    _game: FakeGame,
    assert,
  ) => {
    const npc = readNpcFile("test/model/npc/carpenter-taken.json", taken0 as unknown as Json);
    assert.deepEqual(npc.takes, {
      actor: "Npc_Hylia_012_Child",
      map: "KakarikoVillage",
      placement: "0123456789abcdef",
    });
    assert.deepEqual(
      npc.day.map((a) => [a.id, a.at, a.map]),
      [
        ["site", 6, "KakarikoVillage"],
        ["rounds", 12, "KakarikoVillage"],
        ["home", 20, "KakarikoVillage"],
      ],
    );
    assert.deepEqual([npc.renamed, ownDay(npc), copies(npc).size], [true, false, 0]);
  },
  "takes: one NPC a schedule file: a second taking the same actor, or a variant actor that shares its file, is refused by name":
    (_game: FakeGame, assert) => {
      const npc = (id: string, actor: string) => ({
        file: `npcs/${id}/npc.json`,
        npc: readNpcFile(`npcs/${id}/npc.json`, taken({ id, takes: { ...TAKES, actor } })),
      });
      const said = (read: { file: string; npc: Npc }[]): string => {
        try {
          checkTakers(read);
        } catch (e) {
          return String((e as Error).message ?? e);
        }
        return "read";
      };
      assert.equal(
        said([npc("one", "Npc_Test_Villager"), npc("two", "Npc_Test_Other")]),
        "read",
        "two characters, two NPCs",
      );
      assert.ok(
        /npcs\/two\/npc\.json at takes\.actor: npcs\/one\/npc\.json takes Npc_Test_Villager already/.test(
          said([npc("one", "Npc_Test_Villager"), npc("two", "Npc_Test_Villager")]),
        ),
      );
      // (the game's variant actors whose schedule file is one: Saria and her `_OcarinaHolder`)
      const shared = said([
        npc("saria", "Npc_Kokiri_Saria_Child"),
        npc("holder", "Npc_Kokiri_Saria_Child_OcarinaHolder"),
      ]);
      assert.ok(
        /npcs\/holder\/npc\.json at takes\.actor: npcs\/saria\/npc\.json takes Npc_Kokiri_Saria_Child, whose schedule file is Npc_Kokiri_Saria_Child_OcarinaHolder's too/.test(
          shared,
        ),
        shared,
      );
      assert.deepEqual(sharingSchedule("Npc_Kokiri_001_Shop_Child_ShortStock"), [
        "Npc_Kokiri_001_Shop_Child_ShortStock",
        "Npc_Kokiri_001_Shop_Child",
      ]);
      assert.deepEqual(sharingSchedule("Npc_Test_Villager"), ["Npc_Test_Villager"]);
    },
  "takes: the outputs hold only what the files state: a name's text, a day's schedule; no actor, no pack, no placement":
    async (game: FakeGame, assert) => {
      await village(game);
      const error = game.content?.error ?? null;
      if (error !== null) {
        // (a Longshot that cannot keep a game character's own talk on a day of ours: refused by name, never silently)
        assert.ok(
          /data\/npcs\/carpenter\/npc\.json: a "day" for Npc_Test_Carpenter needs a dialog .*no content\.schedule\.keepTalk/.test(
            error,
          ),
          error,
        );
        return;
      }
      const c = game.content!;
      assert.deepEqual(
        c.results.map((r) => r.kind).sort(),
        ["path", "schedule", "text"],
        "the carpenter's name and day; nothing for the passer",
      );
      const paths = Object.keys(c.outputs).filter((p) => p !== "plan.json");
      assert.deepEqual(
        paths.filter((p) => /^packs\/|^patches\/(place|change|rows|talk)/.test(p)),
        [],
        `no actor, no pack, no placement, no talk: ${paths.join(", ")}`,
      );
      const day = c.outputs["patches/schedule-0.json"] as { target: string };
      assert.ok(day.target.includes("Npc_Test_Carpenter"), `the game actor's own schedule file: ${day.target}`);
      const plan = JSON.stringify(c.plan);
      assert.ok(plan.includes('"placement":"00a1b2c3d4e5f608"'), `at its game placement: ${plan}`);
      // (its own talk kept: copied by Longshot where it has the copy, and nothing refused; else refused where it would
      // not answer)
      const copied = longshot.has("content.schedule.copyTalk" as Parameters<typeof longshot.has>[0]);
      assert.equal(
        plan.includes('"keepTalk":true'),
        !copied,
        `copied: ${copied}; keepTalk only without the copy: ${plan}`,
      );
      assert.ok(
        plan.includes("Npc_Test_Carpenter_Name") && plan.includes("Old Mutoh"),
        "its name: the game's own label",
      );
      assert.ok(!plan.includes("Npc_Test_Passer"), "the passer is named by its file and nothing of it is declared");
      assert.ok(
        said(game).some((l) => /2 of the game's own taken \(1 with a day of ours\)/.test(l)),
        said(game).join(" | "),
      );
      assert.deepEqual(
        said(game).filter((l) => /fault|rror/.test(l)),
        [],
      );
      assert.deepEqual(game.faults, []);
    },
  "takes: a taken character is told where Link is, as the game has it: its own actor in its map": async (
    game: FakeGame,
    assert,
  ) => {
    await village(game);
    if (game.content?.error)
      game.skip("this Longshot cannot keep a game character's own talk: the fixture's day is refused");
    // (heard as the scenes mod hears it: the mod's event "here", told at each change; the fixture campaign's entry says
    // it in its own log)
    const heard = (): string | undefined =>
      (game.mod("test/fixture-taken") as FakeGame | undefined)?.logs
        .map((l) => l.text)
        .filter((l) => l.startsWith("heard here: "))
        .at(-1);
    game.enterMap("TestVillage_Child", { timeOfDay: 9 });
    await game.frames(4);
    assert.equal(heard(), undefined, "none listed yet: nothing told");
    game.setActor("the-passer", { file: "Npc_Test_Passer", position: { x: 7, y: 0, z: 6 } });
    game.setActor("the-carpenter", { file: "Npc_Test_Carpenter", position: { x: 4, y: 0, z: 10 } });
    await game.frames(4);
    assert.equal(heard(), "heard here: carpenter,passer", "both, by their NPC ids");
    assert.equal(game.actorWrites.length, 0, "nothing of them is written");
    assert.equal(game.spawned.ended.length, 0, "none taken away");
    // (in another map, or the other age's file, they are not here)
    game.enterMap("TestVillage_Adult", { age: "adult", timeOfDay: 9 });
    await game.frames(4);
    assert.equal(heard(), "heard here: none", "the other age's file: not here");
    assert.deepEqual(game.faults, []);
  },
  "takes: truly alone (no flags, items, maps, minigames, start, shops, quests or dialogs mod): a taken character's name and day are declared, no fault":
    async (game: FakeGame, assert) => {
      await village(game, true);
      const error = game.content?.error ?? null;
      if (error !== null) {
        assert.ok(/needs a dialog .*no content\.schedule\.keepTalk/.test(error), error);
        return;
      }
      assert.deepEqual(game.content!.results.map((r) => r.kind).sort(), ["path", "schedule", "text"]);
      assert.ok(said(game).includes("npcs: started"), said(game).join(" | "));
      assert.ok(
        said(game).some(
          (l) => l === "flags is not here: an action's while, a reaction's set is off" || / is not here: /.test(l),
        ),
      );
      assert.deepEqual(game.faults, []);
    },
  "Take this one (the debug page): the character Link looks at, as an npc.json that takes it at its nearest placement, and its dialog's skeleton":
    async (game: FakeGame, assert) => {
      // (the game's map places the smith twice, and an anchor: his placement is the one nearest to where he stands;
      // given before the game starts)
      game.contentData({
        placements: {
          TestVillage_Child: [
            { id: "00000000000000a1", actor: "Npc_Test_Smith", position: [40, 0, 0] },
            { id: "00000000000000a2", actor: "Npc_Test_Smith", position: [4, 0, 9] },
            { id: "00000000000000b1", actor: "AnchorAction1", position: [4, 0, 10] },
          ],
        },
      });
      await village(game);
      if (game.content?.error)
        game.skip("this Longshot cannot keep a game character's own talk: the fixture's day is refused");
      game.enterMap("TestVillage_Child", { timeOfDay: 9 });
      game.setActor("the-smith", { file: "Npc_Test_Smith", position: { x: 4, y: 0, z: 10 } });
      game.setActor("a-pot", { file: "Obj_Test_Pot", position: { x: 1, y: 0, z: 1 } });
      game.ui.openDebug(game.manifest.id);
      await game.frames(2);
      const take = async (): Promise<string[]> => {
        game.ui.activate(game.ui.find({ kind: "Pressable", label: "Take this one" }));
        await game.frames(3);
        return said(game).filter((l) => l.startsWith("npc take: "));
      };
      assert.ok(
        (await take()).length === 0 &&
          game.ui.findAll({ kind: "Text" }).some((t) => /Navi attends to no one/.test(String(t.text))),
        "no one looked at: said so, nothing logged",
      );
      game.setAttention("the-smith");
      const lines = await take();
      // (a fake game from before its read.placements answered the test's maps: Longshot's mapmaking-toolbox fix)
      if (lines.at(-1)?.includes('the game has no map "TestVillage_Child"'))
        game.skip("this Longshot's fake game answers no read.placements");
      assert.deepEqual(lines.slice(0, 2), [
        'npc take: data/npcs/test-smith/npc.json {"format":"npc/3","id":"test-smith","takes":{"actor":"Npc_Test_Smith","map":"TestVillage","placement":"00000000000000a2"},"age":"child"}',
        'npc take: data/npcs/test-smith/dialog.json {"format":"dialog/2","id":"test-smith","npc":"test-smith","triggers":[{"id":"everyday","inquiries":["(its words)"]}]}',
      ]);
      assert.ok(lines[2]?.includes("places Npc_Test_Smith 2 times"), lines.join(" | "));
      // (what it writes is a file the NPCs read: taken where it stands, nothing of it changed)
      const json = JSON.parse(lines[0].replace(/^npc take: \S+ /, "")) as Json;
      const npc = readNpcFile("npcs/test-smith/npc.json", json);
      assert.deepEqual([npc.takes?.placement, ownDay(npc), npc.renamed], ["00000000000000a2", true, undefined]);
      game.setAttention("a-pot");
      assert.ok(
        (await take()).at(-1)?.includes("Obj_Test_Pot is not one of the game's characters"),
        "a pot is no character",
      );
      assert.deepEqual(game.faults, []);
    },
  "Take this one: the placement taken is of the map's static file, where a day, a place or a change can be given; one in the dynamic file alone is said":
    (_game: FakeGame, assert) => {
      const actor = "Npc_Test_001";
      const at = { x: 0, z: 0 };
      const placed = [
        {
          id: "00000000000000d1",
          actor,
          layer: "dynamic",
          file: "Banc/TestVillage/TestVillage_Child_Dynamic.bcett.byml.zs",
          position: [1, 0, 0],
        },
        {
          id: "00000000000000a5",
          actor,
          layer: "static",
          file: "Banc/TestVillage/TestVillage_Child_Static.bcett.byml.zs",
          position: [9, 0, 0],
        },
      ] as const;
      const both = takeOne(actor, at, "TestVillage_Child", "child", placed);
      assert.ok(!("why" in both), JSON.stringify(both));
      assert.equal(
        (both as { npc: { takes: { placement: string } } }).npc.takes.placement,
        "00000000000000a5",
        "the static one, though farther",
      );
      const dynamicOnly = takeOne(actor, at, "TestVillage_Child", "child", [placed[0]]);
      assert.ok(!("why" in dynamicOnly), JSON.stringify(dynamicOnly));
      assert.ok(
        (dynamicOnly as { notes: readonly string[] }).notes.some((n) => /dynamic file/.test(n)),
        JSON.stringify(dynamicOnly),
      );
    },
} satisfies Tests);
