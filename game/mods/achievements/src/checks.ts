// Persistent GameData checks cross-referenced against the Ocarina Atlas v2.6.0 tracker.
// Each hash identifies one game flag. Alternative flags for one collectible count once.
export const fairyChecks = {
  "hyrule-castle": 0x8fa2608e,
  "death-mountain": 0x6d0523e3,
  "death-mountain-crater": 0xe36744cf,
  "zoras-fountain": 0xca320c10,
  "desert-colossus": 0x75b6f007,
  "ganons-castle": 0x1330a253,
} as const;

export const beanChecks = {
  "kokiri-forest": 0xb55acadd,
  "lost-woods-bridge": 0x5ebf7c8b,
  "lost-woods-scrubs": 0x610eb13c,
  "graveyard": 0x274b7e3d,
  "death-mountain-trail": 0xf2ceba92,
  "death-mountain-crater": 0x562fab76,
  "zoras-river": 0x5eea40a6,
  "lake-hylia": 0xb0377637,
  "gerudo-valley": 0x50a1775e,
  "desert-colossus": 0x2a1c58ce,
} as const;

export const bottleChecks = {
  "cuccos": { hash: 0x7a7961c3, count: 1 },
  "talon": { hash: 0x084da83f, count: 1 },
  "ruto": { hash: 0x77dc0488, count: 1 },
  "potion-shop": { hash: 0x4d62de75, count: 1 },
  "poe-collector": { hash: 0xe3407cee, count: 500 },
} as const;

export const fairyThoughtChecks = [
  [0x2e9d02ca],
  [0x444057da],
  [0xbb7912c6],
  [0x304c49c8],
  [0x8b8f3a34],
  [0xea520731],
  [0x668de3c8],
  [0x74f0b017, 0x8199eea2, 0xda186a0e, 0x61b1d5c1],
  [0x8e8f3ae5],
  [0x00f5171f],
  [0x151ed981],
  [0xed1a38ad],
  [0x4ac77991],
  [0x87917159],
  [0x80dffa7d],
  [0x494cf2ac],
  [0xd74884be],
  [0x39885d67],
  [0xa2c78425],
] as const;

export const scarecrowSongCheck = 0x5e86fb4d;
