import { At, FLAG, GAME_NAME, ID, boxed, list, localized, number, object, optional, path, readFile, text, } from "../data/read.js";
export const KINDS = ["weapon", "shield", "tool", "material", "key"];
export const STATS = ["damage", "defence", "speed", "range"];
export const MOMENTS = ["idle", "use", "hit", "upgrade", "spin"];
const CHARACTER = /^[0-9a-f]{4}$/;
export const LINK_BONES = ["head", "neck", "spine", "hips", "armL", "armR", "forearmL", "forearmR", "handL", "handR", "weaponL", "weapon", "thighL", "thighR", "shinL", "shinR", "footL", "footR", "toeL", "toeR"];
function readFigure(v, at) {
    const o = object(v, at, ["character", "name"]);
    return { character: text(o.character, at.field("character"), { pattern: CHARACTER }), name: text(o.name, at.field("name"), { max: 60 }) };
}
function keysOf(v, at) {
    if (v === null || typeof v !== "object" || Array.isArray(v))
        at.fail("wants an object");
    return Object.keys(v);
}
const PNG = [".png"];
const GLTF = [".glb", ".gltf"];
const COLOR = /^#[0-9a-f]{6}$/;
function readStats(v, at) {
    const o = object(v, at, STATS);
    const out = {};
    for (const k of STATS) {
        const n = optional(o, k, at, (x, a) => number(x, a, { min: 0, max: 100 }));
        if (n !== undefined)
            out[k] = n;
    }
    return out;
}
function readEffect(v, at, moment) {
    const o = object(v, at, ["kind", "color", "size", "image", "mesh"]);
    const kind = text(o.kind, at.field("kind"));
    if (moment === "spin" && kind !== "halo")
        at.field("kind").fail('wants "halo" (the spin attack\'s ring of flames)');
    if (moment === "idle" && kind !== "glow" && kind !== "aura")
        at.field("kind").fail('wants "glow" or "aura"');
    if (moment !== "spin" && moment !== "idle" && kind !== "glow" && kind !== "trail" && kind !== "burst") {
        at.field("kind").fail('wants "glow", "trail" or "burst"');
    }
    const image = optional(o, "image", at, (x, a) => path(x, a, [".png"]));
    const mesh = optional(o, "mesh", at, (x, a) => path(x, a, GLTF));
    if (kind === "aura" && !mesh)
        at.field("mesh").fail("an aura is a model: wants its mesh");
    return {
        kind: kind,
        color: text(o.color, at.field("color"), { pattern: COLOR }),
        size: optional(o, "size", at, (x, a) => number(x, a, { min: 0.05, max: 10 })) ?? 1,
        ...(image ? { image } : {}),
        ...(mesh ? { mesh } : {}),
    };
}
function readUpgrade(v, at) {
    const o = object(v, at, ["cost", "requires"]);
    const c = optional(o, "cost", at, (x, a) => object(x, a, ["rupees", "items"]));
    const items = {};
    if (c?.items !== undefined) {
        const ia = at.field("cost").field("items");
        for (const [name, n] of Object.entries(object(c.items, ia, keysOf(c.items, ia)))) {
            if (!GAME_NAME.test(name) && !ID.test(name))
                ia.fail(`"${name}" is neither an item of the game's nor of the campaign's`);
            items[name] = number(n, ia.field(name), { min: 1, max: 999, whole: true });
        }
    }
    const rupees = c?.rupees === undefined ? 0 : number(c.rupees, at.field("cost").field("rupees"), { min: 0, max: 9999, whole: true });
    const requires = (optional(o, "requires", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG }));
    return { cost: { rupees, items }, requires };
}
function readIcon(v, at) {
    if (typeof v === "string")
        return path(v, at, PNG);
    const o = object(v, at, ["file", "shadow"]);
    return { file: path(o.file ?? at.field("file").fail("wants its file"), at.field("file"), PNG), shadow: path(o.shadow ?? at.field("shadow").fail("wants its shadow"), at.field("shadow"), PNG) };
}
function readModel(v, at) {
    const o = object(v, at, ["gltf", "from", "wears", "skin"]);
    const skin = {};
    if (o.skin !== undefined) {
        const sa = at.field("skin");
        for (const [tex, file] of Object.entries(object(o.skin, sa, keysOf(o.skin, sa)))) {
            if (!/^[A-Za-z0-9_.]{1,80}$/.test(tex))
                sa.fail(`"${tex}" is not a texture's name (Mt_Item_Stone_Water_Alb)`);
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
function readGuide(v, at) {
    const o = object(v, at, ["name", "text"]);
    return {
        name: text(o.name ?? at.field("name").fail("wants the game's guide name (ZeldaLetter)"), at.field("name"), { pattern: /^[A-Za-z][A-Za-z0-9_]{0,62}$/ }),
        text: localized(o.text ?? at.field("text").fail("wants the equip card's line"), at.field("text")),
    };
}
function readTier(v, at, first) {
    const o = object(v, at, ["id", "game", "takes", "model", "guide", "name", "description", "getMessage", "icon", "mesh", "actor", "animations", "effects", "stats", "shot", "upgrade"]);
    const game = optional(o, "game", at, (x, a) => text(x, a, { pattern: GAME_NAME }));
    if (game !== undefined) {
        for (const f of ["description", "getMessage", "icon", "takes"]) {
            if (o[f] !== undefined)
                at.field(f).fail(`a tier that is the game's ${game} has the game's own`);
        }
        if (o.model !== undefined)
            at.field("model").fail(`a tier that is the game's ${game} is drawn as the game draws it: a look of the campaign's is a tier that "takes" it over, or a "mesh" drawn over it`);
    }
    const takes = optional(o, "takes", at, (x, a) => text(x, a, { pattern: GAME_NAME }));
    if (takes !== undefined) {
        for (const f of ["mesh", "actor", "animations", "effects", "shot"]) {
            if (o[f] !== undefined)
                at.field(f).fail(`a tier that takes over the game's ${takes} is drawn by the game: its look is its "model"`);
        }
    }
    if (o.model !== undefined && o.mesh !== undefined)
        at.field("mesh").fail('a tier drawn by the game as its "model" has no mesh drawn over it');
    if (o.guide !== undefined && takes === undefined)
        at.field("guide").fail('is a taken item\'s equip card: with "takes"');
    const animations = {};
    if (o.animations !== undefined) {
        const aa = at.field("animations");
        for (const [clip, file] of Object.entries(object(o.animations, aa, keysOf(o.animations, aa)))) {
            if (!/^[A-Z][A-Za-z0-9_]{0,62}$/.test(clip))
                aa.fail(`"${clip}" is not a clip's name (Wait, Move_Walk, Swing)`);
            animations[clip] = path(file, aa.field(clip), GLTF);
        }
    }
    const effects = {};
    if (o.effects !== undefined) {
        const ea = at.field("effects");
        const eo = object(o.effects, ea, MOMENTS);
        for (const m of MOMENTS)
            if (eo[m] !== undefined)
                effects[m] = readEffect(eo[m], ea.field(m), m);
    }
    const upgrade = optional(o, "upgrade", at, readUpgrade);
    if (first && upgrade)
        at.field("upgrade").fail("the first tier has no upgrade: the story gives it");
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
        ...(game !== undefined ? { game } : {}),
        name: o.name === undefined && (game ?? takes) !== undefined ? (game ?? takes) : localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        ...(o.name === undefined && game === undefined && takes !== undefined ? { unnamed: true } : {}),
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
function readShot(v, at) {
    const o = object(v, at, ["actor", "ammo", "strikes", "mesh", "damage", "freeze", "ice"]);
    const ice = optional(o, "ice", at, (x, a) => {
        const io = object(x, a, ["rig", "scale"]);
        return { rig: path(io.rig, a.field("rig"), ["rig.json"]), scale: optional(io, "scale", a, (n, b) => number(n, b, { min: 0.1, max: 10 })) ?? 1 };
    });
    const freeze = optional(o, "freeze", at, (x, a) => number(x, a, { min: 0, max: 30 })) ?? 0;
    if (ice && freeze === 0)
        at.field("ice").fail("is the ice a struck actor is held in: it wants a freeze");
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
export function readMount(v, at) {
    const o = object(v, at, ["yaw", "pitch", "roll", "offset"]);
    const angle = (k) => optional(o, k, at, (x, a) => number(x, a, { min: -360, max: 360 })) ?? 0;
    const off = optional(o, "offset", at, (x, a) => list(x, a, { min: 3, max: 3 }).map((n, i) => number(n, a.index(i), { min: -2, max: 2 })));
    return { yaw: angle("yaw"), pitch: angle("pitch"), roll: angle("roll"), offset: off ? [off[0], off[1], off[2]] : [0, 0, 0] };
}
function readSheathed(v, at) {
    const o = object(v, at, ["mount", "hand", "within"]);
    const hand = text(o.hand, at.field("hand"));
    if (!LINK_BONES.includes(hand))
        at.field("hand").fail(`wants one of Link's bones: ${LINK_BONES.join(", ")}`);
    return { mount: readMount(o.mount, at.field("mount")), hand, within: number(o.within, at.field("within"), { min: 0.01, max: 1 }) };
}
function readItem(o, at) {
    object(o, at, ["format", "id", "kind", "from", "slot", "use", "shown", "mesh", "mount", "sheathed", "bone", "tiers", "amiibo"]);
    const bone = optional(o, "bone", at, (x, a) => text(x, a));
    if (bone !== undefined && !LINK_BONES.includes(bone))
        at.field("bone").fail(`wants one of Link's bones: ${LINK_BONES.join(", ")}`);
    const kind = text(o.kind, at.field("kind"));
    if (!KINDS.includes(kind))
        at.field("kind").fail(`wants one of ${KINDS.join(", ")}`);
    const slot = optional(o, "slot", at, (x, a) => text(x, a)) ?? "shared";
    if (slot !== "shared" && slot !== "none" && slot !== "own")
        return at.field("slot").fail('wants "shared", "none" or "own"');
    const use = optional(o, "use", at, (x, a) => text(x, a)) ?? "game";
    if (use !== "game" && use !== "own")
        return at.field("use").fail('wants "game" or "own"');
    if (o.use !== undefined && slot !== "own")
        at.field("use").fail('is how a place of its own is used: with "slot": "own"');
    const shown = optional(o, "shown", at, (x, a) => path(x, a, [".wav", ".ogg"]));
    if (shown !== undefined && use !== "own")
        at.field("shown").fail('is the campaign\'s show\'s sound: with "slot": "own" and "use": "own"');
    const sheathed = optional(o, "sheathed", at, readSheathed);
    if (sheathed && bone !== undefined)
        at.field("sheathed").fail("is for an item held in the hand and sheathed, not one worn on a bone");
    const tiers = list(o.tiers, at.field("tiers"), { min: 1, max: 8 }).map((t, i) => readTier(t, at.field("tiers").index(i), i === 0));
    if (tiers.some((t) => t.takes !== undefined)) {
        if (slot === "own")
            at.field("slot").fail("a taken item has the game's own place: its slot is the game's item's");
        if (o.mesh !== undefined)
            at.field("mesh").fail("a taken item is drawn by the game: its tiers' look is their \"model\"");
    }
    const seen = new Set();
    tiers.forEach((t, i) => {
        if (seen.has(t.id))
            at.field("tiers").index(i).field("id").fail(`"${t.id}" is another tier's id too`);
        seen.add(t.id);
    });
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
        kind: kind,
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
export const ITEM = { structure: "item", current: 1, migrate: {}, read: readItem };
export function readItemFile(file, value) {
    return readFile(ITEM, file, value);
}
const gameIdOf = (id) => id.split("-").map((w) => w.charAt(0).toUpperCase() + w.slice(1)).join("");
export function checkCatalog(items) {
    const figures = new Map();
    for (const { file, item } of items) {
        item.amiibo.forEach((f, i) => {
            const other = figures.get(f.character);
            if (other)
                new At(file).field("amiibo").index(i).field("character").fail(`"${f.character}" gives ${other} too`);
            figures.set(f.character, `${file}'s ${item.id}`);
        });
    }
    const where = new Map();
    for (const { file, item } of items) {
        for (const id of [item.id, ...item.tiers.map((t) => t.id)]) {
            const other = where.get(id);
            if (other && !(other === file && id === item.id))
                new At(file).fail(`the id "${id}" is ${other}'s too`);
            where.set(id, file);
        }
    }
    const made = new Map();
    const tiers = new Set();
    const taken = new Map();
    for (const { file, item } of items) {
        item.tiers.forEach((t, i) => {
            tiers.add(t.id);
            if (t.takes !== undefined) {
                const other = taken.get(t.takes);
                if (other)
                    new At(file).field("tiers").index(i).field("takes").fail(`${t.takes} is taken over by ${other} already: one tier takes over a game item (state all it changes there)`);
                taken.set(t.takes, `${file}'s "${t.id}"`);
            }
            if (t.game !== undefined || t.takes !== undefined)
                return;
            const other = made.get(gameIdOf(t.id));
            if (other)
                new At(file).field("tiers").index(i).field("id").fail(`"${t.id}" is ${gameIdOf(t.id)} in the game, as ${other} is: one item a name`);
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
