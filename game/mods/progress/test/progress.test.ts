// The Progress window's tests, run with `Longshot.exe mod test game/mods/progress` over the fake game (also run by
// `cargo test -p modtool`): its rules alone (view.ts), and the window as the player opens and reads it, its lines read
// from the fake game's flags and placements through flags.getMany and flags.placements.

import type { FakeGame, Tests, UiTreeNode } from "longshot/testing";
import log from "longshot/log";
import { LimitError } from "longshot";
import { PlacementReads, ageless, areaOf, catalogueSteps, brief, cell, check, conditions, groups, hash, kindCount, marks, nearestArea, parts, placementIds, readCatalogue, stateOf, zones } from "../src/view";
import type { Show, Values } from "../src/view";

const TITLE = "Done and left";

/** The player presses the window's key (F2) once */
async function pressKey(game: FakeGame): Promise<void> {
  await game.frames(1);
  game.input.holdKey("F2");
  await game.frames(1);
  game.input.releaseKey("F2");
  await game.frames(2);
  await drawn(game);
}

/** Frames until the window is drawn whole and a read of the game reached it */
async function drawn(game: FakeGame): Promise<void> {
  for (let i = 0; i < 90; i++) {
    const c = game.ui.commits;
    await game.frames(1);
    if (game.ui.commits === c && !game.ui.pending && i > 20)
      return;
  }
}

/** Frames until the text on screen has `part`, which the window or the corner panel shows once the catalogue is read: the
 *  read is paced by the real clock (READ_MS a frame), so no fixed count of frames is enough on every PC. Fails after 3000 */
async function untilText(game: FakeGame, part: string): Promise<void> {
  for (let i = 0; i < 3000; i++) {
    if (game.ui.text().includes(part))
      return;
    await game.frames(1);
  }
  throw new Error(`"${part}" not on screen in 3000 frames: ` + game.ui.text().slice(0, 300));
}

/** Frames until the catalogue is read, which the corner panel shows by naming the area's lines */
const catalogueRead = (game: FakeGame): Promise<void> => untilText(game, "feasible");

/** A chest of Gerudo Valley's in the shipped catalogue, with nothing needed: Piece of Heart, Cliff Chest */
const CLIFF_CHEST = "IsTreasureBoxOpen.15856256242099990922";
const none = (): Values => ({ flags: new Map(), ids: new Map() });

/** Mods that read Progress's counts as an achievements mod would (test/callers/<name>, each naming system/progress in
 *  its dependencies), and ask(id), the driver (a stand-in) telling one to call totals(), heard at the next serial phase */
function readers(game: FakeGame, ...names: string[]): (to: string) => void {
  for (const n of names)
    game.addMod(`test/callers/${n}`);
  const driver = game.fakeMod("test/driver", {});
  return (to) => driver.emit("do", { to });
}
const READER = "test/progress-reader", NOPERM = "test/progress-noperm";
/** What a reader logged: "changed" for each event heard, "answer {...}" or "error <name> <permission>" for each call */
const said = (game: FakeGame, id: string): string[] => game.mod(id).logs.map((l) => l.text);
type Counts = Record<string, { done: number; total: number }>;
/** What a reader logs of its last answer: chests, Pieces of Heart, Gold Skulltulas and story steps in all and in Gerudo
 *  Valley, the story's steps, and each of those kinds' totals summed over the areas */
function lastAnswer(game: FakeGame): { chapter: number; all: Counts; valley: Counts; story: { done: number; total: number };
  sum: Record<string, number> } {
  const last = (part: string): string => {
    const t = said(game, READER).filter((x) => x.startsWith(part + " ")).pop();
    if (!t)
      throw new Error(`no "${part}": ` + said(game, READER).join(" | "));
    return t.slice(part.length + 1);
  };
  return { ...JSON.parse(last("answer")), all: JSON.parse(last("all")), valley: JSON.parse(last("valley")) };
}
const changes = (game: FakeGame): number => said(game, READER).filter((t) => t === "changed").length;

/** One catalogue line (chapter 0), read as the window reads it */
function one(test: string, needs = "", note = "", kind = ""): ReturnType<typeof readCatalogue> {
  return readCatalogue(`#chapter\t0\tUn\tOne\n0\tField\tL\t${note}\t${test}\t${needs}\tL\t${note}\t\t${kind}\n`);
}

export default {
  "the hash is MurmurHash3 x86 32 with seed 0, as the game's and the Rust reader's": async (_game, assert) => {
    assert.equal(hash(""), 0);
    assert.equal(hash("hello"), 0x248bfa47);
    assert.equal(hash("The quick brown fox jumps over the lazy dog"), 0x2e4ff723);
  },

  "a catalogue lists each flag and placement it reads once": async (_game, assert) => {
    const c = readCatalogue("#chapter\t0\tUn\tOne\n0\tA\tL\t\tbool F 0\tbool G 0/key 255\n0\tA\tM\t\tbool F 0/gs 16\tbool G 0\n");
    assert.deepEqual(c.flags, ["F", "G"]);
    assert.deepEqual(c.ids, ["00000000000000ff", "0000000000000010", "0000000000000012"]);
  },

  "a catalogue reads a part at a time, the same as whole": async (_game, assert) => {
    const lines = ["#chapter\t0\tUn\tOne"];
    for (let i = 0; i < 25; i++)
      lines.push(`0\tA\tL${i}\t\tbool F${i} 0\t`);
    const text = lines.join("\n");
    const steps = catalogueSteps(text, 10);
    let parts = 0;
    let r = steps.next();
    while (!r.done) {
      parts++;
      r = steps.next();
    }
    assert.equal(parts, 2, "26 lines, 10 a part: two pauses");
    assert.deepEqual(r.value.flags, readCatalogue(text).flags);
    assert.equal(r.value.lines.length, 25);
  },

  "a missing flag reads as its default, an unknown placement as not done": async (_game, assert) => {
    const v = none();
    assert.equal(check(one("bool Missing 0").lines[0].test, v), false);
    assert.equal(check(one("bool Missing 1").lines[0].test, v), true);
    assert.equal(check(one("key 12345678901234").lines[0].test, v), false);
  },

  "an enum is done at its last value, by the value's name; a Gold Skulltula by its key or the key + 2": async (_game, assert) => {
    const v = none();
    v.flags.set("Step_Example", hash("Done"));
    assert.ok(check(one("enum Step_Example Start Done").lines[0].test, v));
    assert.ok(!check(one("enum Step_Example Start Later").lines[0].test, v));
    const gs = one("gs 100").lines[0].test;
    v.ids.set((102).toString(16).padStart(16, "0"), true);
    assert.ok(check(gs, v));
  },

  "a line is feasible when one path meets all its needs, and its cell says what it needs": async (_game, assert) => {
    const c = one("bool Chest 0", "bool Sword 0;bool Boots 0|bool Bow 0", "║iron boots║In the lake");
    const v = none();
    v.flags.set("Sword", 1);
    const s = stateOf(c.lines[0], v);
    assert.ok(!s.feasible);
    assert.equal(cell(c.lines[0], s, 1, { done: "Done", later: "Later" }).text, "Iron boots");
    v.flags.set("Boots", 1);
    assert.ok(stateOf(c.lines[0], v).feasible);
    v.flags.set("Chest", 1);
    assert.equal(cell(c.lines[0], stateOf(c.lines[0], v), 1, { done: "Done", later: "Later" }).tone, "done");
  },

  "a value cell says a line's needs short: its first way, nothing in brackets, nothing an adult has already": async (_game, assert) => {
    assert.equal(brief("Ocarina · as an adult (to learn the Song of Storms)"), "As an adult");
    assert.equal(brief("ocarina · adulte (pour apprendre le chant des tempêtes)"), "Adulte");
    assert.equal(brief("Song of Time, Iron Boots, Zora Tunic, Gerudo Pass · adult"), "Iron Boots, Zora Tunic, Gerudo Pass",
      "the boots tell the age");
    assert.equal(brief("Zelda's Lullaby (on the boat), bombs, Lenses of Truth · as an adult"), "Bombs, Lenses of Truth · As an adult");
    assert.equal(brief("Goron Bracelet (or Gauntlets) · as an adult"), "As an adult");
    assert.equal(brief("bombs (or Bombchus, or Megaton Hammer), Zelda's Lullaby"), "Bombs, Zelda's Lullaby",
      "a child needs the lullaby said");
    assert.equal(brief("Boomerang (as a child) or Hookshot (as an adult)"), "Boomerang");
    assert.equal(brief("Zelda's Lullaby, Saria's Song, Epona's Song, Sun's Song, Song of Time, Song of Storms"),
      "Zelda's Lullaby, Saria's Song, Epona's Song, Sun's Song +2", "one line, and how many more");
  },

  "each condition of a line's needs starts with a capital, what is in brackets as written": async (_game, assert) => {
    assert.equal(conditions("nocturne de l'ombre, lunettes de vérité, feu de Din, grappin"),
      "Nocturne de l'ombre, Lunettes de vérité, Feu de Din, Grappin");
    assert.equal(conditions("chant d'Épona · adulte"), "Chant d'Épona · Adulte");
    assert.equal(conditions("bombes (ou masse des Titans, ou missiles teigneux), berceuse de Zelda · ou adulte"),
      "Bombes (ou masse des Titans, ou missiles teigneux), Berceuse de Zelda · ou Adulte");
    assert.equal(conditions("Hookshot (or bombs) · as an adult"), "Hookshot (or bombs) · As an adult");
    assert.equal(conditions(""), "");
  },

  "inside Hyrule Field, Link's area is the one of the line nearest him, else the lake or the ranch the save last named": async (_game, assert) => {
    assert.equal(areaOf("HyruleField_Child", null), "HyruleField");
    assert.equal(areaOf("HyruleField", "LakeHylia"), "LakeHylia");
    assert.equal(areaOf("Market_Adult", "LakeHylia"), "Market");
    const c = readCatalogue("#chapter\t0\tUn\tOne\n0\tHyruleField\tF\t\tkey 1\t\n0\tLakeHylia\tL\t\tkey 2\t\n"
      + "0\tLonLonRanch\tR\t\tkey 3\t\n0\tStory\tS\t\tkey 4\t\n");
    const at = new Map<string, [number, number, number]>([["0000000000000001", [0, 0, 0]], ["0000000000000002", [-200, 0, 560]],
      ["0000000000000003", [-90, 0, 245]], ["0000000000000004", [-200, 0, 555]]]);
    const near = (x: number, z: number): string | null => nearestArea(c, at, [x, 0, z]);
    assert.equal(near(-100, 250), "LonLonRanch");
    assert.equal(near(-190, 540), "LakeHylia", "a story line is no area's");
    assert.equal(near(20, -30), "HyruleField");
    assert.equal(nearestArea(c, new Map(), [0, 0, 0]), null, "the map's placements not read yet");
    assert.equal(areaOf("HyruleField_Adult", "LakeHylia", "LonLonRanch"), "LonLonRanch", "the nearest line wins");
    assert.equal(areaOf("Market_Adult", null, "LonLonRanch"), "Market");
  },

  "the atlas lists the story, then the areas in the story's order, each with its counts": async (_game, assert) => {
    const c = readCatalogue("#chapter\t0\tUn\tOne\n0\tStory\tS\t\tbool S 0\t\n0\tGerudoValley\tG\t\tbool G 0\t\n"
      + "0\tKokiriForest\tK\t\tbool K 0\t\n0\tKokiriForest\tK2\t\tbool K2 0\tbool Never 0\n");
    const v = none();
    v.flags.set("K", 1);
    const z = zones(c, c.lines.map((l) => stateOf(l, v)));
    assert.deepEqual(z.map((x) => x.key), ["Story", "KokiriForest", "GerudoValley"]);
    assert.deepEqual(z[1], { key: "KokiriForest", done: 1, feasible: 0, total: 2 });
  },

  "an area's lines come kind by kind, feasible first, then not yet, then done; a reward switched off is left out": async (_game, assert) => {
    const c = readCatalogue("#chapter\t0\tUn\tOne\n"
      + "0\tA\tDone chest\t\tbool D 0\t\t\t\t\tchest\t\titem\n"
      + "0\tA\tLocked chest\t\tbool L 0\tbool Never 0\t\t\t\tchest\t\titem\n"
      + "0\tA\tFeasible chest\t\tbool F 0\t\t\t\t\tchest\t\trupees\n"
      + "0\tA\tHeart\t\tbool H 0\t\t\t\t\theart\t\theart\n");
    const v = none();
    v.flags.set("D", 1);
    const states = c.lines.map((l) => stateOf(l, v));
    const names = (show: Show, off: string[] = []): string[][] =>
      groups(c, states, "A", show, new Set(off)).map((g) => g.lines.map((i) => c.lines[i].name[0]));
    assert.deepEqual(names("all"), [["Feasible chest", "Locked chest", "Done chest"], ["Heart"]]);
    assert.deepEqual(names("feasible"), [["Feasible chest"], ["Heart"]]);
    assert.deepEqual(names("left"), [["Feasible chest", "Locked chest"], ["Heart"]]);
    assert.deepEqual(names("all", ["heart", "rupees"]), [["Locked chest", "Done chest"]]);
    assert.deepEqual(kindCount(c, states, "chest"), { done: 1, total: 3 });
  },

  "a line's needs leave out the age an item it needs already says": async (_game, assert) => {
    assert.equal(ageless("arc des fées · adulte"), "arc des fées");
    assert.equal(ageless("Iron Boots, Zora Tunic · as an adult"), "Iron Boots, Zora Tunic");
    assert.equal(ageless("Gerudo Pass, Hookshot · as an adult"), "Gerudo Pass, Hookshot");
    assert.equal(ageless("boomerang · enfant"), "boomerang");
    assert.equal(ageless("lunettes de vérité · adulte"), "lunettes de vérité · adulte", "no item of one age");
    assert.equal(ageless("bombes (ou masse des titans) · adulte"), "bombes (ou masse des titans) · adulte", "one way of two");
    assert.equal(ageless("Fairy Bow or Din's Fire · as an adult"), "Fairy Bow or Din's Fire · as an adult", "one way of two");
    assert.equal(ageless("grappin · enfant"), "grappin · enfant", "the other age's item");
    assert.equal(ageless("adulte"), "adulte");
    assert.deepEqual(parts(one("bool A 0", "", "rubis rouge║arc des fées · adulte║au lever du soleil").lines[0], 0),
      ["Rubis rouge", "Arc des fées", "Au lever du soleil"], "each part starts with a capital");
  },
  "a line's placements are its keys, its Gold Skulltula's and its chest's; the marks are the feasible ones, nearest first": async (_game, assert) => {
    const c = readCatalogue("#chapter\t0\tUn\tOne\n"
      + "0\tA\tChest\t\tbool IsTreasureBoxOpen.255 0\t\n"
      + "0\tA\tHeart\t\tkey 16\t\n"
      + "0\tA\tLocked\t\tkey 17\tbool Never 0\n"
      + "0\tA\tFlag\t\tbool Step_X 0\t\n"
      + "0\tA\tSkulltula\t\tgs 32\t\n");
    assert.deepEqual(c.lines.map(placementIds), [["00000000000000ff"], ["0000000000000010"], ["0000000000000011"], [],
      ["0000000000000020", "0000000000000022"]]);
    const states = c.lines.map((l) => stateOf(l, none()));
    // a Gold Skulltula's placement in the map is its id + 2 (Lake Hylia's pipe: 8655370827943125875)
    const at = new Map<string, [number, number, number]>([["00000000000000ff", [10, 0, 0]], ["0000000000000010", [2, 0, 0]],
      ["0000000000000011", [1, 0, 0]], ["0000000000000022", [5, 0, 0]]]);
    assert.deepEqual(marks(c, states, at, [0, 0, 0], 5).map((m) => m.line), [1, 4, 0], "the locked one has no mark");
    assert.deepEqual(marks(c, states, at, [0, 0, 0], 1).map((m) => m.line), [1]);
    // (none past the labels' reach from where they are seen: the renderer would not draw it, and it would take a slot)
    assert.deepEqual(marks(c, states, at, [0, 0, 0], 5, 6).map((m) => m.line), [1, 4]);
    assert.deepEqual(marks(c, states, at, [10, 0, 0], 5, 6).map((m) => m.line), [0, 4], "from elsewhere, its own nearest");
  },

  "F2 opens the window, which asks for a save on the title screen": async (game, assert) => {
    game.toTitle();
    await pressKey(game);
    await untilText(game, "Load a save");
    assert.ok(game.ui.window(TITLE)?.open, "the window is open");
    assert.ok(game.ui.text().includes("Load a save"), game.ui.text());
    await pressKey(game);
    assert.ok(!game.ui.window(TITLE)?.open, "its key again closes it");
  },

  "in play, the window lists the story and the areas, and a chest opened shows done": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await catalogueRead(game);
    await drawn(game);
    assert.ok(/Gerudo Valley[\s\S]*feasible/.test(game.ui.text()), "the corner panel on entering the area: " + game.ui.text().slice(0, 300));
    // (the corner panel off: it names the same lines, so the window alone answers what follows)
    game.setSetting("progress_corner", 0);
    await game.frames(90);
    assert.ok(!game.ui.text().includes("feasible"), "the corner panel gone with its setting off");
    await pressKey(game);
    const before = game.ui.text();
    assert.ok(before.includes("Gerudo Valley"), before.slice(0, 1400));
    assert.ok(before.includes("Cliff Chest"), "Link's area chosen, its feasible chest listed");
    game.setFlag(CLIFF_CHEST, 1, { kind: "bool" });
    await game.frames(30);
    await drawn(game);
    assert.ok(!game.ui.text().includes("Cliff Chest"), "opened, it leaves what is feasible");
    game.ui.activate("All");
    await drawn(game);
    assert.ok(game.ui.text().includes("Cliff Chest"), "All shows it again, done");
  },

  "a place checked shows at the window's next read, and an area takes the game's own name when it has one": async (game, assert) => {
    game.contentData({ texts: { USen: { "LocationMsg/Location.msbt": { GerudoValley: "Valley of the Gerudo" } } } });
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await catalogueRead(game);
    game.setSetting("progress_corner", 0);
    await game.frames(1);
    await pressKey(game);
    const before = game.ui.text();
    assert.ok(before.includes("Valley of the Gerudo"), "the game's name: " + before.slice(0, 600));
    assert.ok(before.includes("Cliff Chest"), before.slice(0, 600));
    // (the kit draws a list's scroll bar 12 px wide at its right end: the rows end before it, as the Insert menu's do)
    for (const focusKey of ["zones", "lines"]) {
      const list = game.ui.find({ focusKey }), box = game.ui.layout(list);
      const ends = game.ui.findAll({ kind: "Box" }, { within: list }).map((n) => {
        const r = game.ui.layout(n);
        return r.x + r.width;
      });
      assert.ok(ends.length > 0 && Math.max(...ends) <= box.x + box.width - 12,
        `${focusKey}: rows end at ${Math.max(...ends)}, the scroll bar starts at ${box.x + box.width - 12}`);
    }
    // (the window reads the game every READ_EVERY, 15 frames at the fake game's 60, a read spread over 7 frames)
    game.setFlag(CLIFF_CHEST, 1, { kind: "bool" });
    game.checkPlace("dc0cbd0ac9f0b18a", { map: "GerudoValley" });
    await game.frames(30);
    assert.ok(!game.ui.text().includes("Cliff Chest"), "checked, it leaves what is feasible at the window's next read");
  },

  // (the game's watches cost its main thread every frame: 365 flags followed and the save's whole list of places
  //  compared each frame took 0.13 to 0.18 ms of a laptop's frame, for a panel and a window that read a few times a second)
  "in play, panel, marks and window on, the game reads nothing every frame for the mod, and each change shows at the next read": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    game.setSetting("progress_corner", 2);
    game.setSetting("progress_marks", true);
    await catalogueRead(game);
    await game.frames(240);
    // (the flags only: the items are watched through every mod's tests since main's #3628, the runner's setup holding
    //  items.grant for the whole run so that game.give gives; the mod's manifest asks no items.read)
    assert.equal(game.watched.flags, 0, `panel and marks: nothing read every frame (${JSON.stringify(game.watched)})`);
    // (the panel reads every COMPANION_EVERY, a second: the chest opened leaves its count once its next read ends)
    const feasible = (): number => Number(/(\d+) feasible/.exec(game.ui.text())?.[1] ?? -1);
    const was = feasible();
    assert.ok(was > 0, game.ui.text().slice(0, 600));
    game.setFlag(CLIFF_CHEST, 1, { kind: "bool" });
    await game.frames(90);
    assert.equal(feasible(), was - 1, "the panel's count, a second later");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await game.frames(90);
    await pressKey(game);
    assert.ok(game.ui.text().includes("Cliff Chest"), game.ui.text().slice(0, 600));
    await game.frames(30);
    assert.equal(game.watched.flags, 0, `the window open: nothing read every frame (${JSON.stringify(game.watched)})`);
    // (each change shows once the window's next read ends: READ_EVERY, 15 frames at the fake game's 60, then 7 frames)
    game.setFlag(CLIFF_CHEST, 1, { kind: "bool" });
    await game.frames(30);
    assert.ok(!game.ui.text().includes("Cliff Chest"), "the chest's flag set, it leaves what is feasible");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await game.frames(30);
    assert.ok(game.ui.text().includes("Cliff Chest"), "and comes back with it cleared");
    // (a place's done key, which no flag tells: the Piece of Heart behind the waterfall)
    assert.ok(game.ui.text().includes("Waterfall"), game.ui.text().slice(0, 600));
    game.checkPlace("dfd66c63357cdea7", { map: "GerudoValley" });
    await game.frames(30);
    assert.ok(!game.ui.text().includes("Waterfall"), "its place checked, it leaves what is feasible");
  },

  // (a read is spread over some 7 frames: another save loaded in the middle of one must not show the one before's flags.
  //  The read under way at the load is given up: kept, its values read before the load stay shown until the next read
  //  ends, past the 18 frames waited for some of the frames the load comes at)
  "a save loaded while a read is under way shows the loaded save's values at the next read, and keeps them": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await catalogueRead(game);
    game.setSetting("progress_corner", 0);
    game.setSetting("progress_marks", false);
    await game.frames(1);
    await pressKey(game);
    // (the load at each frame of the window's READ_EVERY, 15 at the fake game's 60: some of them inside a read)
    for (let k = 0; k < 15; k++) {
      game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
      await game.frames(40 + k);
      assert.ok(game.ui.text().includes("Cliff Chest"), `${k}: before the load, ${game.ui.text().slice(0, 300)}`);
      game.setState({ mode: "loading" });
      await game.frames(1);   // (the load seen, game.mapLoaded comes as it ends)
      game.setFlag(CLIFF_CHEST, 1, { kind: "bool" });
      game.enterMap("GerudoValley");
      // (the next read after the load, within READ_EVERY, is a whole one: the read under way at the load is given up)
      await game.frames(18);
      for (let f = 0; f < 30; f++) {
        assert.ok(!game.ui.text().includes("Cliff Chest"), `${k}: the loaded save's chest, opened, ${18 + f} frames after the load`);
        await game.frames(1);
      }
    }
  },

  "a flag that changes on the frame after the window's first read shows at its next read": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await catalogueRead(game);
    game.setSetting("progress_corner", 0);
    game.setSetting("progress_marks", false);
    await game.frames(1);
    // (the window's first read comes as it opens: a change on the next frame waits for the read after it)
    await game.frames(1);
    game.input.holdKey("F2");
    await game.frames(1);
    game.input.releaseKey("F2");
    game.setFlag(CLIFF_CHEST, 1, { kind: "bool" });
    await game.frames(60);
    await drawn(game);
    assert.ok(game.ui.window(TITLE)?.open, "the window is open");
    assert.ok(!game.ui.text().includes("Cliff Chest"), "the chest's flag set a frame after the first read leaves what is feasible");
  },

  // (HUD roots are drawn under the windows and the window's card is 90% opaque: the panel showed through it)
  "the corner panel always shown goes while the window is open, and comes back once it closes": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    game.setSetting("progress_corner", 2);
    await catalogueRead(game);
    await game.frames(1);
    const corner = (): boolean => game.ui.tree().some((r) => r.surface === "hud");
    assert.ok(corner(), "the corner panel shown in play");
    await pressKey(game);
    assert.ok(game.ui.window(TITLE)?.open, "the window is open");
    assert.ok(!corner(), "no corner panel under the window");
    await game.frames(120);
    assert.ok(!corner(), "nor after the panel's next ticks");
    await pressKey(game);
    assert.ok(!game.ui.window(TITLE)?.open, "the window is closed");
    await game.frames(90);
    assert.ok(corner(), "the panel back once the window is closed");
  },

  // (an exit is drawn from the root's last picture for its time: it showed through the window's 90% card)
  "the corner panel goes at once as the window opens over it, no exit drawn under the window": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    game.setSetting("progress_corner", 2);
    await catalogueRead(game);
    await game.frames(1);
    const [hud] = game.ui.tree().filter((r) => r.surface === "hud" && !r.closed);
    const box = { ...hud.node, mod: hud.mod };
    assert.equal(game.ui.look(box).leaving, false, "the panel shown");
    game.input.holdKey("F2");
    await game.frames(1);
    game.input.releaseKey("F2");
    await game.frames(1);
    assert.ok(game.ui.window(TITLE)?.open, "the window is open");
    assert.throws(() => game.ui.look(box), undefined, "the panel gone, nothing of it drawn");
  },

  // (the default: the panel on entering an area, for CORNER_SECONDS)
  "the panel shown on entering an area follows a chest opened while it shows, and reads nothing once its time is over": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    readers(game, "reader");
    game.setSetting("progress_marks", false);
    await catalogueRead(game);
    const feasible = (): number => Number(/(\d+) feasible/.exec(game.ui.text())?.[1] ?? -1);
    const was = feasible();
    assert.ok(was > 0, game.ui.text().slice(0, 600));
    game.setFlag(CLIFF_CHEST, 1, { kind: "bool" });
    await game.frames(120);
    assert.equal(feasible(), was - 1, "the panel shown, its count a second later");
    // (8 s from when it showed, not from the change: drawn again in place, its seconds left as they were)
    await game.frames(8 * 60 - 120 + 40);
    assert.equal(feasible(), -1, "the panel gone: " + game.ui.text().slice(0, 300));
    // (the same area, the labels off: nothing shows the game's values, so nothing reads them, and no change is told)
    const told = changes(game);
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await game.frames(240);
    assert.equal(changes(game), told, said(game, READER).join(" | "));
  },

  "the panel set to Off while it shows goes at once, the labels off too": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    game.setSetting("progress_marks", false);
    await catalogueRead(game);
    const huds = (): number => game.ui.tree().filter((r) => r.surface === "hud" && !r.closed).length;
    assert.ok(huds() > 0, "the panel on entering the area");
    game.setSetting("progress_corner", 0);
    await game.frames(90);
    assert.equal(huds(), 0, "gone at the next tick, not when its seconds run out");
  },

  "an area's name the game gives once the window is drawn shows without a change of the save's values": async (game, assert) => {
    game.contentData({ texts: { EUfr: { "LocationMsg/Location.msbt": { GerudoValley: "Vallée des Gerudo du jeu" } } } });
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await catalogueRead(game);
    game.setSetting("progress_corner", 0);
    game.setSetting("progress_marks", false);
    await game.frames(1);
    await pressKey(game);
    assert.ok(game.ui.text().includes("Gerudo Valley"), game.ui.text().slice(0, 300));
    // (the window opened again in French: drawn at once with the catalogue's names, the game's read meanwhile)
    game.menu.setLang("fr");
    await pressKey(game);
    await pressKey(game);
    await game.frames(60);
    assert.ok(game.ui.text().includes("Vallée des Gerudo du jeu"), game.ui.text().slice(0, 400));
  },

  "a save loaded from the title in the area the last one showed shows the panel on entering it": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    game.setSetting("progress_marks", false);
    await catalogueRead(game);
    await game.frames(9 * 60);
    assert.ok(!game.ui.text().includes("feasible"), "the panel's seconds over");
    game.toTitle();
    await game.frames(120);
    game.enterMap("GerudoValley");
    await untilText(game, "feasible");
  },

  // (a call refused at once, as read.placements with the content queue full refuses one: LimitError; here an
  //  ArgumentError, a map's name it does not take)
  "a map's placements refused at once are asked again, and the log says so once they keep failing": async (game, assert) => {
    game.enterMap("test-field").setPlayer({ position: { x: 0, y: 0, z: 0 } });
    await game.frames(45 * 60);
    const told = game.logs.filter((l) => l.text.includes("the placements of test-field cannot be read"));
    assert.equal(told.length, 1, game.logs.map((l) => l.text).slice(-5).join(" | "));
  },

  "a map's placements refused at once (the content queue full) are read once it has room": async (_game, assert) => {
    const c = readCatalogue("#chapter\t0\tUn\tOne\n0\tA\tChest\t\tkey 255\t\n");
    let clock = 0, asked = 0;
    const said: string[] = [];
    const reads = new PlacementReads((map) => {
      // (the queue full at the first call: LimitError at once; room at the next)
      if (++asked === 1)
        throw new LimitError("64 reads wait already");
      return Promise.resolve([{ id: "00000000000000ff", position: [1, 2, 3] as [number, number, number] }]);
    }, () => clock, (map) => said.push(map));
    assert.equal(reads.of(c, "Field").size, 0, "refused at once");
    await Promise.resolve();
    assert.equal(reads.of(c, "Field").size, 0, "not asked again before its wait");
    assert.equal(asked, 1);
    clock = PlacementReads.FIRST_MS;
    reads.of(c, "Field");
    await Promise.resolve();
    assert.equal(asked, 2, "asked again once the wait is over");
    assert.deepEqual(reads.of(c, "Field").get("00000000000000ff"), [1, 2, 3], "read, once the queue had room");
    assert.deepEqual(said, [], "nothing said: it came back before the longest wait");
  },

  "the line chosen stays chosen when a line above it is done and leaves the list": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await catalogueRead(game);
    game.setSetting("progress_corner", 0);
    game.setSetting("progress_marks", false);
    await game.frames(1);
    await pressKey(game);
    game.ui.activate("Left");
    await drawn(game);
    const lines = (): UiTreeNode => game.ui.find({ focusKey: "lines" });
    // (the text under the area's list: the line shown in full, then the controller's help)
    const under = (): string => {
      const all = game.ui.text(), inList = game.ui.text(lines());
      return all.slice(all.indexOf(inList) + inList.length).trim();
    };
    const CLIFF = "Piece of Heart: Cliff Chest";
    for (let k = 1; k < 60 && !under().startsWith(CLIFF); k++) {
      game.ui.change(lines(), k);
      await game.frames(3);
    }
    assert.ok(under().startsWith(CLIFF), under().slice(0, 200));
    // (the Piece of Heart behind the waterfall, the line above it, checked: it leaves what is left, the rows move up)
    game.checkPlace("dfd66c63357cdea7", { map: "GerudoValley" });
    await game.frames(30);
    await drawn(game);
    assert.ok(!game.ui.text(lines()).includes("Waterfall"), "done, it left the list");
    assert.ok(under().startsWith(CLIFF), "still the line chosen: " + under().slice(0, 200));
  },

  "the line shown in full is the List's, when a filter leaves fewer lines than the place chosen": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await catalogueRead(game);
    game.setSetting("progress_corner", 0);
    game.setSetting("progress_marks", false);
    await game.frames(1);
    await pressKey(game);
    game.ui.activate("All");
    await drawn(game);
    // (the area's last line chosen: one not feasible yet)
    const lines = (): UiTreeNode => game.ui.find({ focusKey: "lines" });
    for (let k = 1, was = 0; k < 300; k++) {
      try {
        game.ui.change(lines(), k);
      } catch {
        break;
      }
      await game.frames(3);
      const now = lines().props?.selected as number;
      if (now <= was)
        break;
      was = now;
    }
    await drawn(game);
    const chosen = lines().props?.selected as number;
    assert.ok(chosen > 3, `the list's last line chosen: ${chosen}`);
    game.ui.activate("Feasible");
    await drawn(game);
    const list = game.ui.find({ focusKey: "lines" });
    const texts = game.ui.findAll({ kind: "Text" }, { within: list }).map((n) => n.text ?? "");
    // (the List's chosen row now its last, a feasible line: its glyph, its name, its cell)
    const name = texts[texts.length - 2];
    const all = game.ui.text(), inList = game.ui.text(list);
    const after = all.slice(all.indexOf(inList) + inList.length);
    assert.ok(after.includes(name), `the line under the list is ${name}: ${after.slice(0, 300)}`);
  },

  // (a callback past 5 ms ends its every() for good: in play, the panel and the marks stopped for the session)
  "in play, the corner panel always shown and the marks on, a second's work stays far under a callback's 5 ms": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setSetting("progress_corner", 2);
    game.setSetting("progress_marks", true);
    await game.frames(240);
    const from = game.scriptTime.frames.length;
    await game.frames(900);
    // (the frames that did something: each second's tick and its marks; the middle one, a busy PC's slow frame left out)
    const ticks = (game.scriptTime.frames as number[]).slice(from).filter((ms) => ms > 0.05).sort((a, b) => a - b);
    const ms = ticks[ticks.length >> 1] ?? 0;
    // (1.8 ms at a cpuScale of 1.5 when each tick worked every line's state out again; 0.5 since)
    const cpuScale = game.cpuScale;
    log.info(`progress cost: a tick ${ms.toFixed(2)} ms (median; ceiling 1 ms) x${cpuScale.toFixed(2)} (cpuScale)`);
    // (a debug build's script engine and flag reads are several times slower than the release's (2.9 ms here on
    //  Windows): the ceiling is the release's cost, so it holds only in an optimised build; the number is logged either way)
    if (game.optimized)
      assert.ok(ms < 1 * cpuScale, `a tick ${ms.toFixed(2)} ms (ceiling ${cpuScale.toFixed(2)} ms)`);
  },

  "another mod reads the counts, by area and in all, and hears when one moves as Progress reads, never reading itself": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    const ask = readers(game, "reader");
    await catalogueRead(game);
    // (window closed, panel and labels off: Progress reads the game for nothing of its own)
    game.setSetting("progress_corner", 0);
    game.setSetting("progress_marks", false);
    await game.frames(90);
    // (the panel's first read told the counts it found)
    const was = changes(game);
    assert.ok(was >= 1, said(game, READER).join(" | "));
    ask(READER);
    await game.frames(5);
    const first = lastAnswer(game);
    assert.equal(first.chapter, 0);
    assert.equal(first.valley.heart.done, 0, JSON.stringify(first.valley));
    for (const kind of ["chest", "heart", "skulltula", "story"])
      assert.ok(first.all[kind].total > 0 && first.all[kind].total === first.sum[kind], `${kind}: ${JSON.stringify(first)}`);
    assert.ok(first.story.total > 0, "the story's steps, as the window's first entry");
    // (nothing reads: the chest opened is told at no frame, and nothing of the game is read every frame)
    game.setFlag(CLIFF_CHEST, 1, { kind: "bool" });
    await game.frames(240);
    assert.equal(changes(game), was, said(game, READER).join(" | "));
    assert.equal(game.watched.flags, 0, JSON.stringify(game.watched));
    // (its call reads the game: the count moved, told, and the next call has it. The calls start a read a second at
    //  most, on the real clock: asked every 30 frames until one did)
    for (let i = 0; i < 40 && changes(game) === was; i++) {
      ask(READER);
      await game.frames(30);
    }
    assert.equal(changes(game), was + 1, said(game, READER).join(" | "));
    ask(READER);
    await game.frames(5);
    const second = lastAnswer(game);
    assert.equal(second.valley.heart.done, 1);
    assert.equal(second.all.heart.done, first.all.heart.done + 1);
    await game.frames(20);
    assert.equal(changes(game), was + 1, "a call that finds the counts as told tells nothing");
    // (the panel always shown reads every second: the chest closed again is told with no call)
    game.setSetting("progress_corner", 2);
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    await game.frames(120);
    assert.equal(changes(game), was + 2, said(game, READER).join(" | "));
    // (a flag only a line's needs read: the panel's reads find it changed, but no count moves, so nothing is told)
    game.setFlag("IsGet.Item_Hookshot", 1, { kind: "bool" });
    await game.frames(240);
    assert.equal(changes(game), was + 2, "a change that moves no count: " + said(game, READER).join(" | "));
  },

  "a save loaded tells the counts again, the same as the last one's told": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    readers(game, "reader");
    game.setSetting("progress_corner", 2);
    await catalogueRead(game);
    await game.frames(120);
    const was = changes(game);
    assert.ok(was > 0, said(game, READER).join(" | "));
    game.toTitle();
    await game.frames(60);
    game.setState({ mode: "loading" });
    await game.frames(1);   // (the load seen, game.mapLoaded comes as it ends)
    game.enterMap("GerudoValley");
    await game.frames(240);
    assert.ok(changes(game) > was, "told again after the load: " + said(game, READER).join(" | "));
  },

  "a walk from one map to another with the same counts tells nothing": async (game, assert) => {
    game.enterMap("GerudoValley");
    game.setFlag(CLIFF_CHEST, 0, { kind: "bool" });
    readers(game, "reader");
    game.setSetting("progress_corner", 2);
    await catalogueRead(game);
    await game.frames(120);
    const was = changes(game);
    assert.ok(was > 0, said(game, READER).join(" | "));
    game.setState({ mode: "loading" });
    await game.frames(1);
    game.enterMap("GerudoFortress");
    await game.frames(240);
    assert.equal(changes(game), was, "the same counts in another map: " + said(game, READER).join(" | "));
  },

  "a mod without state.read is refused the counts": async (game, assert) => {
    game.enterMap("GerudoValley");
    const ask = readers(game, "noperm");
    await game.frames(5);
    ask(NOPERM);
    await game.frames(5);
    assert.deepEqual(said(game, NOPERM).filter((t) => t.startsWith("answer") || t.startsWith("error")),
      ["error PermissionError state.read"]);
  },
} satisfies Tests;
