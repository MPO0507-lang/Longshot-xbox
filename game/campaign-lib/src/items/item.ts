// The item structure (`data/items/<id>/item.json`, "flame.item/1"): an item of the campaign and its upgrade path. Its API
// is game/mods/campaign-items/docs/item.md, its JSON Schema game/mods/campaign-items/schemas/item.schema.json; this file is its reader, the one the systems use.
//
// An item is built on one of the game's items (`from`: its behaviour, its pause-menu slot) and climbs tiers: each tier
// is an item of its own in the game (its name, its icon, its stats, its look), and an upgrade gives the next tier in
// place of the one before.

import {
  At,
  FLAG,
  GAME_NAME,
  ID,
  type Json,
  type Localized,
  type Versions,
  boxed,
  list,
  localized,
  number,
  object,
  optional,
  path,
  readFile,
  text,
} from "../data/read.ts";

/** What an item is, for the systems that treat kinds apart (the debug page groups them; a weapon has a damage). */
export type ItemKind = "weapon" | "shield" | "tool" | "material" | "key";
export const KINDS: readonly ItemKind[] = ["weapon", "shield", "tool", "material", "key"];

/** A tier's numbers: each a factor of what the game's item does (1 is the game's), or a value of the campaign's. */
export type Stats = {
  /** Damage dealt with it, a factor of the game's (2 deals twice as much). */
  readonly damage?: number;
  /** Damage taken while it is held, a factor (0.5 takes half). */
  readonly defence?: number;
  /** How fast it is used, a factor. */
  readonly speed?: number;
  /** How far it reaches, a factor. */
  readonly range?: number;
};
export const STATS: readonly (keyof Stats)[] = ["damage", "defence", "speed", "range"];

/** An effect a tier shows at one of its moments: drawn by the systems (a glow, a trail, a burst; at `spin`, a halo)
 *  in a colour. `size` is the effect's scale; a halo's is its reach, in metres. `image` (a PNG of the item's folder,
 *  white, tinted by `color`) is what a halo's flames are drawn with. */
/** What a tier shows at a moment: `color` its tint, `size` its reach (metres) or scale, `image` a picture's flames,
 *  `mesh` a model's (a glb of the item's: the halo's flames, the trail's tongues, the aura itself). */
export type Effect = {
  readonly kind: "glow" | "trail" | "burst" | "halo" | "aura";
  readonly color: string;
  readonly size: number;
  readonly image?: string;
  readonly mesh?: string;
};
export type EffectMoment = "idle" | "use" | "hit" | "upgrade" | "spin";
export const MOMENTS: readonly EffectMoment[] = ["idle", "use", "hit", "upgrade", "spin"];

/** What reaching a tier takes, from the tier before it. */
export type Upgrade = {
  readonly cost: { readonly rupees: number; readonly items: { readonly [item: string]: number } };
  /** Flags of the campaign that must be set (a quest's step done). */
  readonly requires: readonly string[];
};

/** A tier's look made one of the game's models (`model({ gltf, from })`, docs/modding/assets.md, models from glTF): its
 *  Blender export drawn in the material of a game model's (`from`: an actor's or `<project>.<fmdb>`; `wears`, the
 *  texture whose shape it takes when `from` has several), with `skin`'s images (of the item's folder) for that
 *  material's textures. The game draws it as its own: in hand, held up, in the get demo. */
export type TierModel = {
  readonly gltf: string;
  readonly from: string;
  readonly wears?: string;
  readonly skin: { readonly [texture: string]: string };
};

/** A taken item's line in the game's action guide (its equip card: `LayoutMsg/ActionGuide_00.msbt`'s `Title_<name>`,
 *  the tier's name, and `Msg_<name>`, `text`): `name` the game's own guide name for the item (`ZeldaLetter`). */
export type TierGuide = { readonly name: string; readonly text: Localized };

export type Tier = {
  readonly id: string;
  /** The game's own item this tier is (`Item_Sword_Biggoron`): no item is made for it, the game's is given and
   *  taken. Its name, texts and icon are then the game's: the tier's are left out. */
  readonly game?: string;
  /** The game's own item this tier takes over (`Item_ZeldaLetter`): the game's item given and taken, with its enum, its
   *  slot, its use and its get demo, but the tier's name, texts and icon in place of the game's, and its `model` as its
   *  look (the game's actor changed while the campaign is played). Flame of Hope's Sun Pearl is Zelda's Letter so. */
  readonly takes?: string;
  /** Its look made a game model (`game/mods/campaign-items/tools/game_model.py` writes one from the tier's make.py): the game draws it
   *  as its own, lying in a map, in hand, in the get demo and the pause menu; nothing of the campaign's is drawn over
   *  it (no `mesh`). A taken item's look, or a new item's (the Goron Ember's, on the game's `from` item). */
  readonly model?: TierModel;
  /** A taken item's equip card: the game's guide entry, its line the tier's. */
  readonly guide?: TierGuide;
  /** Its name (a tier the game's own item has the game's, and so does a taken one that states none: this one is for
   *  the campaign's pages). */
  readonly name: Localized;
  /** A taken item (`takes`) whose file states no `name`: the game's name stays (its `_Name` label and its equip card's
   *  title are not written), and `name` above is the game item's actor name, for the campaign's pages. */
  readonly unnamed?: true;
  readonly description?: Localized;
  readonly getMessage?: Localized;
  /** Its icon in the pause menu: a PNG of the campaign's, or `{ file, shadow }` with the shadow the menu draws under
   *  it (the game's icons: 683 pixels a side, their shadows 411, the sword's shape in black, blurred). */
  readonly icon?: string | { readonly file: string; readonly shadow: string };
  /** Its look: a Blender export (glTF) of the campaign's; the item's own when left out. */
  readonly mesh?: string;
  /** The game's actor its mesh is drawn over while Link holds it, when the game's hands hold another actor than the
   *  tier's own (the Frost Slingshot is held by the game's `Weapon_Range_SlingShot`): that actor hidden, the mesh in
   *  its place. */
  readonly actor?: string;
  /** Its animations: clip name → a Blender export holding that clip. */
  readonly animations: { readonly [clip: string]: string };
  readonly effects: { readonly [moment in EffectMoment]?: Effect };
  readonly stats: Stats;
  /** What each of its shots is, for a tier that shoots (a slingshot): the game's projectile changed. */
  readonly shot?: Shot;
  /** What reaching it takes (none for the first tier: it is given by the story). */
  readonly upgrade?: Upgrade;
};

/** A ranged tier's shots: each of the game's projectiles it looses (`actor`, as the game names it; one `ammo` item
 *  spent a shot) drawn as `mesh`, and what it touches (an actor whose type starts with one of `strikes`) dealt
 *  `damage` quarter hearts and held still `freeze` seconds in the `ice` rig (its clips `form` as it is held, `idle`
 *  while it is, `death` as it is let go). */
export type Shot = {
  readonly actor: string;
  readonly ammo?: string;
  readonly strikes: readonly string[];
  readonly mesh?: string;
  readonly damage: number;
  readonly freeze: number;
  readonly ice?: { readonly rig: string; readonly scale: number };
};

export type Item = {
  readonly id: string;
  readonly kind: ItemKind;
  /** The game's item it is built on: `Weapon_Sword_Kokiri`. */
  readonly from: string;
  /** "shared": in the pause-menu slot of `from` (the menu shows the tier Link has); "none": no slot; "own": a place of
   *  its own in the item selector (L1), chosen there and used with ZL or ZR: Link shows it, held up over his head, and
   *  the NPCs near him that react to it do (the NPCs submod: an NPC's `reacts`), as the game's trade items are shown. */
  readonly slot: "shared" | "none" | "own";
  /** With `slot: "own"`, how ZL or ZR uses it once chosen: "game" (the default), the game's own use of `from` (a trade
   *  item's: the game holds it up and plays the event of the character before Link that wants its type, or "This doesn't
   *  seem useful here..."); "own", the campaign's show (game/mods/campaign-items/src/show.ts:
   *  held up in a glow, the NPCs near reacting, their `reacts`). */
  readonly use: "game" | "own";
  /** With `use: "own"`: a sound of its folder played as Link shows it (`shine.wav`). */
  readonly shown?: string;
  /** The look of every tier that has none of its own. */
  readonly mesh?: string;
  /** How a tier's mesh sits on the game's item it is drawn over: turned (degrees, the game's yaw, pitch and roll) and
   *  moved (metres, in the item's own axes) from the game item's place. */
  readonly mount: Mount;
  /** Its other place on Link, the sheath on his back: there, the tier's mesh sits on the game's item by this mount
   *  instead. The item is in Link's hand while the point `mount` puts the mesh's origin at (its grip) is within
   *  `within` metres of his `hand` bone, sheathed when farther. Without it, `mount` serves every place. */
  readonly sheathed?: Sheathed;
  /** The bone of Link its look sits on, by the API's name for it (`head`): for what he wears (a mask), whose actor
   *  stands at his feet; `mount` is then from the bone. */
  readonly bone?: string;
  readonly tiers: readonly Tier[];
  /** The figures (amiibo) that give the item's first tier when the player holds one to the reader, once a
   *  playthrough: each by its character (its tag's first 4 hex digits, as the amiibo lists write them). */
  readonly amiibo: readonly Figure[];
};

/** A figure that gives an item: its character (`045f`: every figure and card of it), and its name, for people. */
export type Figure = { readonly character: string; readonly name: string };

const CHARACTER = /^[0-9a-f]{4}$/;

/** Link's bones by the API's names for them (Longshot's docs/modding/actors.md, "Link's bones"). */
export const LINK_BONES: readonly string[] = ["head", "neck", "spine", "hips", "armL", "armR", "forearmL", "forearmR", "handL", "handR", "weaponL", "weapon", "thighL", "thighR", "shinL", "shinR", "footL", "footR", "toeL", "toeR"];

function readFigure(v: Json, at: At): Figure {
  const o = object(v, at, ["character", "name"]);
  return { character: text(o.character, at.field("character"), { pattern: CHARACTER }), name: text(o.name, at.field("name"), { max: 60 }) };
}

export type Mount = { readonly yaw: number; readonly pitch: number; readonly roll: number; readonly offset: readonly [number, number, number] };

/** An item's sheathed place: its mount there, and how its being in Link's hand is told (his bone, the distance). */
export type Sheathed = { readonly mount: Mount; readonly hand: string; readonly within: number };

/** The keys of a map the file writes (an upgrade's cost items, a model's skin, a tier's animations): what is no object
 *  (null, a list, a text) is said with its place, before its keys are asked. */
function keysOf(v: Json | undefined, at: At): string[] {
  if (v === null || typeof v !== "object" || Array.isArray(v)) at.fail("wants an object");
  return Object.keys(v as object);
}

const PNG = [".png"];
const GLTF = [".glb", ".gltf"];
const COLOR = /^#[0-9a-f]{6}$/;


function readStats(v: Json, at: At): Stats {
  const o = object(v, at, STATS);
  const out: { -readonly [k in keyof Stats]?: number } = {};
  for (const k of STATS) {
    const n = optional(o, k, at, (x, a) => number(x, a, { min: 0, max: 100 }));
    if (n !== undefined) out[k] = n;
  }
  return out;
}

function readEffect(v: Json, at: At, moment: EffectMoment): Effect {
  const o = object(v, at, ["kind", "color", "size", "image", "mesh"]);
  const kind = text(o.kind, at.field("kind"));
  // (a halo is the spin attack's, and the spin attack's effect a halo; an aura burns on the blade while it is held)
  if (moment === "spin" && kind !== "halo") at.field("kind").fail('wants "halo" (the spin attack\'s ring of flames)');
  if (moment === "idle" && kind !== "glow" && kind !== "aura") at.field("kind").fail('wants "glow" or "aura"');
  if (moment !== "spin" && moment !== "idle" && kind !== "glow" && kind !== "trail" && kind !== "burst") {
    at.field("kind").fail('wants "glow", "trail" or "burst"');
  }
  const image = optional(o, "image", at, (x, a) => path(x, a, [".png"]));
  const mesh = optional(o, "mesh", at, (x, a) => path(x, a, GLTF));
  if (kind === "aura" && !mesh) at.field("mesh").fail("an aura is a model: wants its mesh");
  return {
    kind: kind as Effect["kind"],
    color: text(o.color, at.field("color"), { pattern: COLOR }),
    size: optional(o, "size", at, (x, a) => number(x, a, { min: 0.05, max: 10 })) ?? 1,
    ...(image ? { image } : {}),
    ...(mesh ? { mesh } : {}),
  };
}

function readUpgrade(v: Json, at: At): Upgrade {
  const o = object(v, at, ["cost", "requires"]);
  const c = optional(o, "cost", at, (x, a) => object(x, a, ["rupees", "items"]));
  const items: { [item: string]: number } = {};
  if (c?.items !== undefined) {
    const ia = at.field("cost").field("items");
    for (const [name, n] of Object.entries(object(c.items, ia, keysOf(c.items, ia)))) {
      if (!GAME_NAME.test(name) && !ID.test(name)) ia.fail(`"${name}" is neither an item of the game's nor of the campaign's`);
      items[name] = number(n, ia.field(name), { min: 1, max: 999, whole: true });
    }
  }
  const rupees = c?.rupees === undefined ? 0 : number(c.rupees, at.field("cost").field("rupees"), { min: 0, max: 9999, whole: true });
  const requires = (optional(o, "requires", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) =>
    text(f, at.field("requires").index(i), { pattern: FLAG }),
  );
  return { cost: { rupees, items }, requires };
}

/** A tier's icon: a PNG's path, or `{ file, shadow }`. */
function readIcon(v: Json, at: At): string | { readonly file: string; readonly shadow: string } {
  if (typeof v === "string") return path(v, at, PNG);
  const o = object(v, at, ["file", "shadow"]);
  return { file: path(o.file ?? at.field("file").fail("wants its file"), at.field("file"), PNG), shadow: path(o.shadow ?? at.field("shadow").fail("wants its shadow"), at.field("shadow"), PNG) };
}

function readModel(v: Json, at: At): TierModel {
  const o = object(v, at, ["gltf", "from", "wears", "skin"]);
  const skin: { [texture: string]: string } = {};
  if (o.skin !== undefined) {
    const sa = at.field("skin");
    for (const [tex, file] of Object.entries(object(o.skin, sa, keysOf(o.skin, sa)))) {
      if (!/^[A-Za-z0-9_.]{1,80}$/.test(tex)) sa.fail(`"${tex}" is not a texture's name (Mt_Item_Stone_Water_Alb)`);
      skin[tex] = path(file, sa.field(tex), PNG);
    }
  }
  return {
    gltf: path(o.gltf ?? at.field("gltf").fail("wants its Blender export"), at.field("gltf"), GLTF),
    from: text(o.from ?? at.field("from").fail("wants the game model whose material it is drawn in"), at.field("from"), { pattern: /^[A-Za-z][A-Za-z0-9_]{0,62}(\.[A-Za-z0-9_]{1,63})?$/ }),
    ...(o.wears !== undefined ? { wears: text(o.wears, at.field("wears"), { pattern: /^[A-Za-z0-9_.]{1,80}$/ }) } : {}),
    skin,
  };
}

function readGuide(v: Json, at: At): TierGuide {
  const o = object(v, at, ["name", "text"]);
  return {
    name: text(o.name ?? at.field("name").fail("wants the game's guide name (ZeldaLetter)"), at.field("name"), { pattern: /^[A-Za-z][A-Za-z0-9_]{0,62}$/ }),
    text: localized(o.text ?? at.field("text").fail("wants the equip card's line"), at.field("text")),
  };
}

function readTier(v: Json, at: At, first: boolean): Tier {
  const o = object(v, at, ["id", "game", "takes", "model", "guide", "name", "description", "getMessage", "icon", "mesh", "actor", "animations", "effects", "stats", "shot", "upgrade"]);
  const game = optional(o, "game", at, (x, a) => text(x, a, { pattern: GAME_NAME }));
  if (game !== undefined) {
    for (const f of ["description", "getMessage", "icon", "takes"]) {
      if (o[f] !== undefined) at.field(f).fail(`a tier that is the game's ${game} has the game's own`);
    }
    // (no item is made for it, so there is none to give a model to: the game draws its own)
    if (o.model !== undefined) at.field("model").fail(`a tier that is the game's ${game} is drawn as the game draws it: a look of the campaign's is a tier that "takes" it over, or a "mesh" drawn over it`);
  }
  const takes = optional(o, "takes", at, (x, a) => text(x, a, { pattern: GAME_NAME }));
  if (takes !== undefined) {
    // (a taken item is the game's: drawn by the game as its model, never by a look of the campaign's over it)
    for (const f of ["mesh", "actor", "animations", "effects", "shot"]) {
      if (o[f] !== undefined) at.field(f).fail(`a tier that takes over the game's ${takes} is drawn by the game: its look is its "model"`);
    }
  }
  if (o.model !== undefined && o.mesh !== undefined) at.field("mesh").fail('a tier drawn by the game as its "model" has no mesh drawn over it');
  if (o.guide !== undefined && takes === undefined) at.field("guide").fail('is a taken item\'s equip card: with "takes"');
  const animations: { [clip: string]: string } = {};
  if (o.animations !== undefined) {
    const aa = at.field("animations");
    for (const [clip, file] of Object.entries(object(o.animations, aa, keysOf(o.animations, aa)))) {
      if (!/^[A-Z][A-Za-z0-9_]{0,62}$/.test(clip)) aa.fail(`"${clip}" is not a clip's name (Wait, Move_Walk, Swing)`);
      animations[clip] = path(file, aa.field(clip), GLTF);
    }
  }
  const effects: { [m in EffectMoment]?: Effect } = {};
  if (o.effects !== undefined) {
    const ea = at.field("effects");
    const eo = object(o.effects, ea, MOMENTS);
    for (const m of MOMENTS) if (eo[m] !== undefined) effects[m] = readEffect(eo[m], ea.field(m), m);
  }
  const upgrade = optional(o, "upgrade", at, readUpgrade);
  if (first && upgrade) at.field("upgrade").fail("the first tier has no upgrade: the story gives it");
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
    ...(game !== undefined ? { game } : {}),
    // (the game's own item, or one taken over whose file states no name: the game's name stays, written nowhere)
    name: o.name === undefined && (game ?? takes) !== undefined ? (game ?? takes)! : localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
    ...(o.name === undefined && game === undefined && takes !== undefined ? { unnamed: true as const } : {}),
    description: optional(o, "description", at, localized),
    getMessage: optional(o, "getMessage", at, (x, a) => boxed(localized(x, a), a)),
    icon: optional(o, "icon", at, readIcon),
    mesh: optional(o, "mesh", at, (x, a) => path(x, a, GLTF)),
    ...(takes !== undefined ? { takes } : {}),
    ...(o.model !== undefined ? { model: readModel(o.model, at.field("model")) } : {}),
    ...(o.guide !== undefined ? { guide: readGuide(o.guide, at.field("guide")) } : {}),
    ...(o.actor !== undefined ? { actor: text(o.actor, at.field("actor"), { pattern: GAME_NAME }) } : {}),
    animations,
    effects,
    stats: optional(o, "stats", at, readStats) ?? {},
    ...(o.shot !== undefined ? { shot: readShot(o.shot, at.field("shot")) } : {}),
    upgrade: first ? undefined : (upgrade ?? { cost: { rupees: 0, items: {} }, requires: [] }),
  };
}

function readShot(v: Json, at: At): Shot {
  const o = object(v, at, ["actor", "ammo", "strikes", "mesh", "damage", "freeze", "ice"]);
  const ice = optional(o, "ice", at, (x, a) => {
    const io = object(x, a, ["rig", "scale"]);
    return { rig: path(io.rig, a.field("rig"), ["rig.json"]), scale: optional(io, "scale", a, (n, b) => number(n, b, { min: 0.1, max: 10 })) ?? 1 };
  });
  const freeze = optional(o, "freeze", at, (x, a) => number(x, a, { min: 0, max: 30 })) ?? 0;
  if (ice && freeze === 0) at.field("ice").fail("is the ice a struck actor is held in: it wants a freeze");
  return {
    actor: text(o.actor, at.field("actor"), { pattern: GAME_NAME }),
    ...(o.ammo !== undefined ? { ammo: text(o.ammo, at.field("ammo"), { pattern: GAME_NAME }) } : {}),
    strikes: optional(o, "strikes", at, (x, a) => list(x, a, { min: 1, max: 8 }).map((n, i) => text(n, a.index(i), { pattern: /^[A-Za-z][A-Za-z0-9_]{0,62}$/ }))) ?? ["Enemy_"],
    ...(o.mesh !== undefined ? { mesh: path(o.mesh, at.field("mesh"), GLTF) } : {}),
    damage: optional(o, "damage", at, (x, a) => number(x, a, { min: 0, max: 80, whole: true })) ?? 0,
    freeze,
    ...(ice ? { ice } : {}),
  };
}

/** A mount as the item file writes it (`{ "pitch": -90, "offset": [0, 0, -0.2] }`), every part optional. */
export function readMount(v: Json, at: At): Mount {
  const o = object(v, at, ["yaw", "pitch", "roll", "offset"]);
  const angle = (k: string) => optional(o, k, at, (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0;
  const off = optional(o, "offset", at, (x, a) => list(x, a, { min: 3, max: 3 }).map((n, i) => number(n, a.index(i), { min: -2, max: 2 })));
  return { yaw: angle("yaw"), pitch: angle("pitch"), roll: angle("roll"), offset: off ? [off[0], off[1], off[2]] : [0, 0, 0] };
}

function readSheathed(v: Json, at: At): Sheathed {
  const o = object(v, at, ["mount", "hand", "within"]);
  const hand = text(o.hand, at.field("hand"));
  if (!LINK_BONES.includes(hand)) at.field("hand").fail(`wants one of Link's bones: ${LINK_BONES.join(", ")}`);
  return { mount: readMount(o.mount, at.field("mount")), hand, within: number(o.within, at.field("within"), { min: 0.01, max: 1 }) };
}

function readItem(o: { readonly [key: string]: Json }, at: At): Item {
  object(o, at, ["format", "id", "kind", "from", "slot", "use", "shown", "mesh", "mount", "sheathed", "bone", "tiers", "amiibo"]);
  const bone = optional(o, "bone", at, (x, a) => text(x, a));
  if (bone !== undefined && !LINK_BONES.includes(bone)) at.field("bone").fail(`wants one of Link's bones: ${LINK_BONES.join(", ")}`);
  const kind = text(o.kind, at.field("kind"));
  if (!(KINDS as readonly string[]).includes(kind)) at.field("kind").fail(`wants one of ${KINDS.join(", ")}`);
  const slot = optional(o, "slot", at, (x, a) => text(x, a)) ?? "shared";
  if (slot !== "shared" && slot !== "none" && slot !== "own") return at.field("slot").fail('wants "shared", "none" or "own"');
  const use = optional(o, "use", at, (x, a) => text(x, a)) ?? "game";
  if (use !== "game" && use !== "own") return at.field("use").fail('wants "game" or "own"');
  if (o.use !== undefined && slot !== "own") at.field("use").fail('is how a place of its own is used: with "slot": "own"');
  const shown = optional(o, "shown", at, (x, a) => path(x, a, [".wav", ".ogg"]));
  if (shown !== undefined && use !== "own") at.field("shown").fail('is the campaign\'s show\'s sound: with "slot": "own" and "use": "own"');
  const sheathed = optional(o, "sheathed", at, readSheathed);
  if (sheathed && bone !== undefined) at.field("sheathed").fail("is for an item held in the hand and sheathed, not one worn on a bone");
  const tiers = list(o.tiers, at.field("tiers"), { min: 1, max: 8 }).map((t, i) => readTier(t, at.field("tiers").index(i), i === 0));
  // (a taken item has the game's own slot and use: no place of the campaign's, no look over it)
  if (tiers.some((t) => t.takes !== undefined)) {
    if (slot === "own") at.field("slot").fail("a taken item has the game's own place: its slot is the game's item's");
    if (o.mesh !== undefined) at.field("mesh").fail("a taken item is drawn by the game: its tiers' look is their \"model\"");
  }
  const seen = new Set<string>();
  tiers.forEach((t, i) => {
    if (seen.has(t.id)) at.field("tiers").index(i).field("id").fail(`"${t.id}" is another tier's id too`);
    seen.add(t.id);
  });
  return {
    id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
    kind: kind as ItemKind,
    from: text(o.from, at.field("from"), { pattern: GAME_NAME }),
    slot,
    use,
    ...(shown !== undefined ? { shown } : {}),
    mesh: optional(o, "mesh", at, (x, a) => path(x, a, GLTF)),
    mount: optional(o, "mount", at, readMount) ?? { yaw: 0, pitch: 0, roll: 0, offset: [0, 0, 0] },
    ...(sheathed ? { sheathed } : {}),
    ...(bone !== undefined ? { bone } : {}),
    tiers,
    amiibo: optional(o, "amiibo", at, (x, a) => list(x, a, { min: 1, max: 64 }).map((f, i) => readFigure(f, a.index(i)))) ?? [],
  };
}

/** The item structure's versions. Version 1 is the first; a breaking change adds 2 and `migrate[1]`. */
export const ITEM: Versions<Item> = { structure: "item", current: 1, migrate: {}, read: readItem };

/** One item file read: its value as JSON, its path for the messages. */
export function readItemFile(file: string, value: Json): Item {
  return readFile(ITEM, file, value);
}

/** A campaign id's name in the game (`ember-blade-1` is `EmberBlade1`: items/catalog.ts `gameId`), without its limit. */
const gameIdOf = (id: string): string => id.split("-").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join("");

/** Every tier's id across a list of items is unique (the game knows each tier as an item of its own) and so is its
 *  name in the game (`x-1` and `x1` are both `X1`), a figure gives one item, and an upgrade's cost names the game's
 *  items or tiers there are (a lower-case name is a tier's id). */
export function checkCatalog(items: readonly { file: string; item: Item }[]): void {
  const figures = new Map<string, string>();
  for (const { file, item } of items) {
    item.amiibo.forEach((f, i) => {
      const other = figures.get(f.character);
      if (other) new At(file).field("amiibo").index(i).field("character").fail(`"${f.character}" gives ${other} too`);
      figures.set(f.character, `${file}'s ${item.id}`);
    });
  }
  const where = new Map<string, string>();
  for (const { file, item } of items) {
    for (const id of [item.id, ...item.tiers.map((t) => t.id)]) {
      const other = where.get(id);
      if (other && !(other === file && id === item.id)) new At(file).fail(`the id "${id}" is ${other}'s too`);
      where.set(id, file);
    }
  }
  const made = new Map<string, string>();
  const tiers = new Set<string>();
  /** Each game item taken over, by the tier that takes it: Longshot changes an actor once a mod, and a second change
   *  of it stops all of the mod's content, so a second tier taking it is refused here, by name. */
  const taken = new Map<string, string>();
  for (const { file, item } of items) {
    item.tiers.forEach((t, i) => {
      tiers.add(t.id);
      if (t.takes !== undefined) {
        const other = taken.get(t.takes);
        if (other) new At(file).field("tiers").index(i).field("takes").fail(`${t.takes} is taken over by ${other} already: one tier takes over a game item (state all it changes there)`);
        taken.set(t.takes, `${file}'s "${t.id}"`);
      }
      // (a tier that is the game's own item, or takes one over, makes no item: its id names nothing in the game)
      if (t.game !== undefined || t.takes !== undefined) return;
      const other = made.get(gameIdOf(t.id));
      if (other) new At(file).field("tiers").index(i).field("id").fail(`"${t.id}" is ${gameIdOf(t.id)} in the game, as ${other} is: one item a name`);
      made.set(gameIdOf(t.id), `${file}'s "${t.id}"`);
    });
  }
  for (const { file, item } of items) {
    item.tiers.forEach((t, i) => {
      for (const name of Object.keys(t.upgrade?.cost.items ?? {})) {
        if (/^[a-z]/.test(name) && !tiers.has(name)) {
          new At(file).field("tiers").index(i).field("upgrade").field("cost").field("items").fail(`"${name}" is no tier of the campaign's items (the game's items are named as the game names them: Item_DekuNut)`);
        }
      }
    });
  }
}
