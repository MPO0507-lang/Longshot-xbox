type Medal = "gold" | "master";

export type StoryClear = readonly (readonly [flag: number, values?: readonly number[]])[];

const gameCleared = 0xb4962fee; // IsGameClear survives the return from the ending.
const finalQuest = 0x746f47c0; // Step_Defeat_Ganon
const complete = 0x4c0a63f4;
const postFight = (quest: number, step: number) => [quest, [step, complete]] as const;
const warpAfterFight = 0xd52b1014; // GoToWarpPoint

export type BossChallenge = {
  readonly id: string;
  readonly name: string;
  readonly actor?: string;
  readonly fallbackActor?: string;
  readonly variant?: string;
  readonly storyClear?: StoryClear;
  readonly clear: number;
  readonly recorded?: number;
  readonly best: number;
  readonly gold: number;
  readonly master: number;
};

export type BossTiming = { readonly challenge: BossChallenge; readonly medal: Medal };
export type BossTimes = ReadonlyMap<string, number>;
export type BossNames = ReadonlyMap<string, string>;

// Native record hashes paired with medal thresholds in seconds (see README for sources).
// Sources for the thresholds are listed in the Achievements README.
export const bossChallenges: readonly BossChallenge[] = [
  { id: "gohma", name: "Gohma", actor: "Enemy_DungeonBoss_Gohma",
    storyClear: [[0x6b093b51], postFight(0x7d776b61, warpAfterFight)],
    clear: 0x1f0471b5, best: 0x2a08ea02, gold: 40, master: 20 },
  { id: "wolfos", name: "Wolfos", actor: "Enemy_Wolfos",
    storyClear: [[0x87e9149d], [0xb9bb5595]], // Sacred Forest Meadow or Spirit Temple
    clear: 0xf687505b, best: 0xdc07c5eb, gold: 20, master: 10 },
  { id: "lizalfos", name: "Lizalfos", actor: "Enemy_MiddleBoss_Lizalfos",
    storyClear: [[0xdba3c3ef], [0xccf631b5]], // Either Dodongo's Cavern room
    clear: 0x9b02fc39, best: 0x0d19df8f, gold: 30, master: 15 },
  { id: "king-dodongo", name: "King Dodongo", actor: "Enemy_DungeonBoss_Dodongo",
    storyClear: [postFight(0x1002b466, 0x3ecd8c01)], // EscapeDungeon
    clear: 0xc6dbcd89, best: 0xea03bc37, gold: 40, master: 20 },
  { id: "big-octo", name: "Big Octo", actor: "Enemy_MiddleBoss_BigOcto",
    storyClear: [[0x26c6448d]],
    clear: 0xa123a92b, best: 0x5418e94b, gold: 40, master: 20 },
  { id: "barinade", name: "Barinade", actor: "Enemy_DungeonBoss_Barinade",
    storyClear: [postFight(0x5bca02a6, 0x84be6ff1)], // Step14
    clear: 0xa34ef2df, best: 0xde7c2f26, gold: 90, master: 60 },
  { id: "stalfos-forest", name: "Stalfos", actor: "Enemy_Stalfos", variant: "forest",
    storyClear: [[0x7a0dfb05], [0x3fde3897]], // Forest Temple's key and bow rooms
    clear: 0x65703b87, best: 0x86ad803a, gold: 30, master: 15 },
  { id: "meg", name: "Meg, Firstborn", actor: "Enemy_MiddleBoss_Poe_Meg",
    storyClear: [[0x53a6cb87]],
    clear: 0xc4156eb2, best: 0xa25030bf, gold: 30, master: 15 },
  { id: "phantom-ganon", name: "Phantom Ganon", actor: "Enemy_DungeonBoss_PhantomGanon",
    storyClear: [postFight(0xa9632cca, 0x5daeca58)], // Step09
    clear: 0x99ae3aa1, best: 0x816bf2d2, gold: 120, master: 100 },
  { id: "flare-dancer", name: "Flare Dancer", actor: "Enemy_MiddleBoss_FlareDancer",
    storyClear: [[0x1c797129], [0x6840e510]], // Either Fire Temple encounter
    clear: 0x1a9d5862, best: 0x8d4e84c2, gold: 60, master: 45 },
  { id: "volvagia", name: "Volvagia", actor: "Enemy_DungeonBoss_Volvagia",
    storyClear: [postFight(0xeea87aec, warpAfterFight)],
    clear: 0x1f86c340, best: 0xf92c42de, gold: 150, master: 105 },
  { id: "white-wolfos", name: "White Wolfos", actor: "Enemy_Wolfos_White",
    storyClear: [[0x3e9fae66]], // Ice Cavern's room clear
    clear: 0x7c319161, best: 0xa96b6448, gold: 20, master: 10 },
  { id: "dark-link", name: "Dark Link", actor: "Enemy_MiddleBoss_DarkLink",
    storyClear: [[0x8341428a], [0xee3c66d4]], // Death and the following room clear
    clear: 0x69c0ada4, best: 0xf8e4f880, gold: 45, master: 30 },
  { id: "morpha", name: "Morpha", actor: "Enemy_DungeonBoss_Morpha",
    storyClear: [postFight(0x560a64af, 0xa594ed54)], // Step08
    clear: 0x46eea1f7, best: 0x30c730d8, gold: 80, master: 40 },
  { id: "dead-hand", name: "Dead Hand", actor: "Enemy_DeadHand",
    storyClear: [[0xf2a863c4], [0xdcb291f6]], // Bottom of the Well or Shadow Temple
    clear: 0xd7dc43e4, best: 0x754fee44, gold: 30, master: 15 },
  { id: "stalfos-shadow", name: "Stalfos", actor: "Enemy_Stalfos", variant: "shadow",
    storyClear: [[0xe3a931bd]], // The two Stalfos on the Shadow Temple ship
    clear: 0xc2444038, best: 0xce8ade7c, gold: 45, master: 30 },
  { id: "bongo-bongo", name: "Bongo Bongo", actor: "Enemy_DungeonBoss_BongoBongo",
    storyClear: [postFight(0x7a91dbd5, warpAfterFight)],
    clear: 0x7690a323, best: 0xb24f8ef6, gold: 60, master: 45 },
  { id: "gerudo-thief", name: "Gerudo Thief", actor: "Enemy_MiddleBoss_GerudoThief",
    storyClear: [[0x2b24842a], [0x88bb5813], [0x27bcb659], [0xedfe9d87]], // Any carpenter's guard
    clear: 0x297aaac1, best: 0x61480993, gold: 20, master: 10 },
  { id: "dinolfos", name: "Dinolfos", actor: "Enemy_Dinolfos",
    storyClear: [[0x86f8511a], [0x1c7725f8], [0x5d840f9e]], // Crater, training ground or castle tower
    clear: 0xb110109c, best: 0xb821d957, gold: 30, master: 15 },
  { id: "iron-knuckle-silver", name: "Iron Knuckle", actor: "Enemy_IronKnuckle_Silver", variant: "silver",
    storyClear: [[0x920429ac], [0x42773288]], // Spirit Temple's Silver encounters
    clear: 0x8399d183, best: 0x05754899, gold: 30, master: 20 },
  { id: "iron-knuckle-nabooru", name: "Iron Knuckle", actor: "Enemy_MiddleBoss_IronKnuckle_Nabooru",
    fallbackActor: "Enemy_IronKnuckle_Silver", variant: "nabooru",
    storyClear: [[0xe9547a14]],
    clear: 0x98c6d740, best: 0x55ef1de6, gold: 30, master: 20 },
  { id: "twinrova", name: "Twinrova", actor: "Enemy_DungeonBoss_Twinrova",
    storyClear: [[0xcf905bc3], postFight(0x19189e9d, 0x0be69809)], // Step10
    clear: 0xe82f85d7, best: 0x562661ba, gold: 270, master: 240 },
  { id: "iron-knuckle-pair", name: "Iron Knuckle Pair", actor: "EnemyTeam_IronKnuckle",
    storyClear: [[0xa03ca29b]], // Both castle Iron Knuckles
    clear: 0x75312feb, best: 0x410e1572, gold: 30, master: 20 },
  { id: "ganondorf", name: "Ganondorf", actor: "Enemy_DungeonBoss_Ganondorf",
    // The story advances from Step06 after this fight. Its enum values are hashes, not an ordered count.
    storyClear: [[gameCleared], [finalQuest, [0x21d6fa38, 0xee867c27, 0xa594ed54, 0x5daeca58, complete]]],
    clear: 0x6c7dc29e, best: 0xda8443ca, gold: 180, master: 150 },
  { id: "ganon", name: "Ganon", actor: "Enemy_DungeonBoss_Ganon",
    storyClear: [[gameCleared], [finalQuest, [complete]]],
    clear: 0xa1aa65f9, best: 0x040ecdb0, gold: 210, master: 150 },
  { id: "spiritual-stones", name: "Trial of the Spiritual Stones", clear: 0x342c1141,
    recorded: 0x760d7d87, best: 0x09b4c038, gold: 180, master: 150 },
  { id: "five-sages", name: "Trial of the Five Sages", clear: 0xb0e8bd12,
    recorded: 0x90842d14, best: 0x7a61a9fe, gold: 720, master: 600 },
  { id: "hero-of-time", name: "Trial of the Hero of Time", clear: 0x7fe0addf,
    recorded: 0x6f2aac8f, best: 0xe90af37b, gold: 1200, master: 900 },
];

export function bossStoryId(challenge: BossChallenge): string {
  return "boss-" + challenge.id + "-story-clear";
}

export function bossMedalId(challenge: BossChallenge, medal: Medal): string {
  return `boss-${challenge.id}-${medal}-time`;
}

// The game's 30-minute timer limit is stored as 216,000 frame units.
const timerFramesPerSecond = 120;

export function medalTargetFrames({ challenge, medal }: BossTiming): number {
  return challenge[medal] * timerFramesPerSecond;
}

export function readBossTimes(readFlag: (hash: number) => number | null, readTime: (hash: number) => number | null): BossTimes {
  const times = new Map<string, number>();
  for (const { id, clear, recorded, best } of bossChallenges) {
    if (readFlag(clear) !== 1 || (recorded !== undefined && readFlag(recorded) !== 1)) continue;
    const frames = readTime(best);
    if (frames !== null && Number.isFinite(frames) && frames > 0) times.set(id, frames);
  }
  return times;
}

export function formattedBossTime(frames: number | undefined): string {
  if (frames === undefined) return "—";
  const elapsed = Math.floor(frames / timerFramesPerSecond);
  const minutes = Math.floor(elapsed / 60);
  const seconds = elapsed % 60;
  return String(minutes).padStart(2, "0") + ":" + String(seconds).padStart(2, "0");
}

export function bossTime(timing: BossTiming | undefined, times: BossTimes | undefined): number | undefined {
  return timing && times?.get(timing.challenge.id);
}

export function bossActorName(challenge: BossChallenge | undefined, names: BossNames | undefined): string | undefined {
  const actor = challenge?.actor;
  return actor ? names?.get(actor) : undefined;
}
