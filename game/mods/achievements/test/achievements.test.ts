import { LimitError } from "longshot";
import type { FakeGame, Tests } from "longshot/testing";
import { read } from "longshot/content";
import { flags } from "longshot/game";
import { destinations } from "longshot/world";
import { beanChecks, bottleChecks, fairyChecks, fairyThoughtChecks, scarecrowSongCheck } from "../src/checks.ts";
import { bossChallenges, bossStoryId, formattedBossTime, readBossTimes } from "../src/boss-challenges.ts";
import { catalog, countsTowardGold, goldId, newAwards, progressReader } from "../src/catalog.ts";
import type { ProgressSource } from "../src/catalog.ts";
import { pausePanelGeometry, rowCounter, selectedAchievementTitle, sidebarHighlight } from "../src/browser.tsx";
import { rupeeTiers } from "../src/toast.tsx";
import { readCollectibleChecks, readRewardChests } from "../src/rewards.ts";

// Read rendered cards on every page, including achievements that move as they unlock.
async function settingsCatalogTexts(game: FakeGame): Promise<string[]> {
  const button = (focusKey: string) => game.ui.query({ focusKey });
  const turn = async (direction: "previous" | "next"): Promise<boolean> => {
    const control = button("catalog-" + direction);
    if (!control || control.props?.disabled) return false;
    game.ui.activate(control);
    await game.frames(8);
    return true;
  };

  await game.frames(8);
  while (await turn("previous")) {
    // Start at page 1 on each read.
  }
  const texts: string[] = [];
  do {
    texts.push(...game.ui.nodes("settings").flatMap(({ text }) => text === undefined ? [] : [text]));
  } while (await turn("next"));
  return texts;
}

const hammerChest = "0000000000000001";
const dekuShieldChest = "0000000000000002";
const hylianShieldChest = "0000000000000003";
const skulltulaPlacements = Array.from({ length: 100 }, (_, index) => ({
  id: (index + 16).toString(16).padStart(16, "0"), actor: "Enemy_Skulltula_Gold", params: {},
}));
const testPlacements = {
  KokiriForest_Child: skulltulaPlacements,
  KokiriForest_Adult: skulltulaPlacements.slice(0, 10),
  FireTemple: [{ id: hammerChest, actor: "Obj_TBox_A_02", params: { Drop__DropActor: "Item_Hammer" } }],
  DodongoCavern: [{ id: dekuShieldChest, actor: "Obj_TBox_A_06", params: { Drop__DropActor: "TBox_Shield_Deku" } }],
  Graveyard_Child: [{ id: hylianShieldChest, actor: "Obj_TBox_A_06", params: { Drop__DropActor: "TBox_Shield_Hylian" } }],
  Graveyard_Adult: [{ id: hylianShieldChest, actor: "Obj_TBox_A_06", params: { Drop__DropActor: "TBox_Shield_Hylian" } }],
};

const bossPickup = "0000000000000081";
const heartPickup = "0000000000000082";
const heartChest = "0000000000000083";
const heartPlacements = {
  ...testPlacements,
  InsideTheDekuTree: [{ id: bossPickup, actor: "Obj_Heart_Container", params: {} }],
  KokiriForest_Child: [
    { id: "0000000000000090", actor: "HeartPieceAnchor", links: [heartPickup, "0000000000000084"], params: {} },
    { id: "0000000000000091", actor: "HeartPieceAnchor", links: [heartChest], params: {} },
    { id: "0000000000000092", actor: "HeartPieceAnchor", params: { HeartPieceAnchor_GameDataPath: "Test/HeartReward1" } },
  ],
  KakarikoVillage_Adult_Alternative: [
    { id: "0000000000000093", actor: "HeartPieceAnchor", params: { HeartPieceAnchor_GameDataPath: "Test/HeartReward2" } },
    // The alternate map can declare the same reward. It must count only once.
    { id: "0000000000000094", actor: "HeartPieceAnchor", params: { HeartPieceAnchor_GameDataPath: "Test/HeartReward1" } },
  ],
};

const regularIds = catalog.map(({ id }) => id);

function fixture(overrides: Partial<ProgressSource>) {
  return progressReader({ held: () => 0, flag: () => 0, reward: () => 0, stat: () => 0, bossTime: () => undefined, ...overrides });
}

const metricOf = (id: string) => catalog.find((row) => row.id === id)!.metric;

export default {
  "awards Gold last once the base catalog is complete": (_game, assert) => {
    assert.ok(catalog.every(countsTowardGold));
    const copiedEntry = { ...catalog[0]!, baseGame: true };
    const externalEntry = { ...copiedEntry, id: "example/bonus-award" };
    assert.equal(countsTowardGold(copiedEntry), false);
    assert.equal(countsTowardGold(externalEntry), false);

    const clearFlags = new Map(bossChallenges.flatMap(({ storyClear }) =>
      storyClear?.map(([hash, values]) => [hash, values?.[0] ?? 1] as const) ?? []));
    const completedQuests = new Set([0x110f26e4, 0x26a2e01c, 0x746f47c0, 0xea010310]);
    const read = fixture({
      held: () => 100,
      reward: () => 1,
      flag: (hash) => completedQuests.has(hash) ? 0x4c0a63f4 : (clearFlags.get(hash) ?? 500),
      stat: () => 100,
      bossTime: () => 1,
    });
    assert.deepEqual(newAwards(new Set(), read), [...regularIds, goldId]);
    assert.deepEqual(newAwards(new Set([...regularIds, goldId]), read), []);
    const previouslyEarned = new Set([...regularIds.slice(0, -1), externalEntry.id]);
    assert.deepEqual(newAwards(previouslyEarned, fixture({})), []);
    assert.deepEqual(newAwards(previouslyEarned, read), [regularIds.at(-1), goldId]);
  },

  "retracts Gold on startup when a new base achievement is missing": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      const added = "first-skulltula";
      game.contentData({ placements: testPlacements });
      const previouslyEarned = regularIds.filter((id) => id !== added);
      game.seedStorage("profile", { unlocked: { revision: 2, ids: [...previouslyEarned, "example/bonus-award", goldId] } });
      await game.frames(2);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: previouslyEarned });

      game.enterMap("test-field").checkPlace(skulltulaPlacements[0]!.id);
      await game.waitFor(() => {
        const unlocked = game.storedData("profile")?.["unlocked-base"] as { ids: string[] } | undefined;
        return unlocked?.ids.includes(goldId);
      }, 180);
      const completed = { revision: 2, ids: [...previouslyEarned, added, goldId] };
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], completed);
      assert.deepEqual(game.logs.filter(({ text }) => text.startsWith("Unlocked achievement: ")).map(({ text }) => text),
        ["Unlocked achievement: " + added, "Unlocked achievement: " + goldId]);

      game.fresh();
      await game.frames(2);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], completed);
    },
  },

  "uses saved mask-trading steps for the Blue and Red awards": {
    fake: true,
    run: async (game, assert) => {
      const firstSale = "first-mask-sale";
      const truth = "mask-of-truth";
      const quest = "Step_SubEvent_MaskSalesman";
      const mask = "Armor_Child_Mask_Truth";
      const previouslyEarned = regularIds.filter((id) => id !== firstSale && id !== truth);
      const unlocked = () => (game.storedData("profile")?.["unlocked-base"] as { ids: string[] }).ids;
      assert.equal(catalog.find(({ id }) => id === firstSale)?.tier, "blue");
      assert.equal(catalog.find(({ id }) => id === truth)?.tier, "red");
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: testPlacements });
      game.seedStorage("profile", { unlocked: { revision: 2, ids: previouslyEarned } });
      game.ui.host("system/achievements", "settings");
      game.setFlag(quest, "Step01", { kind: "enum" }).setHeld(mask, 1).enterMap("test-field");
      const lockedText = (await settingsCatalogTexts(game)).join(" ");
      assert.ok(lockedText.includes("A shopkeeper needs help finding customers."));
      assert.ok(!lockedText.includes("Mask of Truth"));
      assert.deepEqual(unlocked(), previouslyEarned);

      game.setFlag(quest, "Step02", { kind: "enum" });
      await game.waitFor(() => unlocked().includes(firstSale), 180);
      assert.deepEqual(unlocked(), [...previouslyEarned, firstSale]);

      game.setFlag(quest, "Step08", { kind: "enum" });
      await game.frames(90);
      assert.deepEqual(unlocked(), [...previouslyEarned, firstSale]);

      game.loadSlot(0).setFlag(quest, "Complete", { kind: "enum" }).setHeld(mask, 0).enterMap("test-field");
      await game.waitFor(() => unlocked().includes(goldId), 180);
      assert.deepEqual(unlocked(), [...previouslyEarned, firstSale, truth, goldId]);
    },
  },

  "credits the Knife by itself or with the Biggoron Sword and keeps both completion paths open": (_game, assert) => {
    const knife = "giants-knife";
    const sword = "biggoron-sword";
    const equipment = "all-equipment";
    const previouslyEarned = new Set(regularIds.filter((id) => id !== knife && id !== sword && id !== equipment));
    assert.equal(catalog.find(({ id }) => id === knife)?.tier, "blue");
    assert.equal(catalog.find(({ id }) => id === sword)?.tier, "red");
    assert.deepEqual(newAwards(previouslyEarned, fixture({ held: () => 1 })), []);
    assert.deepEqual(newAwards(previouslyEarned, fixture({ flag: (hash) => Number(hash === 0x1e824efa) })), [knife]);
    assert.deepEqual(newAwards(previouslyEarned, fixture({ flag: (hash) => Number(hash === 0x720df203) })), [knife]);

    // The active save has the other tracked equipment but skipped buying the Giant's Knife.
    const swordFirst = fixture({
      flag: (hash) => {
        if (hash === 0x26a2e01c) return 0x4c0a63f4;
        return Number(hash !== 0x1e824efa && hash !== 0x720df203);
      },
      reward: (id) => Number(id !== knife && id !== sword),
    });
    assert.deepEqual(newAwards(previouslyEarned, swordFirst), [knife, sword, equipment, goldId]);
    assert.deepEqual(newAwards(new Set([...previouslyEarned, knife]), swordFirst), [sword, equipment, goldId]);

    const swordEarnedInAnotherSave = new Set([...previouslyEarned, sword]);
    assert.deepEqual(newAwards(swordEarnedInAnotherSave, fixture({})), [knife]);
    assert.deepEqual(newAwards(new Set([...swordEarnedInAnotherSave, equipment]), fixture({})), [knife, goldId]);
  },

  "awards Gold while a registered mod achievement is still locked": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      const added = "first-skulltula";
      const example = game.addMod("../../../docs/modding/examples/achievement-registration");
      game.contentData({ placements: testPlacements });
      game.seedStorage("profile", { unlocked: { revision: 2, ids: regularIds.filter((id) => id !== added) } });
      game.ui.host("system/achievements", "settings");
      game.enterMap("test-field").setPlayer({ rupees: 0, maxRupees: 99 });
      assert.ok((await settingsCatalogTexts(game)).includes("Carry Ten Rupees"));
      assert.ok(example.started);
      assert.ok(!game.logs.some(({ text }) => text === "Unlocked achievement: " + goldId));

      game.checkPlace(skulltulaPlacements[0]!.id);
      await game.frames(32);
      assert.deepEqual((game.storedData("profile")?.["unlocked-base"] as { ids: string[] }).ids,
        [...regularIds.filter((id) => id !== added), added, goldId]);

      game.setPlayer({ rupees: 10 });
      await game.frames(20, { dt: 0.1 });
      assert.deepEqual((game.storedData("profile")?.["unlocked-base"] as { ids: string[] }).ids,
        [...regularIds.filter((id) => id !== added), added, goldId]);
      assert.equal(game.storedData("profile")?.["mod-award:local/achievement-example:ten-rupees"], true);
    },
  },

  "reads historical mod unlocks independently from the base award snapshot": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      const oldId = "local/achievement-example:ten-rupees";
      const legacy = { revision: 2, ids: ["first-skulltula", oldId] };
      game.seedStorage("profile", { unlocked: legacy });
      game.addMod("../../../docs/modding/examples/achievement-registration");
      game.contentData({ placements: testPlacements });
      game.ui.host("system/achievements", "settings");
      game.enterMap("test-field").setPlayer({ rupees: 10, maxRupees: 99 });
      await game.waitFor(() => game.ui.text().includes("Carry Ten Rupees"), 120);
      await game.frames(20, { dt: 0.1 });
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-skulltula"] });
      assert.deepEqual(game.storedData("profile")?.unlocked, legacy);
      assert.equal(game.storedData("profile")?.["mod-award:" + oldId], undefined, "already earned in the legacy value");
      assert.deepEqual(game.faults, []);
    },
  },

  "merges valid built-in awards added by an older build after migration": {
    fake: true,
    run: async (game, assert) => {
      const legacy = { revision: 2, ids: ["first-skulltula", "two-beans", "local/other:award", "retired-achievement", goldId] };
      game.seedStorage("profile", { unlocked: legacy, "unlocked-base": { revision: 2, ids: ["first-skulltula", "megaton-hammer"] } });
      await game.frames(2);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], {
        revision: 2, ids: ["first-skulltula", "megaton-hammer", "two-beans"],
      });
      assert.deepEqual(game.storedData("profile")?.unlocked, legacy);
    },
  },

  "keeps the six-fountain rule when merging a prototype award history": {
    fake: true,
    run: async (game, assert) => {
      game.seedStorage("profile", {
        unlocked: ["first-skulltula", "two-beans", "all-great-fairies"],
        "unlocked-base": { revision: 2, ids: ["first-skulltula"] },
      });
      await game.frames(2);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-skulltula", "two-beans"] });
    },
  },

  "keeps the catalog aligned as the ultrawide pause area changes": (_game, assert) => {
    const page = {
      index: 3, top: 16, width: 972, pageWidth: 1920, pageOffset: 0,
      nativePaper: false, nativeButtons: false, nativeButtonFocus: false, nativeBoard: false,
    };
    const centred = pausePanelGeometry(page, 2560, 1080);
    const extended = pausePanelGeometry({ ...page, leftExtension: 320, rightExtension: 320 }, 2560, 1080);
    const full = pausePanelGeometry({ ...page, rightExtension: 320 }, 2560, 1080);
    assert.equal(extended.sidebar.width, centred.sidebar.width);
    assert.equal(extended.sidebar.left, centred.sidebar.left - 320);
    assert.equal(full.sidebar.left, centred.sidebar.left);
    assert.ok(Math.abs(extended.board.width - centred.board.width - 640) < 0.001);
    assert.ok(Math.abs(full.board.width - centred.board.width - 320) < 0.001);
    assert.equal(extended.board.top, centred.board.top);
    assert.equal(extended.board.height, centred.board.height);
  },

  "appends the mod label to the selected achievement title": {
    fake: true,
    run: (_game, assert) => {
      const baseEntry = catalog[0]!;
      const externalEntry = { ...baseEntry, id: "example/bonus-award", baseGame: true };
      assert.equal(selectedAchievementTitle(baseEntry, "First discovery"), "First discovery");
      assert.equal(selectedAchievementTitle(externalEntry, "First discovery"), "First discovery (Mod Achievement)");
      assert.equal(selectedAchievementTitle(externalEntry, "Hidden achievement"), "Hidden achievement (Mod Achievement)");
    },
  },

  "pages through the catalog with a preview toast and removes stopped mods' entries": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true).setSetting("toast_duration", 2);
      game.seedStorage("profile", { unlocked: { revision: 2, ids: ["local/achievement-example:ten-rupees"] } });
      const stopped = game.addMod("../../../docs/modding/examples/achievement-registration");
      const full = game.addMod("test/fixtures/full-owner");
      game.ui.host("system/achievements", "settings");
      game.enterMap("test-field").loadSlot(0).setPlayer({ rupees: 0 });
      await game.waitFor(() => full.logs.some(({ text }) => text === "Registration limit reached"), 500);
      await game.frames(12);
      const checkHeight = () => {
        const root = game.ui.nodes("settings").find((node) => !node.parent)!;
        const { height } = game.ui.layout(root);
        assert.ok(height > 0 && height <= 16_384, "Settings catalog height " + height + " fits the host's UI limit");
      };
      checkHeight();
      const pageCount = Math.ceil((catalog.length + 65) / 32);
      assert.ok(game.ui.text().includes("Carry Ten Rupees"), "Page 1 initially includes the example mod award");

      const preview = () => game.ui.nodes("hud").find((node) => !node.parent);
      game.ui.activate(game.ui.find({ focusKey: "preview-green" }));
      await game.waitFor(() => preview() !== undefined, 60);
      const toast = preview()!;
      assert.equal(game.ui.text(toast), "");
      const gem = game.ui.find({ kind: "Canvas" }, { within: toast });
      assert.ok(game.ui.canvas(gem).some((command) => command.op === "path"), "The preview draws its rupee");

      // frames() presents the fake UI so its deferred card batches appear in the rendered tree.
      game.ui.activate(game.ui.find({ focusKey: "catalog-next" }));
      await game.frames(12);
      checkHeight();
      assert.ok(game.ui.text().includes("2 / " + pageCount), "The page indicator advances to page 2");
      assert.ok(game.ui.nodes("settings").filter(({ text }) => text?.endsWith(" Rupee")).length > 4,
        "Page 2 shows achievement cards");
      assert.ok(!game.ui.text().includes("Carry Ten Rupees"), "Page 2 removes the page 1 cards");
      assert.equal(preview()?.id, toast.id);

      game.ui.activate(game.ui.find({ focusKey: "catalog-previous" }));
      await game.frames(12);
      checkHeight();
      assert.ok(game.ui.text().includes("1 / " + pageCount), "The page indicator returns to page 1");
      assert.ok(game.ui.text().includes("Carry Ten Rupees"), "Page 1 renders its cards again");
      assert.equal(preview()?.id, toast.id);

      stopped.stop();
      game.setPlayer({ rupees: 1 });
      await game.frames(6, { dt: 0.001 });
      assert.ok(full.logs.some(({ text }) => text.includes("64 achievements")), "The second mod still has its own registration limit");
      await game.frames(24, { dt: 0.1 });
      assert.ok(!game.ui.text().includes("Carry Ten Rupees"), "Stopping the example mod removes its award");
    },
  },

  "requires all six saved fairy visits for the Red award": (_game, assert) => {
    const collected = new Set<number>(Object.values(fairyChecks).filter((hash) => hash !== fairyChecks["hyrule-castle"]));
    const read = () => fixture({ flag: (hash) => Number(collected.has(hash)) });
    const five = Object.keys(fairyChecks).filter((id) => id !== "hyrule-castle").map((id) => "fairy-" + id);
    assert.deepEqual(newAwards(new Set(), read()), five);
    assert.equal(read()(metricOf("all-great-fairies")), 5);
    collected.add(fairyChecks["hyrule-castle"]);
    const whatUnlocked = newAwards(new Set(five), read());
    assert.deepEqual(whatUnlocked, ["fairy-hyrule-castle", "all-great-fairies"]);
  },

  "counts each distinct Fairy Thought once and tracks beans and bottles from saved progress": (_game, assert) => {
    const alternates = fairyThoughtChecks.find((hashes) => hashes.length > 1)!;
    const planted = [beanChecks["kokiri-forest"], beanChecks["zoras-river"]];
    const checks = new Set<number>([...planted, ...alternates, bottleChecks.ruto.hash]);
    const read = fixture({ flag: (hash) => Number(checks.has(hash)) });
    assert.equal(read(metricOf("all-fairy-thoughts")), 1);
    assert.equal(read(metricOf("all-beans")), 2);
    assert.equal(read(metricOf("all-bottles")), 1);
    const awards = newAwards(new Set(), read);
    for (const id of ["first-fairy-thought", "first-bean", "two-beans", "bottle-ruto"]) assert.ok(awards.includes(id));
    for (const id of ["ten-fairy-thoughts", "all-beans", "secret-bean", "all-bottles"]) assert.ok(!awards.includes(id));
  },

  "keeps heart firsts distinct and applies the 10 and 20 heart thresholds": (_game, assert) => {
    const awardsAt = (bosses: number, pieces: number, max: number) => newAwards(new Set(), fixture({
      stat: (name) => ({ bossContainers: bosses, heartPieces: pieces, maxHearts: max, skulltulas: null })[name],
    }));
    assert.deepEqual(awardsAt(0, 0, 3), []);
    assert.deepEqual(awardsAt(1, 0, 4), ["first-boss-container"]);
    assert.deepEqual(awardsAt(0, 1, 3), ["first-heart-piece"]);
    assert.deepEqual(awardsAt(0, 4, 4), ["first-heart-piece", "first-container-from-pieces"]);
    assert.ok(awardsAt(4, 12, 10).includes("ten-hearts"));
    assert.ok(!awardsAt(8, 32, 19).includes("max-hearts"));
    assert.ok(awardsAt(8, 36, 20).includes("max-hearts"));
  },

  "ignores stale heart counts and scripted pickups when awarding heart firsts": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: heartPlacements });
      game.loadSlot(0).enterMap("test-field").setPlayer({ maxLife: 12, life: 12, heartPieces: 0 });
      await game.waitFor(() => game.logs.some(({ text }) => text.includes("5 Piece of Heart flag candidates")), 180);
      game.setPlayer({ maxLife: 16, life: 16, heartPieces: 3 });
      game.takeItem("Obj_Heart_Piece", 1, "script");
      await game.frames(8, { dt: 0.2 });
      assert.equal(game.storedData("profile")?.["unlocked-base"], undefined);
      game.setPlayer({ heartPieces: 4 });
      await game.frames(8, { dt: 0.2 });
      assert.equal(game.storedData("profile")?.["unlocked-base"], undefined);

      game.checkPlace(bossPickup);
      await game.waitFor(() => game.storedData("profile")?.["unlocked-base"] !== undefined, 60);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-boss-container"] });
    },
  },

  "credits saved heart pickups, chests and quest rewards exactly once": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: heartPlacements });
      game.loadSlot(0).checkPlace(bossPickup).checkPlace(heartPickup).checkPlace(heartChest);
      game.setFlag("HeartReward1", true).setFlag("HeartReward2", false);
      game.enterMap("test-field").setPlayer({ maxLife: 12, life: 12, heartPieces: 0 });
      await game.waitFor(() => game.storedData("profile")?.["unlocked-base"] !== undefined, 180);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], {
        revision: 2, ids: ["first-boss-container", "first-heart-piece"],
      });
      game.setFlag("HeartReward2", true);
      await game.frames(8, { dt: 0.2 });
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], {
        revision: 2, ids: ["first-boss-container", "first-heart-piece", "first-container-from-pieces"],
      });
      assert.deepEqual(game.faults, []);
    },
  },

  "recovers one missing piece only from a corroborated completed story container": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true).setSetting("notifications", false);
      const dungeons = ["InsideTheDekuTree", "DodongoCavern", "InsideJabuJabuBelly", "ForestTemple",
        "FireTemple", "WaterTemple", "ShadowTemple", "SpiritTemple"];
      const pickups = dungeons.map((_, i) => ({
        id: (0x100 + i).toString(16).padStart(16, "0"), actor: "Obj_Heart_Container", params: {},
      }));
      const maps = Object.fromEntries(dungeons.map((name, i) => [name, [pickups[i]!]]));
      game.contentData({ placements: { ...heartPlacements, ...maps } });
      const ids = () => (game.storedData("profile")?.["unlocked-base"] as { ids: string[] } | undefined)?.ids ?? [];
      game.loadSlot(0).setHeld("Obj_Heart_Piece", 0).checkPlace(heartPickup).checkPlace(heartChest)
        .setFlag("HeartReward1", 1, { kind: "bool" })
        .setFlag("HeartReward2", 0, { kind: "bool" })
        .setPlayer({ maxLife: 48, life: 48, heartPieces: 4 }).enterMap("GohmaStage");
      await game.waitFor(() => ids().includes("first-heart-piece"), 180);
      await game.frames(20, { dt: 0.2 });
      assert.ok(!ids().includes("first-container-from-pieces"), "loaned Hall health cannot corroborate a piece");

      // The fake creates a saved placement flag only when a pickup is checked.
      pickups.forEach(({ id }) => game.checkPlace(id));
      game.setHeld("Obj_Heart_Piece", 1).enterMap("test-field");
      await game.waitFor(() => ids().includes("first-boss-container"), 180);
      await game.frames(20, { dt: 0.2 });
      assert.ok(!ids().includes("first-container-from-pieces"), "a stale total with a nonempty piece meter does not count");

      game.setHeld("Obj_Heart_Piece", 0);
      await game.waitFor(() => ids().includes("first-container-from-pieces"), 180);
      assert.deepEqual(game.faults, []);
    },
  },

  "does not combine Pieces of Heart across save slots": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      const flags = ["HeartReward1", "HeartReward2", "HeartReward3", "HeartReward4"];
      game.contentData({ placements: {
        KokiriForest_Child: flags.map((name, index) => ({
          id: (0x90 + index).toString(16).padStart(16, "0"),
          actor: "HeartPieceAnchor",
          params: { HeartPieceAnchor_GameDataPath: name },
        })),
      } });
      game.loadSlot(0).enterMap("test-field");
      flags.forEach((name, index) => game.setFlag(name, index < 3));
      await game.waitFor(() => game.storedData("profile")?.["unlocked-base"] !== undefined, 180);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-heart-piece"] });

      game.loadSlot(1);
      flags.forEach((name, index) => game.setFlag(name, index === 3));
      await game.frames(8, { dt: 0.2 });
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-heart-piece"] });
      flags.forEach((name) => game.setFlag(name, true));
      await game.frames(8, { dt: 0.2 });
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], {
        revision: 2, ids: ["first-heart-piece", "first-container-from-pieces"],
      });
    },
  },

  "awards a Green story clear for every individual rematch": (_game, assert) => {
    const story = catalog.filter((entry) => entry.bossStory);
    const applicable = bossChallenges.filter(({ actor }) => actor);
    assert.equal(story.length, 25);
    assert.deepEqual(story.map(({ id }) => id), applicable.map(bossStoryId));
    assert.ok(story.every((entry) => entry.tier === "green" && entry.hidden && countsTowardGold(entry)));
    assert.ok(catalog.some(({ id }) => id === "first-boss-container"));

    const storyAwards = (hash: number, value: number) => newAwards(new Set(), fixture({
      flag: (key) => key === hash ? value : null,
    }));
    assert.deepEqual(storyAwards(0x6b093b51, 1), ["boss-gohma-story-clear"]);
    assert.deepEqual(storyAwards(0x7d776b61, 0x4c0a63f4), ["boss-gohma-story-clear"]);
    assert.deepEqual(storyAwards(0x1002b466, 0x3ecd8c01), ["boss-king-dodongo-story-clear"]);
    assert.deepEqual(storyAwards(0x5bca02a6, 0x84be6ff1), ["boss-barinade-story-clear"]);
    assert.deepEqual(storyAwards(0xa9632cca, 0x5daeca58), ["boss-phantom-ganon-story-clear"]);
    assert.deepEqual(storyAwards(0xeea87aec, 0xd52b1014), ["boss-volvagia-story-clear"]);
    assert.deepEqual(storyAwards(0x560a64af, 0xa594ed54), ["boss-morpha-story-clear"]);
    assert.deepEqual(storyAwards(0x7a91dbd5, 0xd52b1014), ["boss-bongo-bongo-story-clear"]);
    assert.deepEqual(storyAwards(0x19189e9d, 0x0be69809), ["boss-twinrova-story-clear"]);
    assert.deepEqual(storyAwards(0x5bca02a6, 0xa6447454), []); // Step13_01: the boss fight is active
    assert.deepEqual(storyAwards(0x7a0dfb05, 1), ["boss-stalfos-forest-story-clear"]);
    assert.deepEqual(storyAwards(0xe3a931bd, 1), ["boss-stalfos-shadow-story-clear"]);
    assert.deepEqual(storyAwards(0x920429ac, 1), ["boss-iron-knuckle-silver-story-clear"]);
    assert.deepEqual(storyAwards(0xe9547a14, 1), ["boss-iron-knuckle-nabooru-story-clear"]);
    assert.deepEqual(storyAwards(0xa03ca29b, 1), ["boss-iron-knuckle-pair-story-clear"]);
    assert.deepEqual(storyAwards(0x86f8511a, 1), ["boss-dinolfos-story-clear"]);
    assert.deepEqual(storyAwards(0x746f47c0, 0x5cde171f), []); // Step05
    assert.deepEqual(storyAwards(0x746f47c0, 0xee867c27), ["boss-ganondorf-story-clear"]); // Step07
    assert.deepEqual(storyAwards(0xb4962fee, 1), ["boss-ganondorf-story-clear", "boss-ganon-story-clear"]);
  },

  "reveals rematches after retroactive story credit and keeps that credit across saves": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      const green = "boss-big-octo-story-clear";
      const blue = "boss-big-octo-gold-time";
      const story = "Get_StoneOfWater_BigOctoDefeat";
      const rematch = "DreamWorld_TimeTrial.Enemy_MiddleBoss_BigOcto";
      const unlocked = () => (game.storedData("profile")?.["unlocked-base"] as { ids: string[] } | undefined)?.ids ?? [];
      game.setSetting("notifications", false);
      game.contentData({ placements: testPlacements });
      game.ui.host("system/achievements", "settings");
      game.loadSlot(0).setFlag(story, 0, { kind: "bool" })
        .setFlag(rematch + ".HaveRecordedTime", 1, { kind: "bool" })
        .setFlag(rematch + ".BestTimeFrame", 3600, { kind: "float" })
        .enterMap("EnemyMuseum");
      const hidden = (await settingsCatalogTexts(game)).join(" ");
      assert.ok(hidden.includes("Defeat this foe in the story to reveal achievement conditions."));
      assert.deepEqual(unlocked(), []);
      assert.ok(!hidden.includes("Big Octo"));

      game.loadSlot(1).setFlag(story, 1, { kind: "bool" })
        .setFlag(rematch + ".HaveRecordedTime", 0, { kind: "bool" }).enterMap("InsideJabuJabuBelly");
      await game.waitFor(() => unlocked().includes(green), 180);
      const revealed = await settingsCatalogTexts(game);
      assert.ok(revealed.includes("Defeat Big Octo"));
      assert.ok(revealed.includes("Big Octo - Master Time"));
      assert.deepEqual(unlocked(), [green]);

      game.loadSlot(0).setFlag(story, 0, { kind: "bool" })
        .setFlag(rematch + ".HaveRecordedTime", 1, { kind: "bool" })
        .setFlag(rematch + ".BestTimeFrame", 3600, { kind: "float" })
        .enterMap("EnemyMuseum");
      await game.waitFor(() => unlocked().includes(blue), 180);
      assert.deepEqual(unlocked(), [green, blue]);
      assert.deepEqual(game.faults, []);
    },
  },

  "counts story health and ignores health loaned by Hall encounters": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      const unlocked = () => (game.storedData("profile")?.["unlocked-base"] as { ids: string[] } | undefined)?.ids ?? [];
      game.setSetting("notifications", false);
      game.contentData({ placements: testPlacements });
      game.loadSlot(0).setPlayer({ maxLife: 36 }).enterMap("test-field");
      await game.frames(20, { dt: 0.1 });

      // During the handoff the player can already report borrowed hearts while the map is still the story map.
      game.setPlayer({ maxLife: 44 });
      await game.frames(1, { dt: 1 });
      game.enterMap("GanondorfStage");
      await game.frames(20, { dt: 0.1 });
      assert.ok(!unlocked().includes("ten-hearts"));

      game.loadSlot(1).setPlayer({ maxLife: 80 }).enterMap("BossRushIntervalRoom");
      await game.frames(20, { dt: 0.1 });
      assert.ok(!unlocked().includes("max-hearts"));

      game.setPlayer({ maxLife: 40 }).enterMap("test-field");
      await game.waitFor(() => unlocked().includes("ten-hearts"), 180);
      assert.ok(!unlocked().includes("max-hearts"));
      game.setPlayer({ maxLife: 80 });
      await game.waitFor(() => unlocked().includes("max-hearts"), 180);
    },
  },

  "waits for the game's actor name before the first single boss toast": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({
        placements: testPlacements,
        texts: { USen: { "ActorMsg/Enemy.msbt": { Enemy_DungeonBoss_Gohma_Name: "Fixture Gohma" } } },
      });
      game.seedStorage("profile", { unlocked: { revision: 2, ids: ["boss-gohma-story-clear"] } });
      game.loadSlot(0).setPlayer({ maxLife: 12 }).setFlag("Gohma_DefeatBoss", 1, { kind: "bool" })
        .setFlag("DreamWorld_TimeTrial.Enemy_DungeonBoss_Gohma.HaveRecordedTime", 1, { kind: "bool" })
        .setFlag("DreamWorld_TimeTrial.Enemy_DungeonBoss_Gohma.BestTimeFrame", 4800, { kind: "float" })
        .enterMap("EnemyMuseum");
      const toast = () => game.ui.nodes("hud").find((node) => node.text?.endsWith(" - Gold Time"))?.text;
      await game.waitFor(() => toast() !== undefined, 500);
      assert.equal(toast(), "Fixture Gohma - Gold Time");
      assert.deepEqual(game.faults, []);
    },
  },

  "matches the Gold and Master thresholds for each encounter independently": (_game, assert) => {
    const medals = catalog.filter((entry) => entry.bossTiming);
    assert.equal(bossChallenges.length, 28);
    assert.equal(medals.filter((entry) => entry.tier === "blue").length, 28);
    assert.equal(medals.filter((entry) => entry.tier === "red").length, 28);
    assert.equal(new Set(bossChallenges.map(({ clear }) => clear)).size, 28);
    assert.ok(regularIds.every((id) => !/^(first|all)-timed-boss-/.test(id)));

    const at = (frames: number, earned = ["boss-gohma-story-clear"]) => newAwards(new Set(earned), fixture({
      bossTime: (id) => id === "gohma" ? frames : undefined,
    }));
    assert.deepEqual(at(2400, []), []);
    assert.deepEqual(at(4801), []);
    assert.deepEqual(at(4800), ["boss-gohma-gold-time"]);
    assert.deepEqual(at(2401), ["boss-gohma-gold-time"]);
    assert.deepEqual(at(2400), ["boss-gohma-gold-time", "boss-gohma-master-time"]);
    const forest = (frames: number) => newAwards(new Set(["boss-stalfos-forest-story-clear"]), fixture({
      bossTime: (id) => id === "stalfos-forest" ? frames : undefined,
    }));
    assert.deepEqual(forest(1800), ["boss-stalfos-forest-gold-time", "boss-stalfos-forest-master-time"]);
    assert.deepEqual(forest(1801), ["boss-stalfos-forest-gold-time"]);


    assert.deepEqual(newAwards(new Set(["boss-stalfos-forest-story-clear", "boss-stalfos-shadow-story-clear"]), fixture({
      bossTime: (id) => id.startsWith("stalfos-") ? 24 * 120 : undefined,
    })), ["boss-stalfos-forest-gold-time", "boss-stalfos-shadow-gold-time", "boss-stalfos-shadow-master-time"]);
    assert.deepEqual(newAwards(new Set(), fixture({
      bossTime: (id) => id === "five-sages" ? 600 * 120 : undefined,
    })), ["boss-five-sages-gold-time", "boss-five-sages-master-time"]);
  },

  "uses completed native records and ignores an unrecorded gauntlet's default": (_game, assert) => {
    const flags = new Map<number, number>([[0x342c1141, 1], [0xb0e8bd12, 1], [0x760d7d87, 1]]);
    const times = new Map<number, number>([[0x09b4c038, 18000], [0x7a61a9fe, 216000], [0x2a08ea02, 2400]]);
    const read = () => readBossTimes((hash) => flags.get(hash) ?? null, (hash) => times.get(hash) ?? null);
    assert.deepEqual([...read()], [["spiritual-stones", 18000]]);
    assert.equal(formattedBossTime(read().get("spiritual-stones")), "02:30");
    assert.equal(formattedBossTime(read().get("five-sages")), "—");
    assert.equal(formattedBossTime(1919), "00:15", "display truncates without changing the time used for medals");
    assert.deepEqual(newAwards(new Set(), fixture({ bossTime: (id) => read().get(id) })),
      ["boss-spiritual-stones-gold-time", "boss-spiritual-stones-master-time"]);
  },

  "shows a boss target next to its saved time and awards each tier on a qualifying result": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      const record = "DreamWorld_TimeTrial.Enemy_DungeonBoss_Gohma.HaveRecordedTime";
      const best = "DreamWorld_TimeTrial.Enemy_DungeonBoss_Gohma.BestTimeFrame";
      const green = "boss-gohma-story-clear";
      const gold = "boss-gohma-gold-time";
      const master = "boss-gohma-master-time";
      const earned = () => game.storedData("profile")?.["unlocked-base"];
      game.contentData({ placements: testPlacements });
      game.ui.host("system/achievements", "settings");
      game.loadSlot(0).enterMap("test-field");
      const hidden = await settingsCatalogTexts(game);
      assert.ok(hidden.includes("Defeat this foe in the story to reveal achievement conditions."));
      assert.ok(!hidden.includes("Gohma - Gold Time"));
      assert.ok(!hidden.includes("Best time — · Target 00:40"));
      assert.equal(earned(), undefined);

      game.setFlag("Gohma_DefeatBoss", 1, { kind: "bool" });
      await game.frames(12, { dt: 0.1 });
      const revealed = await settingsCatalogTexts(game);
      assert.ok(revealed.includes("Gohma - Gold Time"));
      assert.ok(revealed.includes("Best time — · Target 00:40"));
      assert.deepEqual(earned(), { revision: 2, ids: [green] });

      game.enterMap("EnemyMuseum").setFlag(record, 1, { kind: "bool" }).setFlag(best, 5415, { kind: "float" });
      await game.frames(12, { dt: 0.1 });
      const missed = await settingsCatalogTexts(game);
      assert.ok(missed.includes("Best time 00:45 · Target 00:40"));
      assert.ok(missed.includes("Gohma - Gold Time"));
      assert.ok(missed.includes("Best time 00:45 · Target 00:20"));
      assert.deepEqual(earned(), { revision: 2, ids: [green] });

      game.setFlag(best, 4800, { kind: "float" });
      await game.frames(12, { dt: 0.1 });
      assert.ok((await settingsCatalogTexts(game)).includes("Best time 00:40 · Target 00:40"));
      assert.deepEqual(earned(), { revision: 2, ids: [green, gold] });

      game.setFlag(best, 2400, { kind: "float" });
      await game.frames(12, { dt: 0.1 });
      assert.ok((await settingsCatalogTexts(game)).includes("Best time 00:20 · Target 00:20"));
      assert.deepEqual(earned(), { revision: 2, ids: [green, gold, master] });

      game.loadSlot(1).setFlag(record, 0, { kind: "bool" });
      await game.frames(12, { dt: 0.1 });
      const reloaded = (await settingsCatalogTexts(game)).join(" ");
      assert.ok(!reloaded.includes("Best time 00:20"));
      assert.ok(reloaded.includes("Best time — · Target 00:20"));
      assert.deepEqual(earned(), { revision: 2, ids: [green, gold, master] });
    },
  },

  "awards skull milestones at 1, 10 and 100": (_game, assert) => {
    const earned = new Set(regularIds.filter((id) => !id.includes("skulltula")));
    earned.add(goldId);
    const at = (n: number) => newAwards(earned, fixture({
      held: () => 100,
      stat: (stat) => stat === "skulltulas" ? n : 0,
    }));
    assert.deepEqual(at(0), []);
    assert.deepEqual(at(1), ["first-skulltula"]);
    assert.deepEqual(at(9), ["first-skulltula"]);
    assert.deepEqual(at(10), ["first-skulltula", "skulltulas-10"]);
    assert.deepEqual(at(99), ["first-skulltula", "skulltulas-10"]);
    assert.deepEqual(at(100), ["first-skulltula", "skulltulas-10", "skulltulas-100"]);
  },

  "ignores Skulltula inventory grants and counts shared placement IDs once": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: testPlacements });
      game.loadSlot(0).enterMap("test-field").takeItem("Item_Token_Gold", 100, "script");
      for (const { id } of skulltulaPlacements.slice(0, 9)) game.checkPlace(id);
      await game.waitFor(() => game.storedData("profile")?.["unlocked-base"] !== undefined, 120);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-skulltula"] });

      game.checkPlace(skulltulaPlacements[9]!.id);
      await game.frames(3);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-skulltula", "skulltulas-10"] });
    },
  },

  "groups unlocks from a loaded save by rupee tier and shows Gold last": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      const remaining = new Set(["megaton-hammer", "first-skulltula", "skulltulas-10", "skulltulas-100"]);
      const earned = regularIds.filter((id) => !remaining.has(id));
      game.seedStorage("profile", { unlocked: { revision: 2, ids: earned } });
      game.contentData({ placements: testPlacements });
      game.setSetting("toast_animation", false);
      await game.frames(2);
      game.loadSlot(0).checkPlace(hammerChest);
      for (const { id } of skulltulaPlacements) game.checkPlace(id);
      game.enterMap("test-field");
      await game.waitFor(() => (game.storedData("profile")?.["unlocked-base"] as { ids: string[] })?.ids.includes(goldId), 180);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], {
        revision: 2, ids: [...earned, "megaton-hammer", "first-skulltula", "skulltulas-10", "skulltulas-100", goldId],
      });
      const toastText = () => game.ui.nodes("hud").filter((node) => node.kind === "Text").map((node) => node.text);
      for (const name of ["2 achievements unlocked", "Ten Gold Skulltula Tokens", "All Gold Skulltula Tokens", "Earn all base achievements"]) {
        await game.waitFor(() => toastText().includes(name), 300);
        assert.equal(game.ui.nodes("hud").filter((node) => !node.parent).length, 1);
      }
      await game.waitFor(() => game.ui.nodes("hud").length === 0, 360);
      assert.deepEqual(game.faults, []);
    },
  },

  "credits old reward flags without relying on inventory ownership": (_game, assert) => {
    const gear = fixture({ held: (item) => Number(item !== "Item_Token_Gold") });
    assert.deepEqual(newAwards(new Set(), gear), []);
    const story = fixture({ flag: (hash) => Number(hash === 0xd78d5af7 || hash === 0xee47df95) });
    assert.deepEqual(newAwards(new Set(), story), ["fairy-ocarina", "ocarina-of-time", "song-of-time"]);
    const fireArrowsReady = fixture({ flag: (hash) => hash === 0x110f26e4 ? 1 : 0 });
    assert.deepEqual(newAwards(new Set(), fireArrowsReady), []);
    const fireArrowsClaimed = fixture({ flag: (hash) => hash === 0x110f26e4 ? 0x4c0a63f4 : 0 });
    assert.deepEqual(newAwards(new Set(), fireArrowsClaimed), ["fire-arrows"]);
  },

  "keeps the Deku Shield as one achievement for purchases or a chest": (_game, assert) => {
    const shield = fixture({ reward: (id) => Number(id === "deku-shield") });
    assert.deepEqual(newAwards(new Set(), shield), ["deku-shield"]);
    assert.deepEqual(newAwards(new Set(["deku-shield"]), shield), []);
  },

  "provides a different hint for every hidden achievement": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.ui.host("system/achievements", "settings");
      const texts = await settingsCatalogTexts(game);
      assert.ok(texts.includes("Learn Every Song"));
      const hints = texts.flatMap((text, index) => text === "Hidden achievement" ? [texts[index + 1]] : []);
      const reveal = "Defeat this foe in the story to reveal achievement conditions.";
      const timed = catalog.filter((entry) => entry.bossTiming?.challenge.storyClear);
      assert.equal(hints.filter((hint) => hint === reveal).length, timed.length);
      const individual = hints.filter((hint) => hint !== reveal);
      const hidden = catalog.filter((entry) => entry.hidden);
      assert.equal(individual.length, hidden.length);
      for (const [index, hint] of individual.entries()) {
        assert.ok(hint && hint !== "The requirement is revealed when you earn it." && !hint.startsWith("achievement."),
          "Missing hint for " + hidden[index].id);
      }
      assert.equal(new Set(individual).size, hidden.length, "Each hidden achievement has its own hint");
    },
  },

  "recovers chest and collectible placements after the shared reader remains busy": async (_game, assert) => {
    const busy = new LimitError("64 reads wait already, every mod's together: ask again at a later frame");
    const warnings: unknown[] = [];
    let chestAttempts = 0;
    let collectibleAttempts = 0;
    const wait = async () => {};

    const chests = await readRewardChests(async (map) => {
      if (map !== "FireTemple") return [];
      if (++chestAttempts <= 5) throw busy;
      return testPlacements.FireTemple;
    }, (_map, error) => warnings.push(error), wait);

    const collectibles = await readCollectibleChecks([{ child: "KokiriForest_Child", adult: null }], async (map, actor) => {
      if (map !== "KokiriForest_Child" || actor !== "Enemy_Skulltula_Gold") return [];
      if (++collectibleAttempts <= 5) throw busy;
      return skulltulaPlacements;
    }, (_map, _actor, error) => warnings.push(error), wait);

    assert.deepEqual([...(chests.get("megaton-hammer") ?? [])], [hammerChest]);
    assert.equal(collectibles.skulltulas.size, 100);
    assert.deepEqual(warnings, []);
  },

  "shows the active save count on a milestone already earned in another save": (_game, assert) => {
    const entry = catalog.find(({ id }) => id === "skulltulas-10")!;
    const earned = new Set([entry.id]);
    assert.deepEqual(rowCounter(entry, { earned, progress: new Map([[entry.id, 10]]) }), { current: 10, target: 10 });
    assert.deepEqual(rowCounter(entry, { earned, progress: new Map([[entry.id, 1]]) }), { current: 1, target: 10 });
    assert.deepEqual(rowCounter(entry, { earned, progress: new Map() }), { current: "—", target: 10 });
  },

  "clears the previous save's counters on the title screen and preserves earned achievements": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: testPlacements });
      game.ui.host("system/achievements", "settings");
      // The fake game keeps its current flags when loading a slot that has never been saved.
      game.saveGame(1);
      game.loadSlot(0).enterMap("test-field").checkPlace(skulltulaPlacements[0]!.id);
      await game.frames(40);
      assert.ok((await settingsCatalogTexts(game)).includes("1 / 100"), "The first save shows one collected Skulltula.");

      game.setState({ mode: "title" });
      await game.frames(20, { dt: 0.1 });
      assert.ok(!(await settingsCatalogTexts(game)).includes("1 / 100"), "The title screen clears the previous save counter.");
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-skulltula"] });

      game.loadSlot(1).enterMap("test-field");
      await game.frames(40);
      game.checkPlace(skulltulaPlacements[1]!.id);
      await game.frames(20);
      const secondSave = (await settingsCatalogTexts(game)).filter((text) => text.endsWith(" / 100"));
      assert.deepEqual(secondSave, ["1 / 100"]);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["first-skulltula"] });
    },
  },

  "restores sidebar focus after the mouse leaves a hovered button": (_game, assert) => {
    assert.equal(sidebarHighlight(-1, "pause-toast-settings"), 3);
    assert.equal(sidebarHighlight(-1, undefined), -1);
    assert.equal(sidebarHighlight(0, "pause-toast-settings"), 3);
    assert.equal(sidebarHighlight(0, undefined), 0);
    assert.equal(sidebarHighlight(0, ""), -1);
    assert.equal(sidebarHighlight(1, "achievements-green"), -1);
  },

  "refreshes tracked placement flags when the native watcher takes a new baseline": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true).setSetting("notifications", false);
      game.contentData({ placements: testPlacements });
      game.loadSlot(0).enterMap("test-field");
      await game.frames(65);
      assert.equal(game.storedData("profile")?.["unlocked-base"], undefined);
      for (let index = 0; index < 65; index++) {
        game.checkPlace((0x10000 + index).toString(16).padStart(16, "0"));
      }
      game.checkPlace(hammerChest);
      await game.waitFor(() => game.storedData("profile")?.["unlocked-base"] !== undefined, 120);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["megaton-hammer"] });
      assert.deepEqual(game.faults, []);
    },
  },

  "records a purchase made in the game update immediately after opting in": {
    fake: true,
    run: async (game, assert) => {
      game.contentData({ placements: testPlacements });
      game.loadSlot(0).enterMap("test-field");
      await game.frames(10);
      game.setSetting("achievements_enabled", true);
      game.takeItem("Weapon_Shield_Deku", 1, "bought");
      await game.waitFor(() => game.storedData("save")?.["purchased-equipment"] !== undefined, 60);
      assert.deepEqual(game.storedData("save")?.["purchased-equipment"], ["deku-shield"]);
      assert.deepEqual(game.faults, []);
    },
  },

  "credits a previously opened Hammer chest without carrying the Hammer": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: testPlacements });
      game.checkPlace(hammerChest);
      for (const { id } of skulltulaPlacements.slice(0, 10)) game.checkPlace(id);
      game.ui.host("system/achievements", "settings");
      await game.frames(2);
      assert.equal(game.storedData("profile")?.["unlocked-base"], undefined);
      await game.frames(65);
      const lockedText = (await settingsCatalogTexts(game)).join(" ");
      assert.ok(lockedText.includes("Hidden achievement"));
      const hammerHint = "Look for a timed challenge high inside a volcanic temple.";
      assert.ok(lockedText.includes(hammerHint));
      for (const spoiler of [
        "A Sprout in the Sand",
        "Acquire the Hammer",
        "Obtain the Megaton Hammer.",
        "Acquire the Mirror Shield",
        "Learn Epona’s Song",
        "Scarecrow",
        "Found the Great Fairy of Hyrule Castle",
        "Receive the Spin Attack upgrade.",
        "Earn the bottle reward from the Poe Collector.",
      ]) {
        assert.ok(!lockedText.includes(spoiler), "A locked achievement exposed " + spoiler);
      }
      for (const goal of ["Find Every Tool", "Learn Every Song", "Find All the Great Fairies", "Collect Every Bottle", "Plant Every Magic Bean"]) {
        assert.ok(lockedText.includes(goal), "A general collection goal was hidden " + goal);
      }
      assert.ok(lockedText.includes("Collect all 16 tracked tools and spells in one save."));
      assert.ok(lockedText.includes("Learn all 13 songs in the achievement catalog in one save."));
      assert.ok(!lockedText.includes("{target}"), "Show the catalog's actual collection targets");
      game.enterMap("test-field");
      await game.frames(32);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["megaton-hammer", "first-skulltula", "skulltulas-10"] });
      assert.equal(game.storedData("global")?.unlocked, undefined);
      const page = (await settingsCatalogTexts(game)).join(" ");
      assert.ok(page.includes("Acquire the Hammer"));
      assert.ok(page.includes("Obtain the Megaton Hammer."));
      assert.ok(!page.includes(hammerHint));
      assert.ok(page.includes("10 / 100"));
      assert.ok(page.includes("All Gold Skulltula Tokens"));
      assert.ok(!page.includes("Get every achievement"));
      game.enterMap("test-village");
      await game.frames(2);
      assert.equal(game.logs.filter(({ text }) => text.startsWith("Unlocked achievement: ")).length, 3);
      assert.deepEqual(game.faults, []);
    },
  },

  "credits shop equipment already in an older save's inventory": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: testPlacements });
      game.loadSlot(0)
        .setHeld("Weapon_Shield_Deku", 1)
        .setHeld("Weapon_Shield_Hylian", 1)
        .setHeld("Armor_Adult_Goron", 1)
        .setHeld("Armor_Adult_Zora", 1)
        .setHeld("Item_Hammer", 1)
        .setHeld("Weapon_Shield_Mirror", 1)
        .enterMap("test-field");
      await game.frames(40);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], {
        revision: 2,
        ids: ["deku-shield", "hylian-shield", "goron-tunic", "zora-tunic"],
      });
      assert.equal(game.storedData("save")?.["purchased-equipment"], undefined);
    },
  },

  "keeps the Hammer chest check and records shield purchases": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: testPlacements });
      game.loadSlot(0).enterMap("test-field");
      game.takeItem("Item_Hammer", 1, "script");
      game.takeItem("Weapon_Shield_Mirror", 1, "script");
      await game.frames(32);
      assert.equal(game.storedData("profile")?.["unlocked-base"], undefined);
      game.checkPlace(hammerChest);
      await game.frames(3);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["megaton-hammer"] });
      game.takeItem("Weapon_Shield_Deku", 1, "bought");
      game.takeItem("Weapon_Shield_Hylian", 1, "bought");
      await game.frames(3);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], {
        revision: 2,
        ids: ["megaton-hammer", "deku-shield", "hylian-shield"],
      });
      assert.deepEqual(game.storedData("save")?.["purchased-equipment"], ["deku-shield", "hylian-shield"]);
      game.checkPlace(dekuShieldChest);
      game.checkPlace(hylianShieldChest);
      await game.frames(3);
      for (const id of ["deku-shield", "hylian-shield"]) {
        assert.equal(game.logs.filter(({ text }) => text === "Unlocked achievement: " + id).length, 1);
      }
      assert.deepEqual(game.faults, []);
    },
  },

  "saves purchases from an unsaved playthrough after equipment is lost": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: testPlacements });
      await game.frames(2);
      game.enterMap("test-field");
      await game.frames(40);
      assert.equal(game.saveSlot, null);

      game.takeItem("Weapon_Shield_Deku", 1, "bought");
      await game.frames(8);
      game.takeItem("Weapon_Shield_Hylian", 1, "bought");
      await game.frames(8);
      game.setHeld("Weapon_Shield_Deku", 0).setHeld("Weapon_Shield_Hylian", 0).saveGame(0);
      await game.frames(8);
      assert.deepEqual(game.storedData("save", 0)?.["purchased-equipment"], ["deku-shield", "hylian-shield"]);
    },
  },

  "keeps a purchase observed immediately before the first save or Save As": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.enterMap("test-field");
      await game.frames(4);

      game.takeItem("Weapon_Shield_Deku", 1, "bought").saveGame(0, { afterPickups: true });
      await game.frames(4);
      assert.deepEqual(game.storedData("save", 0)?.["purchased-equipment"], ["deku-shield"]);

      game.takeItem("Weapon_Shield_Hylian", 1, "bought").saveGame(1, { afterPickups: true });
      await game.frames(4);
      assert.deepEqual(game.storedData("save", 1)?.["purchased-equipment"], ["deku-shield", "hylian-shield"]);
      assert.deepEqual(game.storedData("save", 0)?.["purchased-equipment"], ["deku-shield"]);

      game.loadSlot(0);
      await game.frames(2);
      assert.deepEqual(game.storedData("save")?.["purchased-equipment"], ["deku-shield"]);
      game.loadSlot(1);
      await game.frames(2);
      assert.deepEqual(game.storedData("save")?.["purchased-equipment"], ["deku-shield", "hylian-shield"]);
      assert.deepEqual(game.faults, []);
    },
  },

  "earns shields from current and previously opened chests without a purchase": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.contentData({ placements: testPlacements });
      game.checkPlace(hylianShieldChest);
      game.loadSlot(0).enterMap("test-field");
      await game.waitFor(() => game.storedData("profile")?.["unlocked-base"] !== undefined, 180);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["hylian-shield"] });
      game.checkPlace(dekuShieldChest);
      await game.frames(3);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["hylian-shield", "deku-shield"] });
      assert.equal(game.storedData("save")?.["purchased-equipment"], undefined);
    },
  },

  "previews each rupee without granting an achievement": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.enterMap("test-field");
      game.ui.host("system/achievements", "settings");
      await game.frames(2);
      for (const tier of rupeeTiers) {
        game.ui.activate(game.ui.find({ focusKey: "preview-" + tier }));
        await game.waitFor(() => game.ui.nodes("hud").length > 0, 60);
        const toast = game.ui.nodes("hud").find((node) => !node.parent);
        assert.ok(toast);
        assert.equal(game.ui.text(toast), "");
        const gem = game.ui.find({ kind: "Canvas" }, { within: toast! });
        assert.ok(game.ui.canvas(gem).some((command) => command.op === "path"));
        await game.frames(28, { dt: 0.2 });
      }
      assert.equal(game.storedData("profile")?.["unlocked-base"], undefined);
      assert.deepEqual(game.faults, []);
    },
  },

  "uses the menu's right inset for the top-right toast preview": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true).setSetting("toast_animation", false);
      const menu = game.systemMod("interface");
      game.ui.host("system/achievements", "settings");
      game.enterMap("test-field");
      await game.frames(2);

      for (const [size, margin] of [[1, 27], [2, 54]]) {
        menu.setSetting("menu_size", size);
        await game.frames(1);
        game.ui.activate(game.ui.find({ focusKey: "preview-green" }));
        await game.waitFor(() => game.ui.nodes("hud").length > 0, 60);
        await game.frames(1);
        const toast = game.ui.nodes("hud").find((node) => !node.parent)!;
        const { x, width } = game.ui.layout(toast);
        assert.equal(1920 - x - width, margin, "the preview and the FPS counter use the same inset");
        await game.frames(28, { dt: 0.2 });
      }
      assert.deepEqual(game.faults, []);
    },
  },

  "honors toast settings while keeping previews and earning achievements available": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.setSetting("notifications", false);
      game.setSetting("toast_corner", 3);
      game.setSetting("toast_duration", 0);
      game.setSetting("toast_animation", false);
      game.setSetting("toast_details", false);
      game.contentData({ placements: testPlacements });
      game.checkPlace(hammerChest);
      game.enterMap("test-field");
      game.ui.host("system/achievements", "settings");
      await game.waitFor(() => game.storedData("profile")?.["unlocked-base"] !== undefined, 180);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["megaton-hammer"] });
      const preview = () => game.ui.nodes("hud").find((node) => !node.parent);
      assert.equal(preview(), undefined);
      game.ui.activate(game.ui.find({ focusKey: "preview-red" }));
      await game.frames(3);
      const toast = preview();
      assert.ok(toast);
      assert.equal(game.ui.text(toast), "");
      const box = game.ui.layout(toast!);
      assert.ok(box.x < 100 && box.y > 800);
      await game.frames(15, { dt: 0.2 });
      assert.ok(!preview());

      game.setSetting("toast_duration", 2);
      game.ui.activate(game.ui.find({ focusKey: "preview-red" }));
      await game.frames(17, { dt: 0.2 });
      assert.ok(preview());
      assert.deepEqual(game.faults, []);
    },
  },

  "scales the toast and gem at each selected size": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("achievements_enabled", true);
      game.setSetting("toast_animation", false);
      game.setSetting("toast_duration", 0);
      game.enterMap("test-field");
      game.ui.host("system/achievements", "settings");
      await game.frames(32);

      for (const [index, scale] of [1, 1.25, 1.5].entries()) {
        if (index > 0) {
          game.setSetting("toast_size", index);
          await game.frames(2);
        }
        game.ui.activate(game.ui.find({ focusKey: "preview-red" }));
        await game.waitFor(() => game.ui.nodes("hud").length > 0, 60);
        await game.frames(1);
        const toast = game.ui.nodes("hud").find((node) => !node.parent);
        assert.ok(toast);
        const gem = game.ui.find({ kind: "Canvas" }, { within: toast! });
        assert.ok(Math.abs(game.ui.layout(toast!).width - 402 * scale) <= 1);
        assert.ok(Math.abs(game.ui.layout(gem).height - 46 * scale) <= 1);
        await game.frames(15, { dt: 0.2 });
      }
      assert.deepEqual(game.faults, []);
    },
  },

  "starts disabled by default and preserves earned IDs after turning achievements off": {
    fake: true,
    run: async (game, assert) => {
      game.setSetting("toast_animation", false);
      game.contentData({ placements: testPlacements });
      game.checkPlace(hammerChest);
      game.enterMap("test-field");
      game.ui.host("system/achievements", "settings");
      await game.frames(8);
      assert.equal(game.storedData("profile")?.["unlocked-base"], undefined);
      assert.equal(game.ui.nodes("hud").length, 0);
      assert.ok(!game.ui.text().includes("Preview Toast"));

      game.setSetting("achievements_enabled", true);
      await game.waitFor(() => game.storedData("profile")?.["unlocked-base"] !== undefined, 120);
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["megaton-hammer"] });
      await game.waitFor(() => game.ui.nodes("hud").length > 0, 420);
      assert.ok(game.ui.text().includes("Preview Toast"));

      game.setSetting("achievements_enabled", false);
      for (const { id } of skulltulaPlacements.slice(0, 10)) game.checkPlace(id);
      await game.frames(2);
      game.enterMap("test-village");
      await game.frames(8, { dt: 0.2 });
      assert.equal(game.ui.nodes("hud").length, 0);
      assert.ok(!game.ui.text().includes("Preview Toast"));
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], { revision: 2, ids: ["megaton-hammer"] });

      game.setSetting("achievements_enabled", true);
      await game.waitFor(() => {
        const unlocked = game.storedData("profile")?.["unlocked-base"] as { ids: string[] } | undefined;
        return unlocked?.ids.includes("skulltulas-10");
      }, 60);
      assert.ok(game.ui.text().includes("Preview Toast"));
      assert.deepEqual(game.storedData("profile")?.["unlocked-base"], {
        revision: 2, ids: ["megaton-hammer", "first-skulltula", "skulltulas-10"],
      });
      assert.deepEqual(game.faults, []);
    },
  },

  "resolves each heart pickup or quest flag in a real save": {
    game: true,
    run: async (game, assert) => {
      await game.frames(60);
      const hearts = await readCollectibleChecks(destinations(), (map, actor) => read.placements(map, { actor }),
        (map, actor, error) => { throw new Error(map + " " + actor + ": " + String(error)); });
      assert.equal(hearts.bossContainers.size, 8);
      assert.equal(hearts.heartPieceFlags.size, 16);
      for (const id of hearts.bossContainers) {
        assert.equal(typeof flags.placement(id), "boolean");
        await game.frames(1);
      }
      let savedPieces = 0;
      for (const id of hearts.heartPieces) {
        if (flags.placement(id) !== null) savedPieces++;
        await game.frames(1);
      }
      assert.equal(savedPieces, 20);
      for (const name of hearts.heartPieceFlags) {
        assert.ok(flags.has(name), name + " should expose a saved quest flag");
        await game.frames(1);
      }
    },
  },

  "the game exposes the saved collectible checks on a real save": {
    game: true,
    run: async (game, assert) => {
      const byHash = (flags as typeof flags & { getByHash(hash: number): number | null }).getByHash;
      assert.equal(typeof byHash, "function");
      await game.frames(60);
      const savedSwitches = [...Object.entries(fairyChecks), ...Object.entries(beanChecks), ["scarecrow", scarecrowSongCheck] as const];
      for (const [id, hash] of savedSwitches) {
        const value = byHash(hash);
        assert.ok(value === 0 || value === 1, id + " should expose a saved Boolean");
        await game.frames(1);
      }
      for (const [index, hashes] of fairyThoughtChecks.entries()) {
        assert.ok(hashes.some((hash) => byHash(hash) !== null), "Unknown Fairy Thought at index " + index);
        await game.frames(1);
      }
      for (const [id, { hash }] of Object.entries(bottleChecks)) {
        assert.ok(byHash(hash) !== null, id + " should expose a saved bottle check");
      }
      assert.equal(byHash(-1), null);
    },
  },
} satisfies Tests;
