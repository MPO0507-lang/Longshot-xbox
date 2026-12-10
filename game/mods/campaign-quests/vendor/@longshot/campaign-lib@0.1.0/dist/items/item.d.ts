import { At, type Json, type Localized, type Versions } from "../data/read.js";
/** What an item is, for the systems that treat kinds apart (the debug page groups them; a weapon has a damage). */
export type ItemKind = "weapon" | "shield" | "tool" | "material" | "key";
export declare const KINDS: readonly ItemKind[];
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
export declare const STATS: readonly (keyof Stats)[];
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
export declare const MOMENTS: readonly EffectMoment[];
/** What reaching a tier takes, from the tier before it. */
export type Upgrade = {
    readonly cost: {
        readonly rupees: number;
        readonly items: {
            readonly [item: string]: number;
        };
    };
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
    readonly skin: {
        readonly [texture: string]: string;
    };
};
/** A taken item's line in the game's action guide (its equip card: `LayoutMsg/ActionGuide_00.msbt`'s `Title_<name>`,
 *  the tier's name, and `Msg_<name>`, `text`): `name` the game's own guide name for the item (`ZeldaLetter`). */
export type TierGuide = {
    readonly name: string;
    readonly text: Localized;
};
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
    readonly icon?: string | {
        readonly file: string;
        readonly shadow: string;
    };
    /** Its look: a Blender export (glTF) of the campaign's; the item's own when left out. */
    readonly mesh?: string;
    /** The game's actor its mesh is drawn over while Link holds it, when the game's hands hold another actor than the
     *  tier's own (the Frost Slingshot is held by the game's `Weapon_Range_SlingShot`): that actor hidden, the mesh in
     *  its place. */
    readonly actor?: string;
    /** Its animations: clip name → a Blender export holding that clip. */
    readonly animations: {
        readonly [clip: string]: string;
    };
    readonly effects: {
        readonly [moment in EffectMoment]?: Effect;
    };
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
    readonly ice?: {
        readonly rig: string;
        readonly scale: number;
    };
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
export type Figure = {
    readonly character: string;
    readonly name: string;
};
/** Link's bones by the API's names for them (Longshot's docs/modding/actors.md, "Link's bones"). */
export declare const LINK_BONES: readonly string[];
export type Mount = {
    readonly yaw: number;
    readonly pitch: number;
    readonly roll: number;
    readonly offset: readonly [number, number, number];
};
/** An item's sheathed place: its mount there, and how its being in Link's hand is told (his bone, the distance). */
export type Sheathed = {
    readonly mount: Mount;
    readonly hand: string;
    readonly within: number;
};
/** A mount as the item file writes it (`{ "pitch": -90, "offset": [0, 0, -0.2] }`), every part optional. */
export declare function readMount(v: Json, at: At): Mount;
/** The item structure's versions. Version 1 is the first; a breaking change adds 2 and `migrate[1]`. */
export declare const ITEM: Versions<Item>;
/** One item file read: its value as JSON, its path for the messages. */
export declare function readItemFile(file: string, value: Json): Item;
/** Every tier's id across a list of items is unique (the game knows each tier as an item of its own) and so is its
 *  name in the game (`x-1` and `x1` are both `X1`), a figure gives one item, and an upgrade's cost names the game's
 *  items or tiers there are (a lower-case name is a tier's id). */
export declare function checkCatalog(items: readonly {
    file: string;
    item: Item;
}[]): void;
