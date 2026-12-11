// A dialog of a character the game placed, taken where it stands (npc/3 `takes`): its talk is a flow of this mod's, given
// the character where the game placed it (changeActor's `talk`: the row in place of its own in its schedule file), with
// or without the NPCs mod; it starts with the character turning to Link unless the dialog says `"turn": false`. Over a
// campaign of the tests' (test/fixture-taken: a smith who turns, a guard who does not) and the reader's refusals: what
// needs the taken character's day (`when.at`) asks for the NPCs mod; what the game does not tell of it (`going`) is
// refused; an item shown (the smith's letter) gives him his show in place of his own, and a dialog that answers none
// (the guard's) leaves the game's show as it is; `turn` is for a taken character only. On a Longshot without changeActor's talk the dialogs are read
// and their talk not given, said by name.

import * as longshot from "longshot";
import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { type Json, anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { readDialogs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { SHOW_DONOR, showRow, talkRow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { presentNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import { absent } from "./absent.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const SIBLINGS = ["flags", "items", "maps", "minigames", "npcs", "quests", "shops"] as const;
const STAND: { [s: string]: object } = {
  flags: { all: () => ({}), set: () => true },
  maps: { laid: () => null, music: () => false },
};
const talks = () => (longshot as { has?: (f: string) => boolean }).has?.("content.changeActor.talk") === true;
/** Whether this Longshot's flow patches take a vector param: the smith's whole body turns, else his head. */
const body = () => (longshot as { has?: (f: string) => boolean }).has?.("content.patch.vector") === true;

/** The mod over the fixture, every sibling stood in but those named absent; started (or refused: `game.content.error`). */
async function village(game: FakeGame, ...without: (keyof typeof MODS)[]): Promise<void> {
  // (with every sibling there, no hasMod is needed: on a Longshot from before it, the tests with all of them run too)
  if (without.length) absent(game, ...without);
  for (const s of SIBLINGS) if (!without.includes(s)) game.fakeMod(MODS[s], { exports: (STAND[s] ?? {}) as never });
  game.addMod("test/fixture-taken");
  await game.start();
  await game.frames(1).catch(() => {});
  for (let n = 0; n < 240 && !game.content?.error && !said(game).some((l) => /; started$/.test(l)); n++)
    await game.frames(1).catch(() => {});
}

type Decl = { kind: string; def: { target?: string; actor?: string; talk?: string; gameParams?: unknown } };
const decls = (game: FakeGame): Decl[] => (game.content?.plan as { decls?: Decl[] } | undefined)?.decls ?? [];

/** The flow patch made for the NPC's talk, as JSON text ("" when there is none). */
function flowOf(game: FakeGame, npc: string): string {
  const d = decls(game).find((x) => x.kind === "patch" && (x.def.target ?? "").endsWith(`/${talkRow(npc)}.bfevfl.zs`));
  return d ? JSON.stringify(d.def) : "";
}

type Assert = {
  equal(a: unknown, b: unknown, m?: string): void;
  ok(v: unknown, m?: string): void;
  deepEqual(a: unknown, b: unknown, m?: string): void;
};

/** The fixture's two talks made and given (or, on a Longshot without changeActor's talk, made and said not given). */
function given(game: FakeGame, assert: Assert): void {
  assert.equal(game.content?.error ?? null, null);
  const smith = flowOf(game, "smith");
  const guard = flowOf(game, "guard");
  assert.ok(smith && guard, "each taken character's talk is a flow of the mod's");
  // (his talk's entry point starts at the turn, then goes on to what he says)
  const ops = (
    JSON.parse(smith) as {
      flow: {
        op: string;
        id: string;
        action?: string;
        params?: { [k: string]: unknown };
        to?: string;
        next?: string;
      }[];
    }
  ).flow;
  const start = ops.find((o) => o.op === "entry" && o.id === "Start");
  const turn = ops.find((o) => o.id === start?.to);
  assert.ok(turn && turn.next, `the smith's talk starts at his turn to Link, then his words: ${JSON.stringify(start)}`);
  if (body()) {
    assert.equal(turn!.action, "EventNPCTurnToTarget", "his whole body turns to Link, the game's talks' own turn");
    assert.deepEqual(
      [
        turn!.params?.Target,
        turn!.params?.WorldPos,
        turn!.params?.PosOffset,
        turn!.params?.IsWaitEnd,
        turn!.params?.IsConfront,
      ],
      [2, [0, 0, 0], [0, 0, 0], true, true],
      "to the player (Target 2), its vectors given, waited for, ending face to face (IsConfront)",
    );
    assert.ok(!said(game).some((l) => /turns a taken character's head/.test(l)), "no fallback said");
  } else {
    assert.equal(
      turn!.action,
      "EventTriggerLookAtObject",
      "his head turns to Link (no vector params on this Longshot)",
    );
    assert.equal(turn!.params?.Target, 2);
    assert.ok(
      said(game).some((l) =>
        /turns a taken character's head to Link, not its body \(no content\.patch\.vector\): smith$/.test(l),
      ),
      said(game).join(" | "),
    );
  }
  assert.ok(
    !/EventTriggerLookAtObject|EventNPCTurnToTarget/.test(guard),
    "the guard keeps facing his post (turn: false)",
  );
  if (!talks()) {
    assert.ok(
      said(game).some((l) => /no content\.changeActor\.talk\): smith's dialog \(Npc_Test_Smith\) is not said/.test(l)),
      said(game).join(" | "),
    );
    return;
  }
  const changed = decls(game)
    .filter((d) => d.kind === "changeActor")
    .map((d) => [d.def.actor, d.def.talk, d.def.gameParams]);
  assert.deepEqual(
    changed,
    [
      ["Npc_Test_Guard", talkRow("guard"), undefined],
      [
        "Npc_Test_Smith",
        talkRow("smith"),
        {
          ShowItemReplaceEventParam: {
            from: SHOW_DONOR,
            set: {
              "ShowItemReplaceEventParamList/0/EventName": `Work/Event/EventSetting/${showRow("smith")}.engine__event__EventSettingParam.gyml`,
            },
          },
        },
      ],
    ],
    `each given its talk where the game placed it; the smith his show too (he answers a letter shown), the guard keeps the game's: ${JSON.stringify(decls(game).map((d) => d.kind))}`,
  );
  const show = decls(game).find(
    (x) => x.kind === "patch" && (x.def.target ?? "").endsWith(`/${showRow("smith")}.bfevfl.zs`),
  );
  assert.ok(
    show && JSON.stringify(show.def).includes("letter"),
    "the smith's show: a flow of the mod's with his letter trigger",
  );
  assert.ok(
    !decls(game).some((x) => x.kind === "patch" && (x.def.target ?? "").endsWith(`/${showRow("guard")}.bfevfl.zs`)),
    "no show for the guard",
  );
  assert.ok(
    said(game).includes("dialogs: smith answers Item_TestLetter shown in place of Npc_Test_Smith's own show"),
    said(game).join(" | "),
  );
  // (the talk is a patch of the schedule file alone; the smith's show his own game parameter table, in his pack: the
  // guard, who answers nothing shown, has none)
  assert.deepEqual(
    Object.keys(game.content!.outputs)
      .filter((k) => k.startsWith("packs/"))
      .sort(),
    ["packs/Npc_Test_Smith.txt", "packs/Npc_Test_Smith/param-ShowItemReplaceEventParam.json"],
  );
  assert.ok(
    said(game).some((l) => /2 dialogs read; 2 NPCs' talks made, 2 of the game's characters given theirs/.test(l)),
    said(game).join(" | "),
  );
}

const FILE = "npcs/smith/dialog.json";
const smith = (more: object = {}) =>
  readNpcFile("npcs/smith/npc.json", {
    format: "npc/3",
    id: "smith",
    takes: { actor: "Npc_Test_Smith", map: "TestVillage", placement: "00a1b2c3d4e5f611" },
    age: "child",
    ...more,
  } as unknown as Json);
const keeper = () =>
  readNpcFile("npcs/smith/npc.json", {
    format: "npc/2",
    id: "smith",
    name: "Smith",
    look: "Npc_Test_Smith",
    age: "child",
    day: [{ id: "forge", map: "TestVillage", go: [0, 0, 0] }],
  } as unknown as Json);
const HELLO = { id: "hello", inquiries: ["Hello."] };
/** What the smith's dialog of these triggers (and fields) is refused for ("read" when it is not). */
function asked(npc: ReturnType<typeof smith>, triggers: object[], more: object = {}): string {
  anchoredAtData();
  try {
    readDialogs(
      { npcs: [npc], quests: [] },
      () => JSON.stringify({ format: "dialog/2", id: "smith", npc: "smith", triggers: [...triggers, HELLO], ...more }),
      () => true,
      () => [FILE],
    );
  } catch (e) {
    return String((e as Error).message ?? e);
  }
  return "read";
}

export default {
  "taken, with no NPCs mod: the game's characters' dialogs are read and given them; the smith turns to Link, the guard does not":
    {
      fake: true,
      run: async (game: FakeGame, assert) => {
        await village(game, "npcs");
        given(game, assert);
        assert.ok(
          said(game).includes(
            "npcs is not here: the new characters' talks (a character of the game's taken talks all the same) is off",
          ),
          said(game).join(" | "),
        );
        assert.ok(said(game).includes("dialogs: 2 dialogs; started"), said(game).join(" | "));
        assert.deepEqual(game.faults, []);
      },
    },
  "taken, with the NPCs mod: the same talks": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await village(game);
      given(game, assert);
      assert.ok(said(game).includes("dialogs: 2 dialogs; started"), said(game).join(" | "));
      assert.deepEqual(game.faults, []);
    },
  },
  "taken: Link by the smith (the game's own actor) picks his trigger: his first words": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await village(game, "npcs");
      if (game.content?.error) return assert.equal(game.content.error, null);
      // (the dialogs by file: the guard's post k = 0, the smith's first words k = 1, his everyday ones k = 2; the fake game
      // has no flag list: the say flags made as the game's list would hold them)
      const flag = (k: number) => game.flag(`${MODS.dialogs}:Say${k}`);
      for (const k of [0, 1, 2]) game.setFlag(`${MODS.dialogs}:Say${k}`, 0);
      game.enterMap("TestVillage_Child", { timeOfDay: 9 });
      game.setActor("the-smith", { file: "Npc_Test_Smith", position: { x: 4, y: 0, z: 10 } });
      game.setPlayer({ position: { x: 40, y: 0, z: 10 } });
      await game.frames(30);
      assert.deepEqual([flag(0), flag(1), flag(2)], [0, 0, 0], "away from him: nothing to say");
      game.setPlayer({ position: { x: 4.5, y: 0, z: 10 } });
      await game.frames(20);
      assert.deepEqual([flag(0), flag(1), flag(2)], [0, 1, 0], "by him: his first words");
      assert.equal(game.actorWrites.length, 0, "nothing of him is written");
      assert.deepEqual(game.faults, []);
    },
  },
  "taken: what needs its day asks for the NPCs mod; going is refused, an item shown read; turn is a taken character's":
    {
      fake: true,
      run: async (game: FakeGame, assert) => {
        await village(game, "npcs");
        assert.equal(
          asked(smith(), [{ id: "work", when: { at: "forge" }, inquiries: ["Busy."] }]),
          `${FILE} at triggers[0].when.at: asks for the action "forge" of smith's day (its "day", which the NPCs mod gives the character): the npcs mod (${MODS.npcs}) is not in this game`,
        );
        assert.equal(
          asked(smith(), [{ id: "walk", when: { going: "forge" }, inquiries: ["Coming."] }]),
          `${FILE} at triggers[0].when.going: smith is a character of the game's (its "takes"): the game walks it and does not say where it is going; "at" holds once it is there`,
        );
        assert.equal(
          asked(smith(), [{ id: "look", when: { shown: "Item_Bottle" }, inquiries: ["A bottle."] }]),
          "read",
          "an item shown to a taken character: answered (its show given with its talk)",
        );
        assert.equal(asked(smith(), [], { turn: false }), "read");
        assert.ok(/at turn: is true or false/.test(asked(smith(), [], { turn: "no" })));
      },
    },
  "taken, with the NPCs mod: an action of its day holds by the hour; turn on a new character is refused": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      await village(game);
      const day = smith({
        day: [
          { id: "forge", at: "6:00", go: [1, 0, 2] },
          { id: "home", at: "20:00", go: [8, 0, 2] },
        ],
      });
      assert.equal(asked(day, [{ id: "work", when: { at: "forge" }, inquiries: ["Busy."] }]), "read");
      assert.ok(
        /at triggers\[0\]\.when\.at: smith's day has no action "nap"/.test(
          asked(day, [{ id: "work", when: { at: "nap" }, inquiries: ["Zz."] }]),
        ),
      );
      assert.equal(
        asked(keeper(), [], { turn: false }),
        `${FILE} at turn: smith is a new character (its "look"): its talk turns it to Link already; "turn" is for a character of the game's taken ("takes")`,
      );
    },
  },
  "taken: an actor sharing the character's schedule file (its talk given it too) is found by Link as the character": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      // (the game's Kokiri keeper and his `_ShortStock`: one schedule file, so one talk; the map places the variant)
      const keeper = readNpcFile("npcs/keeper/npc.json", {
        format: "npc/3",
        id: "keeper",
        takes: { actor: "Npc_Kokiri_001_Shop_Child", map: "TestVillage", placement: "00a1b2c3d4e5f613" },
        age: "child",
      } as unknown as Json);
      await game.start();
      game.enterMap("TestVillage_Child", { timeOfDay: 9 });
      game.setActor("the-keeper", { file: "Npc_Kokiri_001_Shop_Child_ShortStock", position: { x: 4, y: 0, z: 10 } });
      game.setPlayer({ position: { x: 4.5, y: 0, z: 10 } });
      await game.frames(1);
      const here = presentNow([keeper]);
      assert.deepEqual(
        here.map((p) => [p.npc.id, p.at.x, p.key !== null]),
        [["keeper", 4, true]],
        "the variant is the keeper here: his talk's trigger picked by him, its sound played on him",
      );
    },
  },
} satisfies Tests;
