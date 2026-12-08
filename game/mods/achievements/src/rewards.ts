import { LimitError } from "longshot";
import { after } from "longshot/time";

export function readQueueFull(error: unknown): boolean {
  return error instanceof LimitError && error.message.includes("reads wait already");
}

function waitForRead(seconds: number): Promise<void> {
  return new Promise<void>((resolve) => { after(seconds, resolve); });
}

async function readPlacement<T>(
  request: () => Promise<readonly T[] | null>,
  onError: (error: unknown) => void,
  wait: (seconds: number) => Promise<void>,
): Promise<readonly T[]> {
  for (let attempt = 0; ; attempt++) {
    try {
      return await request() ?? [];
    } catch (error) {
      if (!readQueueFull(error)) {
        onError(error);
        return [];
      }
      // A full queue is temporary. Keep the map pending and back off while other mods use the reader.
      await wait(attempt < 3 ? 0.1 : 1);
    }
  }
}

/** Map placement drop names, as found in the player's original map files. */
const chestDrops: Readonly<Record<string, Readonly<Record<string, string>>>> = {
  InsideTheDekuTree: { Item_Range_SlingShot: "slingshot" },
  DodongoCavern: { Item_BombBag_Small: "bomb-bag", TBox_Shield_Deku: "deku-shield" },
  InsideJabuJabuBelly: { Item_Boomerang: "boomerang" },
  ForestTemple: { Item_Range_Bow: "bow" },
  Graveyard_Child: { TBox_Shield_Hylian: "hylian-shield" },
  Graveyard_Adult: { TBox_Shield_Hylian: "hylian-shield", Item_Hookshot: "hookshot" },
  WaterTemple: { Item_Longshot: "longshot" },
  FireTemple: { Item_Hammer: "megaton-hammer" },
  BottomOfTheWell: { Item_GlassTruth: "lens-of-truth", TBox_Shield_Deku: "deku-shield" },
  GerudoTrainingGround: { Item_Arrow_Ice: "ice-arrows" },
  KokiriForest_Child: { Item_Sword_Kokiri: "kokiri-sword" },
  KokiriForest_Adult: { Item_Sword_Kokiri: "kokiri-sword" },
  DesertColossus_Child: { Item_Gauntlet_Silver: "silver-gauntlets", Item_Shield_Mirror: "mirror-shield" },
  DesertColossus_Adult: { Item_Gauntlet_Silver: "silver-gauntlets", Item_Shield_Mirror: "mirror-shield" },
  SpiritTemple: { TBox_Shield_Deku: "deku-shield" },
  IceCavern: { Item_HeavyBoot: "iron-boots" },
  ShadowTemple: { Item_HoverBoot: "hover-boots" },
  InsideGanonCastle: { Item_Gauntlet_Gold: "golden-gauntlets" },
};

export const shopRewardItems: ReadonlyMap<string, string> = new Map([
  ["deku-shield", "Weapon_Shield_Deku"],
  ["hylian-shield", "Weapon_Shield_Hylian"],
  ["goron-tunic", "Armor_Adult_Goron"],
  ["zora-tunic", "Armor_Adult_Zora"],
]);

const shopRewards = new Map(Array.from(shopRewardItems, ([achievement, item]) => [item, achievement]));

export type ChestPlacement = {
  id: string;
  actor: string;
  params: Readonly<Record<string, unknown>>;
};

export async function readRewardChests(
  read: (map: string) => Promise<readonly ChestPlacement[] | null>,
  onError: (map: string, error: unknown) => void,
  wait = waitForRead,
): Promise<Map<string, Set<string>>> {
  const chests = new Map<string, Set<string>>();
  for (const [map, drops] of Object.entries(chestDrops)) {
    for (const placement of await readPlacement(() => read(map), (error) => onError(map, error), wait)) {
      const drop = placement.params.Drop__DropActor;
      if (!placement.actor.startsWith("Obj_TBox_") || typeof drop !== "string" || !Object.hasOwn(drops, drop)) continue;
      const reward = drops[drop]!;
      let ids = chests.get(reward);
      if (!ids) chests.set(reward, ids = new Set());
      ids.add(placement.id);
    }
  }
  return chests;
}

type Placement = {
  id: string;
  links?: readonly string[];
  params: unknown;
};

const bossDungeons = new Set([
  "InsideTheDekuTree", "DodongoCavern", "InsideJabuJabuBelly", "ForestTemple",
  "FireTemple", "WaterTemple", "ShadowTemple", "SpiritTemple",
]);

export type CollectibleChecks = {
  skulltulas: ReadonlySet<string>;
  bossContainers: ReadonlySet<string>;
  heartPieces: ReadonlySet<string>;
  heartPieceFlags: ReadonlySet<string>;
};

export async function readCollectibleChecks(
  maps: readonly { child: string | null; adult: string | null }[],
  read: (map: string, actor: string) => Promise<readonly Placement[] | null>,
  onError: (map: string, actor: string, error: unknown) => void,
  wait = waitForRead,
): Promise<CollectibleChecks> {
  const names = new Set(maps.flatMap(({ child, adult }) => [child, adult]).filter((map) => map !== null));
  // One marker is on the village's alternate adult map, which has no travel menu destination.
  const alternate = "KakarikoVillage_Adult_Alternative";
  const skulltulas = new Set<string>();
  const bossContainers = new Set<string>();
  const heartPieces = new Set<string>();
  const heartPieceFlags = new Set<string>();

  const placements = (map: string, actor: string) =>
    readPlacement(() => read(map, actor), (error) => onError(map, actor, error), wait);

  const scanMaps = [...new Set([...names, ...bossDungeons, alternate])];
  // Each worker reads one actor at a time, keeping the same budget as the Skulltula scan.
  const batchSize = 4;
  for (let start = 0; start < scanMaps.length; start += batchSize) {
    await Promise.all(scanMaps.slice(start, start + batchSize).map(async (map) => {
      if (names.has(map)) {
        for (const { id } of await placements(map, "Enemy_Skulltula_Gold")) skulltulas.add(id);
      }
      if (bossDungeons.has(map)) {
        for (const { id } of await placements(map, "Obj_Heart_Container")) bossContainers.add(id);
      }
      for (const { links, params } of await placements(map, "HeartPieceAnchor")) {
        const path = (params as { HeartPieceAnchor_GameDataPath?: unknown } | null)?.HeartPieceAnchor_GameDataPath;
        if (typeof path === "string" && path) {
          const name = path.slice(path.lastIndexOf("/") + 1);
          if (name) heartPieceFlags.add(name);
        } else {
          for (const id of links ?? []) heartPieces.add(id);
        }
      }
    }));
  }
  return { skulltulas, bossContainers, heartPieces, heartPieceFlags };
}

export function purchasedReward(item: string, reason: string): string | undefined {
  return reason === "bought" ? shopRewards.get(item) : undefined;
}
