// The Progress and Collectibles pages' tests, on the fake game (Longshot.exe mod test game/mods/progress; cargo test -p
// modtool runs them too): the rows the pages draw from a catalog of the tests' own (src/view.ts, pure), and the pages in
// the menu's two slots. The catalog the game makes from the player's files is the progress crate's to test
// (game/crates/progress), the reads and writes api::services::progress_host's.

import type { ProgressHostCatalog, ProgressHostValues } from "longshot/progress-host";
import { OPTION_BYTES, STATES, areaCount, areaRows, chestLabel, fit, flagKey, groupKey, groupSections, groupTitle, keyOf, readable, stateText, totals,
  wholePick } from "../src/view.ts";

type Game = any;
type Assert = any;

const tr = (s: string) => `~${s}`;

const CAT: ProgressHostCatalog = {
  flags: [
    { kind: "enum", name: "Step_SageOfForest", chapter: 0 },
    { kind: "bool", name: "ForestTemple_OpenDoor" },
    { kind: "bool", name: "IsTreasureBoxOpen.77" },
    { kind: "bool", name: "IsTreasureBoxOpen.78" },
    { kind: "bool", name: "ForestTemple_IsInBattle" },
    { kind: "bool64", name: "" },
    { kind: "bool64", name: "" },
    { kind: "bool64", name: "" },
    { kind: "int", name: "Counter" },
  ],
  chapters: [{ flag: 0, title: "Forest Temple Mysteries", steps: [
    { name: "NotReady" }, { name: "Ready", done: "Go to the forest.", next: "Find the temple." }, { name: "Complete", done: "Saved the sage." },
  ] }],
  groups: [
    { key: "forest_temple", label: "Forest Temple", name: "Waldtempel", side: false, steps: [{ chapter: 0, to: 2, from: 0 }],
      flags: [1, 8], chests: [0, 1], opens: [], rewards: [], shown: [4] },
    { key: "epona", label: "Epona", side: true, steps: [], flags: [], chests: [], opens: [], rewards: [], shown: [] },
  ],
  chests: [
    { flag: 2, item: "Item_Range_Bow", area: "ForestTemple", matters: true },
    { flag: 3, item: "TBox_Rupee_Red", area: "ForestTemple", matters: false },
  ],
  areas: [
    { folder: "ForestTemple", name: "Forest Temple", chests: [0, 1], placed: [{ flag: 5, kind: "skulltula", map: "ForestTemple" }] },
    { folder: "KokiriForest", name: "Kokiri Forest", chests: [], placed: [
      { flag: 6, kind: "heart", map: "KokiriForest_Child" }, { flag: 7, kind: "skulltula", map: "KokiriForest_Adult" },
    ] },
  ],
  items: { Item_Range_Bow: "Fairy Bow" },
};

const VALUES: ProgressHostValues = { flags: [1, 1, 1, 0, 0, 1, null, 0, 4], groups: [1, -1] };

export default {
  "a row's key names a whole part or a flag": async (_game: Game, assert: Assert) => {
    assert.deepEqual(keyOf(groupKey(3)), { group: 3 });
    assert.deepEqual(keyOf(flagKey(12)), { flag: 12 });
    assert.equal(keyOf("x:1"), null);
    assert.equal(keyOf("f:-1"), null);
    assert.equal(keyOf("g:1.5"), null);
  },

  "a whole part's pick: Done and Not done as picked, Part done the other way from where it is": async (_g: Game, assert: Assert) => {
    assert.equal(wholePick(1, 2), true);
    assert.equal(wholePick(1, 0), false);
    assert.equal(wholePick(0, 1), true, "from Not done, one step on is Done");
    assert.equal(wholePick(2, 1), false, "from Done, one step back is Not done");
    assert.equal(wholePick(-1, 1), true);
    assert.equal(stateText(1, tr), `~${STATES[1]}`);
    assert.equal(stateText(-1, tr), "", "not known: no value on the title");
  },

  "a group is titled by the game's name of it, else its label translated": async (_g: Game, assert: Assert) => {
    assert.equal(groupTitle(CAT.groups[0]!, tr), "Waldtempel");
    assert.equal(groupTitle(CAT.groups[1]!, tr), "~Epona");
  },

  "a group's rows: the whole part, its chapter's steps, its switches and chests, its other flags apart": async (_g: Game, assert: Assert) => {
    const [main, shown] = groupSections(CAT, VALUES, 0, tr);
    const rows = main!.items;
    assert.deepEqual(rows.map((r) => r.key), ["g:0", "f:0", "f:1", "f:8", "f:2", "f:3"]);
    const whole = rows[0] as any;
    assert.equal(whole.kind, "level");
    assert.equal(whole.value, 1, "part done");
    assert.deepEqual(whole.levels, STATES.map((s) => `~${s}`));
    const step = rows[1] as any;
    assert.equal(step.label, "Forest Temple Mysteries");
    assert.deepEqual(step.levels, ["0. NotReady", "1. Go to the forest.", "2. Saved the sage."]);
    assert.equal(step.value, 1);
    assert.equal(step.help, "Find the temple.", "what to do next, at the step it is at");
    assert.equal(rows[2]!.label, "Forest Temple · Open Door", "a switch named in words");
    assert.equal(rows[2]!.help, "ForestTemple_OpenDoor", "the game's own name as its help");
    assert.equal((rows[3] as any).kind, "count");
    assert.equal((rows[3] as any).value, 4);
    assert.equal(rows[4]!.label, "~Chest: Fairy Bow", "the item's name in the player's language");
    assert.equal(rows[5]!.label, "~Chest: Rupee Red", "no name: the drop's own, tidied");
    assert.equal((rows[4] as any).value, true);
    assert.equal(shown!.title, "~Other flags");
    assert.deepEqual(shown!.items.map((r) => r.label), ["Forest Temple · Is In Battle"]);
  },

  "a game name in words": async (_g: Game, assert: Assert) => {
    assert.equal(readable("IsVisitLocation.ForestTemple"), "Is Visit Location · Forest Temple");
    assert.equal(readable("DungeonInfo.DekuTree.IsGetBossKey"), "Dungeon Info · Deku Tree · Is Get Boss Key");
    assert.equal(readable("BossRush_HPRecord"), "Boss Rush · HP Record");
    assert.equal(readable("__"), "__");
  },

  "with no save, every row is shown off and cannot be changed": async (_g: Game, assert: Assert) => {
    const [main] = groupSections(CAT, null, 0, tr);
    assert.ok(main!.items.every((r) => r.disabled === true), "no values: nothing to change");
    assert.equal((main!.items[0] as any).value, 0);
  },

  "the collectibles: counted by kind, each area's rows numbered, its maps named where it has several": async (_g: Game, assert: Assert) => {
    const sum = totals(CAT, VALUES);
    assert.deepEqual(sum, { skulltula: [1, 2], heart: [0, 1], chest: [1, 2] });
    const forest = areaRows(CAT, VALUES, CAT.areas[0]!, tr);
    assert.deepEqual(forest.items.map((r) => r.label), ["~Gold Skulltula 1", "~Chest: Fairy Bow", "~Chest: Rupee Red"]);
    assert.equal(forest.done, 2);
    const kokiri = areaRows(CAT, VALUES, CAT.areas[1]!, tr);
    assert.deepEqual(kokiri.items.map((r) => r.label),
      ["~Piece of heart 1 (KokiriForest_Child)", "~Gold Skulltula 1 (KokiriForest_Adult)"]);
    assert.equal(kokiri.items[0]!.disabled, true, "a placement the save has not met: not to be set yet");
    assert.equal(chestLabel(CAT, 0, (s) => s), "Chest: Fairy Bow");
    // (a shut area's title counts without its rows: the same as its rows say)
    assert.deepEqual(areaCount(CAT, VALUES, CAT.areas[0]!), [forest.done, forest.items.length]);
    assert.deepEqual(areaCount(CAT, VALUES, CAT.areas[1]!), [kokiri.done, kokiri.items.length]);
    assert.deepEqual(areaCount(CAT, null, CAT.areas[0]!), [0, 3], "no save: none done");
  },

  "a text cut to the UI's bytes at a character, with an ellipsis; a short one left as it is": async (_g: Game, assert: Assert) => {
    const bytes = (x: string) => unescape(encodeURIComponent(x)).length;   // (UTF-8's bytes, no TextEncoder needed)
    assert.equal(fit("Go to the forest.", OPTION_BYTES), "Go to the forest.");
    const long = "Speak with the Great Deku Tree's sprout about the forest temple and the sage. ".repeat(3);
    const cut = fit(long, OPTION_BYTES);
    assert.ok(bytes(cut) <= OPTION_BYTES && cut.endsWith("…"), `${bytes(cut)} bytes`);
    const wide = "森の神殿でサリアに会い、賢者の目覚めを見届ける。".repeat(4);
    const cutWide = fit(wide, OPTION_BYTES);
    assert.ok(bytes(cutWide) <= OPTION_BYTES && wide.startsWith(cutWide.slice(0, -1)), `${bytes(cutWide)} bytes, whole characters`);
    // (a chapter whose step says a long sentence: its options fit, the help says it whole)
    const cat = { ...CAT, chapters: CAT.chapters.map((c, i) => i === 0
      ? { ...c, steps: c.steps.map((s) => ({ ...s, done: long })) } : c) };
    const rows = groupSections(cat, VALUES, 0, (x) => x)[0]!.items;
    for (const r of rows)
      for (const l of (r as { levels?: string[] }).levels ?? [])
        assert.ok(bytes(l) <= OPTION_BYTES, `${r.label}: an option of ${bytes(l)} bytes`);
  },

  "the pages fill the menu's two slots, and say why they list nothing": { fake: true, run: async (game: Game, assert: Assert) => {
    game.menu.open(true);
    for (let i = 0; i < 8; i++)
      await game.frames(1);
    const slots = game.ui.tree().filter((r: any) => r.surface === "slot" && !r.closed);
    assert.equal(slots.length, 2, "Progress and Collectibles");
    // (the fake game's files have no list of flags: the pages say so, whatever the Debug tools)
    const text = game.ui.text();
    assert.match(text, /no list of flags|Debug tools|Reading the game's files/);
    assert.equal(game.faults.length, 0);
  } },
};
