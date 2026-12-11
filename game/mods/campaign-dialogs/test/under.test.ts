// A dialog of a character the game placed, said only under a flag (the dialog's `while`): its talk (and a keeper's sale
// in it) is given the character under that flag (Longshot's changeActor `when`), its own whole game talk answering
// while the flag is clear: a shop keeper keeps his shop then, so no loss is said. Over a campaign of the tests'
// (test/fixture-under: a keeper taken, a stand of ours sold in his talk while the campaign's :stand-open is set): the
// campaign's flag is stood for by a content flag of this mod's (`Under<d>`), kept equal to it in play; a game flag is
// passed as written. The reader's refusals: `while` on a new character, a flag that is no flag's name. On a Longshot
// without changeActor's `when`, the dialog is not given (the game's talk kept), said by name.

import * as longshot from "longshot";
import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { type Json, anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readDialogs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import { readDialogFile, underReads } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { talkRow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { lostWithTalk } from "../src/game-talks.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const SIBLINGS = ["items", "maps", "minigames", "npcs", "quests", "shops"] as const;
const STAND: { [s: string]: object } = { maps: { laid: () => null, music: () => false } };
const has = (f: string) => (longshot as { has?: (f: string) => boolean }).has?.(f) === true;
const KEEPER = "Npc_Test_001_Shop_Child";

type Decl = { kind: string; def: { id?: string; target?: string; actor?: string; talk?: string; when?: string } };
const decls = (game: FakeGame): Decl[] => (game.content?.plan as { decls?: Decl[] } | undefined)?.decls ?? [];

/** The mod over the fixture, every sibling stood in (the flags mod's by a table the test sets), started, in play. */
async function stand(game: FakeGame) {
  const flags: { [name: string]: number } = {};
  const mod = game.fakeMod(MODS.flags, {
    exports: { all: () => ({ ...flags }), set: (name: string, value: number) => ((flags[name] = value), true) },
  });
  for (const s of SIBLINGS) game.fakeMod(MODS[s], { exports: (STAND[s] ?? {}) as never });
  game.addMod("test/fixture-under");
  await game.start();
  for (let n = 0; n < 240 && !game.content?.error && !said(game).some((l) => /; started$/.test(l)); n++)
    await game.frames(1).catch(() => {});
  return {
    async play() {
      game.loadSlot(0);
      mod.emit("reset", { flags: {} });
      game.enterMap("TestVillage", { timeOfDay: 9 });
      await game.frames(5);
    },
    flag(name: string, value: number) {
      flags[name] = value;
      mod.emit("changed", { name, value });
    },
  };
}

const FILE = "npcs/keeper/dialog.json";
const taken = () =>
  readNpcFile("npcs/keeper/npc.json", {
    format: "npc/3",
    id: "keeper",
    takes: { actor: KEEPER, map: "TestVillage", placement: "00a1b2c3d4e5f613" },
    age: "child",
  } as unknown as Json);
const copy = () =>
  readNpcFile("npcs/keeper/npc.json", {
    format: "npc/2",
    id: "keeper",
    name: "Keeper",
    look: KEEPER,
    age: "child",
    day: [{ id: "stall", map: "TestVillage", go: [0, 0, 0] }],
  } as unknown as Json);
/** What the keeper's dialog of these fields is refused for ("read" when it is not). */
function asked(npc: ReturnType<typeof taken>, more: object): string {
  anchoredAtData();
  try {
    readDialogs(
      { npcs: [npc], quests: [] },
      () =>
        JSON.stringify({
          format: "dialog/2",
          id: "keeper",
          npc: "keeper",
          triggers: [{ id: "hello", inquiries: ["Hello."] }],
          ...more,
        }),
      () => true,
      () => [FILE],
    );
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
}

export default {
  "a shop keeper of the game's given a dialog with a sale under a campaign flag: given it under the flag stood for, his shop not said lost":
    {
      fake: true,
      run: async (game: FakeGame, assert) => {
        await stand(game);
        assert.equal(game.content?.error ?? null, null, String(game.content?.error));
        const changed = decls(game).filter((d) => d.kind === "changeActor");
        if (!has("content.changeActor.talk")) return;
        if (!has("content.changeActor.when")) {
          assert.deepEqual(changed, [], "not given: the game's talk kept");
          assert.ok(
            said(game).includes(
              `dialogs: this Longshot cannot give a talk under a flag (no content.changeActor.when): keeper's dialog (${KEEPER}) is not said, its game talk kept`,
            ),
            said(game).join(" | "),
          );
          return;
        }
        assert.deepEqual(
          changed.map((d) => [d.def.actor, d.def.talk, d.def.when]),
          [[KEEPER, talkRow("keeper"), ":Under0"]],
          "his talk ours under the mod's flag that stands for :stand-open",
        );
        assert.ok(
          decls(game).some((d) => d.kind === "flag" && d.def.id === "Under0"),
          `the stand-in flag declared, a bool of this mod's: ${JSON.stringify(
            decls(game)
              .filter((d) => d.kind === "flag")
              .map((d) => d.def.id),
          )}`,
        );
        // (the sale is in his talk's flow, as without a flag: the stand's offer asked in it)
        const flow = decls(game).find(
          (x) => x.kind === "patch" && (x.def.target ?? "").endsWith(`/${talkRow("keeper")}.bfevfl.zs`),
        );
        assert.ok(
          flow && JSON.stringify(flow.def).includes("shop_stand_"),
          `the keeper's talk sells the stand: ${flow ? "" : "no flow"}`,
        );
        assert.deepEqual(
          game.logs.filter((l) => / is a shop keeper: /.test(l.text)).map((l) => l.text),
          [],
          "his shop is his own while the flag is clear: no loss said",
        );
        assert.ok(
          said(game).includes(
            `dialogs: keeper's dialog is said while :stand-open is set; ${KEEPER}'s own game talk while it is clear`,
          ),
          said(game).join(" | "),
        );
        assert.deepEqual(game.faults, []);
      },
    },

  // (fake only: the game's flags are the fake game's table)
  "the campaign's flag a dialog is said under is stood for in the game's flags, kept equal to it in play": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      const t = await stand(game);
      if (game.content?.error) return assert.equal(game.content.error, null);
      if (!has("content.changeActor.when")) return;
      await t.play();
      game.setFlag(`${MODS.dialogs}:Under0`, 0, { kind: "bool" });
      await game.frames(30);
      assert.equal(game.flag(`${MODS.dialogs}:Under0`), 0, "clear: not set");
      t.flag(":stand-open", 1);
      await game.frames(30);
      assert.equal(game.flag(`${MODS.dialogs}:Under0`), 1, `set as the campaign's is: ${said(game).join(" | ")}`);
      t.flag(":stand-open", 0);
      await game.frames(30);
      assert.equal(game.flag(`${MODS.dialogs}:Under0`), 0, "and cleared with it");
      assert.deepEqual(game.faults, []);
    },
  },

  "while: the campaign's flag read by the mod's own, a game flag as written; refused on a new character and for a name no flag has":
    {
      fake: true,
      run: async (game: FakeGame, assert) => {
        // (every sibling there: a new character's dialog is the NPCs mod's to say)
        await stand(game);
        const d = (w: string) =>
          readDialogFile(FILE, {
            format: "dialog/2",
            id: "keeper",
            npc: "keeper",
            while: w,
            triggers: [{ id: "hello", inquiries: ["Hello."] }],
          } as unknown as Json);
        assert.equal(
          underReads(d(":stand-open"), 3),
          ":Under3",
          "the campaign's flag: this mod's content flag that stands for it, by the dialog's place",
        );
        assert.equal(
          underReads(d("Event.KokiriShopClosed"), 3),
          "Event.KokiriShopClosed",
          "one of the game's: read by the talk's flow as written",
        );
        assert.equal(asked(taken(), { while: ":stand-open" }), "read");
        assert.ok(
          /at while: keeper is a new character \(its "look"\): its talk is this dialog alone; "while" is for a character of the game's taken/.test(
            asked(copy(), { while: ":stand-open" }),
          ),
          asked(copy(), { while: ":stand-open" }),
        );
        assert.ok(/at while/.test(asked(taken(), { while: "not a flag" })), asked(taken(), { while: "not a flag" }));
        assert.ok(/at while/.test(asked(taken(), { while: 1 })), asked(taken(), { while: 1 }));
      },
    },

  'a keeper given a dialog with no flag is warned of with the way to keep his shop: a flag ("while")': (
    _game: FakeGame,
    assert,
  ) => {
    assert.equal(
      lostWithTalk("keeper", KEEPER),
      `dialogs: keeper (${KEEPER}) is a shop keeper: our dialog replaces its whole game talk, so its shop (its game talk opens it) is lost while the campaign is played; to keep it, say the dialog under a flag ("while")`,
    );
    // (the game's log keeps a line's first 255 characters: the longest keeper's name of the game's in full)
    assert.ok(lostWithTalk("a-keeper-of-twenty", "Npc_Kokiri_001_Shop_Child_ShortStock")!.length <= 255);
  },
} satisfies Tests;
