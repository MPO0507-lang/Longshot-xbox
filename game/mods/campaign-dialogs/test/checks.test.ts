// What the dialogs' reader and catalog refuse (the package's dialogs/dialog.ts and dialogs/catalog.ts), over one
// dialog file of the test's own (npcs/diver/dialog.json, its text the test's each time): a mistake a mapmaker can
// make is said when the data is read, naming the file and the field, never found in play. Game-free: no campaign.

import type { FakeGame, Tests } from "longshot/testing";

import { type Json, anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { assumeSiblings } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/siblings.js";
import { readDialogs } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/catalog.js";
import { type Moment, pick, readDialogFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { readNpcFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";

const diver = (talk?: { [k: string]: string }) =>
  readNpcFile("npcs/diver/npc.json", {
    format: "flame.npc/2",
    id: "diver",
    name: "Nessa",
    look: "Npc_Zora_002",
    age: "child",
    day: [{ id: "pool", map: "TestDomain", go: [0, 0, 0] }],
    ...(talk ? { talk } : {}),
  } as unknown as Json);
const QUESTS = [{ id: "nessas-secret", steps: [{ id: "the-ice-secret", npc: "diver" }] }];
const ITEMS = [{ tiers: [{ id: "pearl" }, { id: "ember-blade-1" }] }];
const STEP = { id: "the-secret", when: { step: "nessas-secret/the-ice-secret" }, inquiries: ["A secret."] };
const HELLO = { id: "hello", inquiries: ["Hello."] };

/** The fixture's dialog file read as `dialog` (its triggers, or the whole of it) says, checked as the catalog does. */
function read(
  dialog: { [k: string]: unknown } | readonly unknown[],
  npc = diver(),
  items: typeof ITEMS | null = ITEMS,
) {
  const whole = Array.isArray(dialog)
    ? { format: "flame.dialog/2", id: "diver", npc: "diver", triggers: dialog }
    : dialog;
  // (as the dialogs submod reads: anchored at the campaign's data folder)
  anchoredAtData();
  // (read with no game started: the mods a dialog asks for (the NPCs, quests, items, minigames) are taken as there)
  assumeSiblings("all");
  return readDialogs(
    { npcs: [npc], quests: QUESTS, ...(items ? { items } : {}) },
    () => JSON.stringify(whole),
    () => true,
    () => [FILE],
  );
}

const FILE = "npcs/diver/dialog.json";

export default {
  "a dialog as it should be reads; its id is its folder's name": (_game: FakeGame, assert) => {
    assert.equal(read([STEP, HELLO]).length, 1);
    assert.throws(
      () => read({ format: "flame.dialog/2", id: "smith", npc: "diver", triggers: [STEP, HELLO] }),
      /id.*folder's name: "diver", not "smith"/,
    );
  },
  "an item named in lower case is a tier of the campaign's: a mistyped one is refused where it is written": (
    _game: FakeGame,
    assert,
  ) => {
    const having = (when: object, does?: object) => [
      STEP,
      { id: "x", when, inquiries: ["X."], ...(does ? { does } : {}) },
      HELLO,
    ];
    assert.equal(
      read(
        having({
          has: { pearl: 1 },
          lacks: ["ember-blade-1", "Item_Shield_Deku"],
          wearing: ["Armor_Child_Mask_Keaton"],
        }),
      ).length,
      1,
      "the campaign's tiers, the game's own names",
    );
    assert.throws(() => read(having({ has: { "ember-blad-2": 1 } })), /when.*has.*"ember-blad-2" is no tier/);
    assert.throws(() => read(having({ lacks: ["perl"] })), /lacks.*"perl" is no tier/);
    assert.throws(() => read(having({ wearing: ["tux-msk"] })), /wearing.*"tux-msk" is no tier/);
    assert.throws(() => read(having({ shown: "perl" })), /shown.*"perl" is no tier/);
    assert.throws(() => read(having({}, { gives: [{ item: "embr" }] })), /gives.*"embr" is no tier/);
    // (a reader that was not given the items checks none: the campaign's own page reads the dialogs so)
    assert.equal(read(having({ lacks: ["perl"] }), diver(), null).length, 1);
  },
  "an NPC's show answers one item; a round's prize has no uses": (_game: FakeGame, assert) => {
    const shown = (item: string, id: string) => ({ id, when: { shown: item }, inquiries: ["Oh!"] });
    assert.equal(
      read([STEP, shown("pearl", "a"), { ...shown("pearl", "b"), when: { shown: "pearl", flags: [":seen"] } }, HELLO])
        .length,
      1,
      "two triggers on one item, told apart by a flag",
    );
    assert.throws(
      () => read([STEP, shown("pearl", "a"), shown("ember-blade-1", "b"), HELLO]),
      /answers 2 items shown \(pearl, ember-blade-1\)/,
    );
    const host = diver({ minigame: "ember-pool-dive" });
    const ASK = { id: "ask", inquiries: ["A dive?"], ask: { yes: "Yes", no: "No" } };
    const won = (more: object) => [
      { id: "won", when: { won: "ember-pool-dive", prize: 1 }, inquiries: ["Well dived!"], ...more },
      STEP,
      ASK,
    ];
    assert.equal(read(won({}), host).length, 1);
    assert.throws(() => read(won({ uses: 1 }), host), /uses.*each time it is won/);
  },
  "an NPC that sells or hosts in its talk has the dialog its talk needs": (_game: FakeGame, assert) => {
    const ASK = { id: "ask", inquiries: ["A dive?"], ask: { yes: "Yes", no: "No" } };
    assert.equal(read([STEP, ASK], diver({ minigame: "ember-pool-dive" })).length, 1);
    assert.throws(
      () => read([STEP, HELLO], diver({ minigame: "ember-pool-dive" })),
      /hosts "ember-pool-dive".*one of its triggers asks/,
    );
    // (a question on a quest step is the step's sale: no round follows it)
    assert.throws(
      () => read([{ ...STEP, ask: { yes: "Yes", no: "No" } }, HELLO], diver({ minigame: "ember-pool-dive" })),
      /one of its triggers asks/,
    );
    // (a keeper with no dialog at all: another NPC's file is the fixture's only one)
    const keeper = readNpcFile("npcs/keeper/npc.json", {
      format: "flame.npc/2",
      id: "keeper",
      name: "Keeper",
      look: "Npc_Test",
      age: "child",
      day: [{ map: "TestDomain", go: [0, 0, 0] }],
      talk: { shop: "goron-stall" },
    } as unknown as Json);
    assumeSiblings("all");
    assert.throws(
      () =>
        readDialogs(
          { npcs: [diver(), keeper], quests: QUESTS },
          () => JSON.stringify({ format: "flame.dialog/2", id: "diver", npc: "diver", triggers: [STEP, HELLO] }),
          () => true,
          () => [FILE],
        ),
      /keeper\/dialog\.json: keeper sells "goron-stall" in its talk.*has no dialog/,
    );
  },
  "hours: midnight is 0:00 or 24:00, nothing past it; from midnight to midnight the wrong way round is refused": (
    _game: FakeGame,
    assert,
  ) => {
    const hours = (h: unknown) =>
      readDialogFile("npcs/x/dialog.json", {
        format: "flame.dialog/2",
        id: "x",
        npc: "x",
        triggers: [{ id: "t", when: { hours: h }, inquiries: ["T."] }],
      } as unknown as Json).triggers[0].when.hours;
    assert.deepEqual(hours(["20:00", "6:00"]), [20, 6]);
    assert.deepEqual(hours([18, 0]), [18, 24], "to midnight");
    assert.deepEqual(hours(["24:00", 6]), [0, 6], "from midnight");
    assert.throws(() => hours(["24:30", 6]), /wants an hour/);
    assert.throws(() => hours([24, 0]), /two different hours/);
    assert.throws(() => hours([6, 6]), /two different hours/);
  },
  "a line's face (expression) is refused, saying why: the game's talk is an event, where no face of a mod's plays": (
    _game: FakeGame,
    assert,
  ) => {
    const faced = {
      id: "x",
      inquiries: [{ text: "Eek!", animation: "Act_Surprise_Wait", expression: "Face_Damage_St" }],
    };
    assert.throws(
      () => read([STEP, faced, HELLO]),
      /triggers\[1\]\.inquiries\[0\]\.expression: .*not shown yet.*in play only/,
    );
    const declined = {
      id: "y",
      inquiries: ["Dive?"],
      ask: { yes: "Yes", no: "No", declined: [{ text: "Oh.", expression: "Face_Sad" }] },
    };
    assert.throws(
      () => read([STEP, declined, HELLO]),
      /triggers\[1\]\.ask\.declined\[0\]\.expression: .*not shown yet/,
    );
    assert.equal(
      read([STEP, { id: "x", inquiries: [{ text: "Eek!", animation: "Act_Surprise_Wait" }] }, HELLO]).length,
      1,
      "its animation is the talk's own (ASName): read",
    );
  },
  "the order a talk tries its triggers in: a trigger on a quest step done now first, wherever it is; else the first that holds":
    (_game: FakeGame, assert) => {
      const d = readDialogFile(FILE, {
        format: "flame.dialog/2",
        id: "diver",
        npc: "diver",
        triggers: [{ id: "prize", when: { flags: [":won"] }, inquiries: ["You won!"] }, HELLO, STEP],
      } as unknown as Json);
      const at = (done: string[], won: boolean): Moment => ({
        done,
        waiting: [],
        flag: (f) => won && f === ":won",
        count: () => 0,
        hour: 12,
        at: null,
        going: null,
        held: () => 0,
        wears: () => false,
      });
      assert.deepEqual(
        pick(d, at([], true)).map((t) => t.id),
        ["prize"],
        "no step done: the first that holds, in the file's order",
      );
      assert.deepEqual(
        pick(d, at(["nessas-secret/the-ice-secret"], true)).map((t) => t.id),
        ["the-secret"],
        "a step done now: its trigger, before the ones above it",
      );
      assert.deepEqual(
        pick(d, at([], false)).map((t) => t.id),
        ["hello"],
      );
    },
} satisfies Tests;
