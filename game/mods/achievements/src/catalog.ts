import { beanChecks, bottleChecks, fairyChecks, fairyThoughtChecks, scarecrowSongCheck } from "./checks.ts";
import { bossChallenges, bossMedalId, bossStoryId, medalTargetFrames } from "./boss-challenges.ts";
import type { BossChallenge, BossTiming, StoryClear } from "./boss-challenges.ts";

export type RupeeTier = "green" | "blue" | "red";
export type Stat = "bossContainers" | "heartPieces" | "maxHearts" | "skulltulas";

type Held = { readonly items: readonly string[] };
type Saved = { readonly flags: readonly number[]; readonly minimum?: number };
type Reward = { readonly reward: string; readonly flags: readonly number[]; readonly completion?: number };
type Check = Held | Saved | Reward;
export type Metric = Check | { readonly stat: Stat } | { readonly members: readonly Check[] }
  | { readonly bossTiming: BossTiming } | { readonly storyClear: StoryClear };

export type Achievement = {
  readonly id: string;
  readonly tier: RupeeTier;
  readonly target?: number;
  readonly track?: boolean;
  readonly hidden?: boolean;
  readonly bossTiming?: BossTiming;
  readonly bossStory?: BossChallenge;
  readonly text?: { readonly title: string; readonly description: string; readonly hint?: string };
};

type BuiltInAchievement = Achievement & { readonly metric: Metric };
type Member = BuiltInAchievement & { readonly metric: Check };

const saved = (...flags: number[]): Saved => ({ flags });
const reward = (id: string, flags: readonly number[] = [], completion?: number): Reward =>
  ({ reward: id, flags, completion });

// A challenge step is stored as the hash of its current enum value.
const complete = 0x4c0a63f4;

const maskSalesmanQuest = 0xea010310;
// Step02 records the first sale. All later steps preserve it.
const firstMaskSaleSteps = [
  0x0e5afad8, 0x129d5e69, 0x99929480, 0x6f917dfe, 0x27f660fe, 0xb2f4850c, 0x0b956482,
  0x5cde171f, 0x21d6fa38, 0x57867810, 0x93fac001, 0xee867c27, 0xa594ed54, complete,
];

const fairies: readonly Member[] = Object.entries(fairyChecks).map(([id, hash]) => ({
  id: "fairy-" + id,
  tier: "blue",
  metric: saved(hash),
}));

const bottles: readonly Member[] = Object.entries(bottleChecks).map(([id, { hash, count }]) => ({
  id: "bottle-" + id,
  tier: id === "ruto" ? "green" : "blue",
  metric: { flags: [hash], minimum: count },
}));

// A chest can also leave a distinct, saved reward-event flag in the Switch 2 game's data.
const tools: readonly Member[] = [
  { id: "slingshot", tier: "green", metric: reward("slingshot", [0x2321be56]) },
  // The starting chest, Goron City's reward, or the Bombchu Bowling upgrade.
  { id: "bomb-bag", tier: "green", metric: reward("bomb-bag", [0x437624ed, 0x1fb5294d, 0xcdd1c1dd]) },
  { id: "boomerang", tier: "green", metric: reward("boomerang", [0xad8aad2f]) },
  { id: "bow", tier: "green", metric: reward("bow", [0xf4bf994d]) },
  { id: "hookshot", tier: "green", metric: reward("hookshot", [0x8da37163]) },
  { id: "longshot", tier: "green", metric: reward("longshot", [0xca5e0460]) },
  { id: "megaton-hammer", tier: "green", metric: reward("megaton-hammer", [0xea7eee11]) },
  { id: "lens-of-truth", tier: "green", metric: reward("lens-of-truth", [0xd18a4554]) },
  { id: "fairy-ocarina", tier: "green", metric: saved(0xd78d5af7) }, // Saria's farewell
  { id: "ocarina-of-time", tier: "green", metric: saved(0xee47df95) }, // The moat pickup and song lesson
  { id: "fire-arrows", tier: "blue", metric: reward("fire-arrows", [], 0x110f26e4) },
  { id: "ice-arrows", tier: "blue", metric: reward("ice-arrows", [0x9fe47409]) },
  { id: "light-arrows", tier: "green", metric: saved(0x01d0a36b) }, // Story reward
];

const biggoronSwordQuest = 0x26a2e01c;
const equipment: readonly Member[] = [
  { id: "kokiri-sword", tier: "green", metric: reward("kokiri-sword", [0xef3af41e]) },
  { id: "master-sword", tier: "green", metric: saved(0x29cab581) }, // The first pedestal cutscene
  { id: "giants-knife", tier: "blue", metric: reward("giants-knife", [0x1e824efa, 0x720df203], biggoronSwordQuest) },
  { id: "biggoron-sword", tier: "red", metric: reward("biggoron-sword", [], biggoronSwordQuest) },
  { id: "deku-shield", tier: "green", metric: reward("deku-shield") },
  { id: "hylian-shield", tier: "green", metric: reward("hylian-shield") },
  { id: "mirror-shield", tier: "green", metric: reward("mirror-shield", [0xa5c26a76]) },
  { id: "goron-tunic", tier: "green", metric: reward("goron-tunic", [0x56f40096]) }, // Darunia Jr.'s reward and door
  { id: "zora-tunic", tier: "green", metric: reward("zora-tunic", [0x92a91880]) }, // King Zora's reward dialogue
  { id: "iron-boots", tier: "green", metric: reward("iron-boots", [0x992c9bc4]) },
  { id: "hover-boots", tier: "green", metric: reward("hover-boots", [0x53ce6b39]) },
  { id: "goron-bracelet", tier: "green", metric: saved(0xe88f015e) },
  { id: "silver-gauntlets", tier: "green", metric: reward("silver-gauntlets", [0x540686fa]) },
  { id: "golden-gauntlets", tier: "green", metric: reward("golden-gauntlets", [0xc4a6ba62]) },
  { id: "silver-scale", tier: "blue", metric: saved(0x697507aa) }, // Diving prize claimed
  { id: "golden-scale", tier: "blue", metric: saved(0x2079723b) }, // Fishing prize claimed
  { id: "gerudo-token", tier: "green", metric: saved(0xb8cf4439) },
];

// The teaching cutscenes leave their own flags. Cheats can set the inventory's learned bits.
const songs: readonly Member[] = [
  { id: "zeldas-lullaby", tier: "green", metric: saved(0x2cd669e8) },
  { id: "sarias-song", tier: "green", metric: saved(0x35307feb) },
  { id: "song-of-time", tier: "green", metric: saved(0xee47df95) },
  { id: "song-of-storms", tier: "green", metric: saved(0x9e1efba1) },
  { id: "eponas-song", tier: "blue", metric: saved(0xdb8433f7) },
  { id: "suns-song", tier: "blue", metric: saved(0xa9413095) },
  { id: "scarecrows-song", tier: "blue", metric: saved(scarecrowSongCheck) },
  { id: "minuet-of-forest", tier: "green", metric: saved(0x5a4adf3f) },
  { id: "bolero-of-fire", tier: "green", metric: saved(0x00a58fee) },
  { id: "serenade-of-water", tier: "green", metric: saved(0xe6a9843d) },
  { id: "nocturne-of-shadow", tier: "green", metric: saved(0x4c85aed3) },
  { id: "requiem-of-spirit", tier: "green", metric: saved(0xa7bb21fb) },
  { id: "prelude-of-light", tier: "green", metric: saved(0xac5d3561) },
];

const groupTotal = (id: string, rows: readonly Member[]): BuiltInAchievement => ({
  id, tier: "red", metric: { members: rows.map(({ metric }) => metric) }, target: rows.length, track: true,
});

const beanPlots = Object.entries(beanChecks).map(([id, hash]) => ({ id, check: saved(hash) }));
const plantedBeans = { members: beanPlots.map(({ check }) => check) };
const fairyThoughts = { members: fairyThoughtChecks.map((hashes) => saved(...hashes)) };
const bossStoryAchievements: readonly BuiltInAchievement[] = bossChallenges.flatMap((challenge): BuiltInAchievement[] => {
  if (!challenge.storyClear) return [];
  return [{
    id: bossStoryId(challenge),
    tier: "green",
    metric: { storyClear: challenge.storyClear },
    bossStory: challenge,
    hidden: true,
  }];
});
const bossMedalAchievements: readonly BuiltInAchievement[] = bossChallenges.flatMap((challenge) =>
  (["gold", "master"] as const).map((medal): BuiltInAchievement => {
    const bossTiming = { challenge, medal };
    return {
      id: bossMedalId(challenge, medal),
      tier: medal === "gold" ? "blue" : "red",
      metric: { bossTiming },
      bossTiming,
    };
  }),
);
const skulltulaTokens = { stat: "skulltulas" } as const;
const spellFairies = fairies.filter(({ id }) => ["fairy-death-mountain", "fairy-zoras-fountain", "fairy-desert-colossus"].includes(id));

const baseCatalog: readonly BuiltInAchievement[] = [
  // Reveal named rewards, songs and discovery locations only after they are earned.
  ...[...tools, ...equipment, ...songs, ...fairies, ...bottles].map((entry) => ({ ...entry, hidden: true })),
  { id: "first-boss-container", tier: "green", metric: { stat: "bossContainers" } },
  { id: "first-heart-piece", tier: "green", metric: { stat: "heartPieces" } },
  { id: "first-container-from-pieces", tier: "green", metric: { stat: "heartPieces" }, target: 4, track: true },
  { id: "ten-hearts", tier: "blue", metric: { stat: "maxHearts" }, target: 10, track: true },
  { id: "max-hearts", tier: "red", metric: { stat: "maxHearts" }, target: 20, track: true },
  { id: "first-bean", tier: "blue", metric: plantedBeans, track: true },
  { id: "two-beans", tier: "blue", metric: plantedBeans, target: 2, track: true },
  { id: "secret-bean", tier: "blue", metric: saved(beanChecks["desert-colossus"]), hidden: true },
  { id: "forest-beans", tier: "blue", metric: { members: [
    saved(beanChecks["kokiri-forest"]), saved(beanChecks["lost-woods-bridge"]), saved(beanChecks["lost-woods-scrubs"]),
  ] }, target: 3, hidden: true },
  { id: "all-beans", tier: "red", metric: plantedBeans, target: beanPlots.length, track: true },
  { id: "first-fairy-thought", tier: "green", metric: fairyThoughts },
  { id: "ten-fairy-thoughts", tier: "blue", metric: fairyThoughts, target: 10, track: true },
  { id: "all-fairy-thoughts", tier: "red", metric: fairyThoughts, target: fairyThoughtChecks.length, track: true },
  { id: "first-mask-sale", tier: "blue", metric: { storyClear: [[maskSalesmanQuest, firstMaskSaleSteps]] } },
  { id: "mask-of-truth", tier: "red", metric: { storyClear: [[maskSalesmanQuest, [complete]]] }, hidden: true },
  { id: "first-skulltula", tier: "green", metric: skulltulaTokens },
  { id: "skulltulas-10", tier: "blue", metric: skulltulaTokens, target: 10, track: true },
  { id: "skulltulas-100", tier: "red", metric: skulltulaTokens, target: 100, track: true },
  ...bossStoryAchievements,
  ...bossMedalAchievements,
  groupTotal("all-great-fairies", fairies),
  groupTotal("all-bottles", bottles),
  groupTotal("all-tools", [...tools, ...spellFairies]),
  groupTotal("all-equipment", equipment),
  groupTotal("all-songs", songs),
];

// Only definitions created in this catalog can belong to Gold's required set.
const goldRequirements = new WeakSet<Achievement>(baseCatalog);
export const catalog = Object.freeze(baseCatalog.map((entry) => Object.freeze(entry)));

export function countsTowardGold(entry: Achievement): boolean {
  return goldRequirements.has(entry);
}

export const goldId = "get-every-achievement";

export function hasAllBaseAchievements(earned: ReadonlySet<string>): boolean {
  return baseCatalog.every(({ id }) => earned.has(id));
}

const ids = new Set([goldId]);
export const trackedItems = new Set<string>();
for (const { id, metric, target = 1 } of catalog) {
  if (ids.has(id)) throw new Error("Duplicate achievement ID: " + id);
  ids.add(id);
  if (!Number.isSafeInteger(target) || target < 1) throw new Error("Invalid achievement target: " + id);
  for (const check of "members" in metric ? metric.members : [metric]) {
    if ("items" in check) for (const name of check.items) trackedItems.add(name);
  }
}

export type ProgressSource = {
  held(item: string): number | null;
  flag(hash: number): number | null;
  reward(id: string): number | null;
  stat(stat: Stat): number | null;
  bossTime(challenge: string): number | undefined;
};

export function progressReader(source: ProgressSource): (metric: Metric) => number | null {
  const values = new Map<string | number, number | null>();
  const totals = new Map<Metric, number | null>();
  const cached = (key: string | number, read: () => number | null) => {
    if (!values.has(key)) values.set(key, read());
    return values.get(key) ?? null;
  };
  function readCheck(check: Check): number | null {
    if ("items" in check) {
      return maximum(check.items.map((name) => cached(name, () => source.held(name))));
    }
    if ("reward" in check) {
      let hasSavedFlag = false;
      for (const hash of check.flags) {
        const value = cached(hash, () => source.flag(hash));
        if ((value ?? 0) > 0) return 1;
        hasSavedFlag ||= value !== null;
      }
      const completion = check.completion;
      const completed = completion === undefined ? null : cached(completion, () => source.flag(completion));
      if (completed === complete) return 1;
      const acquired = cached(check.reward, () => source.reward(check.reward));
      return acquired ?? (hasSavedFlag || completed !== null ? 0 : null);
    }
    const value = maximum(check.flags.map((hash) => cached(hash, () => source.flag(hash))));
    return value === null ? null : Number(value >= (check.minimum ?? 1));
  }
  function readStoryClear(checks: StoryClear): number | null {
    let found = false;
    for (const [hash, values] of checks) {
      const value = cached(hash, () => source.flag(hash));
      if (value === null) continue;
      if (values ? values.includes(value) : value === 1) return 1;
      found = true;
    }
    return found ? 0 : null;
  }

  return (metric) => {
    if (!totals.has(metric)) {
      if ("members" in metric) {
        const members = metric.members.map(readCheck);
        totals.set(metric, members.some((value) => value !== null) ? members.filter((value) => (value ?? 0) > 0).length : null);
      } else if ("storyClear" in metric) {
        totals.set(metric, readStoryClear(metric.storyClear));
      } else if ("bossTiming" in metric) {
        const time = source.bossTime(metric.bossTiming.challenge.id);
        totals.set(metric, time === undefined ? null : Number(time <= medalTargetFrames(metric.bossTiming)));
      } else {
        totals.set(metric, "stat" in metric ? cached(metric.stat, () => source.stat(metric.stat)) : readCheck(metric));
      }
    }
    return totals.get(metric) ?? null;
  };
}

function maximum(values: readonly (number | null)[]): number | null {
  const known = values.filter((value) => value !== null);
  return known.length ? Math.max(...known) : null;
}

export function newAwards(earned: ReadonlySet<string>, read: ReturnType<typeof progressReader>): string[] {
  const awards = new Set<string>();
  let remaining = 0;
  for (const entry of catalog) {
    const { id, metric, bossTiming, target = 1 } = entry;
    if (earned.has(id)) continue;
    // The catalog visits story clears first, so an imported save can credit both in one pass.
    const story = bossTiming?.challenge.storyClear ? bossStoryId(bossTiming.challenge) : undefined;
    const earnedBiggoronSword = id === "giants-knife" && earned.has("biggoron-sword");
    if (earnedBiggoronSword || ((!story || earned.has(story) || awards.has(story)) && (read(metric) ?? 0) >= target)) {
      awards.add(id);
    } else if (countsTowardGold(entry)) remaining++;
  }
  if (remaining === 0 && !earned.has(goldId)) awards.add(goldId);
  return [...awards];
}
