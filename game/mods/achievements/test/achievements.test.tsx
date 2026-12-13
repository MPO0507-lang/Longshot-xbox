// Achievements' tests, on the fake game (Longshot.exe mod test game/mods/achievements; cargo test -p modtool runs them
// too): the list, what unlocks when (a save's items at its first frame in play, an item as it arrives, the bag tiers,
// the three counts, the game's flags), nothing while Enable cheats has been on, the unlocks kept across a restart
// (ids this build does not know included), the pop-up, and the page.

import type { FakeGame, Test, Tests } from "longshot/testing";
import { ACHIEVEMENTS, BOTTLES, SONGS } from "../src/list.ts";

const unlockLines = (game: FakeGame) =>
  game.logs.map((l) => l.text).filter((t) => t.startsWith("achievements: unlocked "))
    .map((t) => t.split(" ")[2]);

/** The pop-up's text, or null while none shows. */
function toastText(game: FakeGame): string | null {
  const [hud] = game.ui.tree().filter((r) => r.surface === "hud" && !r.closed);
  return hud ? game.ui.text(hud.node) : null;
}

/** Into play on a map, a frame for the mod to look. */
async function play(game: FakeGame) {
  game.enterMap("KokiriForest_Child");
  await game.frames(3);
}

const tests: Record<string, Test> = {
  "57 rows, each id once, in the RetroAchievements set's order": async (_game, assert) => {
    assert.equal(ACHIEVEMENTS.length, 57);
    assert.equal(new Set(ACHIEVEMENTS.map((a) => a.id)).size, 57, "ids unique");
    assert.equal(ACHIEVEMENTS[0].id, "stone_forest");
    assert.equal(ACHIEVEMENTS[56].id, "golden_scale");
    const at = (id: string) => ACHIEVEMENTS.findIndex((a) => a.id === id);
    assert.ok(at("deku_sticks_big") < at("hylian_shield_free") && at("hylian_shield_free") < at("deku_nuts_big") &&
      at("deku_nuts_big") < at("deku_sticks_biggest") && at("deku_sticks_biggest") < at("scarecrow_song"), "the set's order");
    assert.equal(SONGS.length, 12);
    assert.ok(BOTTLES.includes("Item_Bottle_Milk") && BOTTLES.includes("Item_Bottle_HalfMilk"), "milk is a bottle");
    for (const a of ACHIEVEMENTS)
      assert.ok(/^[a-z0-9_]+$/.test(a.id) && a.title && a.description, a.id);
  },

  "a save's items unlock at its first frame in play, once each": async (game, assert) => {
    game.setHeld("Item_Stone_Forest", 1).setHeld("Item_Token_Gold", 23);
    await play(game);
    assert.deepEqual(unlockLines(game), ["stone_forest", "skulltula_10", "skulltula_20"]);
    await game.frames(130);
    assert.deepEqual(unlockLines(game), ["stone_forest", "skulltula_10", "skulltula_20"], "nothing twice");
  },

  "an item as it arrives, at the next frame": async (game, assert) => {
    await play(game);
    game.takeItem("Item_Hookshot", 1, "pickedUp");
    await game.frames(2);
    assert.deepEqual(unlockLines(game), ["hookshot"]);
  },

  "a bag's bigger tier counts for the smaller": async (game, assert) => {
    game.setHeld("Item_BombBag_Large", 1);
    await play(game);
    assert.deepEqual(unlockLines(game), ["bomb_bag_big", "bomb_bag_biggest"]);
  },

  "the Deku Stick and Deku Nut bags, and the scarecrow's song": async (game, assert) => {
    game.setHeld("Item_StickBag_Medium", 1).setHeld("Item_NutBag_Large", 1).setHeld("Item_Melody_ScarecrowSong", 1);
    await play(game);
    assert.deepEqual(unlockLines(game), ["deku_nuts_biggest", "deku_sticks_big", "deku_nuts_big", "scarecrow_song"]);
  },

  "a Hylian Shield found unlocks, one bought does not": async (game, assert) => {
    await play(game);
    game.takeItem("Weapon_Shield_Hylian", 1, "bought");
    await game.frames(3);
    assert.deepEqual(unlockLines(game), [], "bought");
    game.takeItem("Weapon_Shield_Hylian", 1, "pickedUp");
    await game.frames(3);
    assert.deepEqual(unlockLines(game), ["hylian_shield_free"], "found");
  },

  "the counts: bottles, milk and songs": async (game, assert) => {
    game.setHeld("Item_Bottle", 2).setHeld("Item_Bottle_Fairy", 1).setHeld("Item_Bottle_HalfMilk", 1);
    for (const song of SONGS.slice(0, 11))
      game.setHeld(song, 1);
    await play(game);
    assert.deepEqual(unlockLines(game), ["song_lullaby", "milk"], "four bottles, eleven songs");
    game.setHeld("Item_Bottle_Bug", 1).setHeld(SONGS[11], 1);
    await game.frames(65);
    assert.deepEqual(unlockLines(game), ["song_lullaby", "milk", "all_bottles", "all_songs"]);
  },

  "the game's flags and hearts: Ganon, ten Big Poes, twenty hearts": async (game, assert) => {
    game.setFlag("DefeatedEnemyNum.Enemy_DungeonBoss_Ganon", 0).setFlag("DefeatedEnemyNum.Enemy_Poe_Big", 9);
    await play(game);
    game.setPlayer({ life: 76, maxLife: 76 });   // (19 hearts)
    await game.frames(65);
    assert.deepEqual(unlockLines(game), []);
    game.setFlag("DefeatedEnemyNum.Enemy_Poe_Big", 10).setFlag("DefeatedEnemyNum.Enemy_DungeonBoss_Ganon", 1)
      .setPlayer({ life: 80, maxLife: 80 });
    await game.frames(65);
    assert.deepEqual(unlockLines(game), ["ganon", "big_poes", "hearts_20"]);
  },

  "Epona: not by the paid ride in the ranch, only once her quest is complete": async (game, assert) => {
    const steps = ["NotReady", "ReadyForGambleRace", "GambleRacePlaying", "AfterWonGambleRace", "Complete"];
    const step = (name: string) => game.setFlag("Step_Get_Epona", name as never, { kind: "enum" });
    game.setGameDataList({ enums: { Step_Get_Epona: steps } });
    // (the ranch owner's talk during the paid ride sets this one, before she is won)
    game.setFlag("GetEpona_IsRideEpona", 1);
    step("ReadyForGambleRace");
    await play(game);
    step("AfterWonGambleRace");
    await game.frames(65);
    assert.deepEqual(unlockLines(game), []);
    step("Complete");
    await game.frames(65);
    assert.deepEqual(unlockLines(game), ["ride_epona"]);
  },

  "a flag this build does not know: its row stays locked, said once": async (game, assert) => {
    await play(game);
    await game.frames(130);
    const warns = game.logs.filter((l) => l.level === "warn" && l.text.includes("DefeatedEnemyNum.Enemy_Poe_Big"));
    assert.equal(warns.length, 1);
    assert.equal(game.faults.length, 0);
  },

  "a flag not known at first is asked for again: its row is not locked for the run": async (game, assert) => {
    await play(game);
    await game.frames(65);
    assert.deepEqual(unlockLines(game), []);
    game.setFlag("DefeatedEnemyNum.Enemy_Poe_Big", 10);
    await game.frames(65);
    assert.deepEqual(unlockLines(game), ["big_poes"]);
  },

  "nothing unlocks for the rest of a run once Enable cheats was on": async (game, assert) => {
    const cheats = game.systemMod("cheats");
    await play(game);
    cheats.setSetting("debug_tools", true);
    await game.frames(2);
    cheats.setSetting("debug_tools", false);
    game.setHeld("Item_Stone_Forest", 1);
    await game.frames(130);
    assert.deepEqual(unlockLines(game), [], "off again changes nothing");
    game.ui.host("system/achievements");
    await game.frames(2);
    assert.ok(game.ui.find(/Enable cheats was on/), "the page says why");
  },

  "kept across a restart, an id this build does not know too": async (game, assert) => {
    game.setHeld("Item_Stone_Forest", 1);
    await play(game);
    assert.deepEqual(unlockLines(game), ["stone_forest"]);
    await game.frames(120);   // (the store's write to the disk)
    game.fresh();
    game.setHeld("Item_Stone_Forest", 1);
    await play(game);
    assert.deepEqual(unlockLines(game), [], "not unlocked again");
    assert.ok(game.logs.some((l) => l.text === "achievements: 1 of 57 unlocked"));
  },

  "the pop-up names one, or counts more than three": async (game, assert) => {
    game.setHeld("Item_Stone_Forest", 1);
    await play(game);
    assert.match(toastText(game) ?? "", /Achievement unlocked.*Kokiri's Emerald/s);
    await game.frames(6 * 60);
    assert.equal(toastText(game), null, "gone after its seconds");
    game.setHeld("Item_Token_Gold", 50);
    await game.frames(65);
    assert.equal(toastText(game), "5 achievements unlocked");
  },

  "Achievement alerts off: no pop-up, still unlocked": async (game, assert) => {
    game.setSetting("achievement_alerts", false);
    game.setHeld("Item_Stone_Forest", 1);
    await play(game);
    assert.equal(toastText(game), null);
    assert.deepEqual(unlockLines(game), ["stone_forest"]);
  },

  "the page: the count, every row reached by the pad, the alerts' switch once": async (game, assert) => {
    game.setSetting("achievement_alerts", false);   // (the pop-up would name the same achievement)
    game.setHeld("Item_Stone_Forest", 1);
    await play(game);
    game.ui.host("system/achievements");
    await game.frames(3);
    assert.ok(game.ui.find("1 of 57 unlocked"), "the count");
    assert.equal(game.ui.findAll("Achievement alerts").length, 0, "the switch not on the page: the game lists it above");
    assert.ok(game.ui.find("Kokiri's Emerald") && game.ui.find("Free the Great Deku Tree from its curse."));
    const { missed } = game.ui.reachable();
    assert.deepEqual(missed.map((n) => n.props?.focusKey ?? n.kind), [], "none missed");
    await game.frames(3);
    const images = game.ui.findAll({ kind: "Image" }).map((n) => game.ui.image(n));
    assert.ok(images.length > 0);
    assert.deepEqual(images.filter((i) => i.state === "failed").map((i) => `${i.src}: ${i.why}`), [], "every icon reads");
  },
};

// (each uses the fake game's own helpers: setHeld, enterMap, fresh; test/game.test.ts is the real game's)
export default Object.fromEntries(Object.entries(tests).map(([name, run]) => [name, { fake: true, run }])) satisfies Tests;
