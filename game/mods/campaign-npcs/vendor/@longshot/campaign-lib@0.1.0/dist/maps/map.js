// The map structure (flame.map/1, game/mods/campaign-maps/docs/map.md): map.json read through the data API, and its scene (map.glb)
// turned into what the game's map is made of: arrival points, the game's actors placed, solid boxes, exits and seams.
import { At, GAME_NAME, ID, list, localized, number, object, optional, path, readFile, text } from "../data/read.js";
import { readLamp, readLight } from "./light.js";
export const SHOTS = ["seed", "arrow", "fire"];
/** The game's own lens actors (its fake walls and hidden floors, `Obj_Well_GlassTruth_A_01`; its invisible
 *  characters and foes, `Npc_Invisible_*`, `Enemy_Keese_Truth`): the game shows and hides them itself. */
export const GAME_LENS = /GlassTruth|_Truth$|^Npc_Invisible_/;
/** Triangles of navmesh areas of one map, at most (content.map's). */
export const NAV_TRIANGLES = 8192;
/** The game's turf kinds a map's grass may be, Hyrule Field's (Foliage/ResTurfList/Default). */
export const TURF_KINDS = ["Default", "Fresh", "FreshHalf"];
/** The game's flag set while Link sees through the Lens of Truth (the goggles worn and their magic lasting): found in
 *  the game, 2026-12-05 (the game's flags' changes as the lens was put on and off; its name by its MurmurHash3). */
export const LENS_FLAG = "PlayerStatus.IsActiveGlassTruth";
/** A presence's reserved word for the lens (`lens = "shown"` is `presence = "@Lens"`, "hidden" `"!@Lens"`: the
 *  exporter writes it so; its pieces' file piece-Lens.glb). */
export const LENS_WORD = "@Lens";
/** The flag a presence reads: the game's by its name (the lens), else the campaign's own (`:id`). */
export const presenceFlag = (p) => (p.game ? p.flag : `:${p.flag}`);
/** A piece's file beside the map's scene, by its presence: `piece-<flag>.glb`, `piece-not-<flag>.glb` (as
 *  game/mods/campaign-maps/tools/export_map.py writes them). */
export const pieceFile = (scene, p) => scene.replace(/[^/]*$/, `piece-${p.not ? "not-" : ""}${p.game && p.flag === LENS_FLAG ? "Lens" : p.flag}.glb`);
/** A room's file beside the map's scene: `room-<Name>.glb` (as game/mods/campaign-maps/tools/export_map.py writes it). */
export const roomFile = (scene, name) => scene.replace(/[^/]*$/, `room-${name}.glb`);
const ROOM_NAME = /^[A-Za-z][A-Za-z0-9]{0,31}$/;
/** A walk path's point: its path's name and its place along it (`pool-round/0`, `pool-round/1`...). */
const WALK_POINT = /^([a-z][a-z0-9]*(?:-[a-z0-9]+)*)\/(\d{1,2})$/;
/** An object whose fields are the author's names (a room's animations, its `when`'s flags). */
const named = (v, at) => object(v, at, v !== null && typeof v === "object" && !Array.isArray(v) ? Object.keys(v) : []);
function roomOf(name, pivot, v, at) {
    const o = object(v, at, ["name", "near", "bounds", "moves", "when", "anims"]);
    const room = text(o.name ?? name, at.field("name"), { pattern: ROOM_NAME });
    const b = object(o.bounds ?? null, at.field("bounds"), ["min", "max"]);
    const corner = (x, a) => v3(list(x, a, { min: 3, max: 3 }).map((n, k) => number(n, a.index(k))));
    const anims = {};
    if (o.anims !== undefined) {
        const all = named(o.anims, at.field("anims"));
        for (const [k, a] of Object.entries(all)) {
            const here = at.field("anims").field(k);
            if (!ROOM_NAME.test(k))
                here.fail("is not an animation's name (letters and digits, a letter first)");
            const ao = object(a, here, ["length", "keys"]);
            const keys = list(ao.keys ?? null, here.field("keys"), { min: 1, max: 6000 }).map((key, i) => {
                const vs = list(key, here.field("keys").index(i), { min: 7, max: 7 }).map((n, j) => number(n, here.field("keys").index(i).index(j)));
                return vs;
            });
            for (let i = 1; i < keys.length; i++)
                if (keys[i][0] < keys[i - 1][0])
                    here.field("keys").index(i).fail("is before the key before it");
            anims[k] = { length: number(ao.length ?? keys[keys.length - 1][0], here.field("length"), { min: 0, max: 600 }), keys };
        }
    }
    const when = [];
    if (o.when !== undefined) {
        for (const [flag, anim] of Object.entries(named(o.when, at.field("when")))) {
            const here = at.field("when").field(flag);
            if (!FLAG_ID.test(flag))
                here.fail("is not a campaign flag's name");
            const a = text(anim, here, { pattern: ROOM_NAME });
            if (!anims[a])
                here.fail(`names no animation of the room (${Object.keys(anims).join(", ") || "it has none"})`);
            when.push({ flag, anim: a });
        }
    }
    return {
        name: room,
        near: number(o.near ?? 40, at.field("near"), { min: 1, max: 2000 }),
        bounds: { min: corner(b.min ?? null, at.field("bounds").field("min")), max: corner(b.max ?? null, at.field("bounds").field("max")) },
        pivot,
        moves: o.moves === true,
        boxes: [],
        when,
        anims,
    };
}
/** How far up a map's scene is put in the game (metres): the base rooms' height bounds are 50 to 150 m (their own
 *  pieces sit at 100), and a scene is built around 0. */
export const LIFT = 100;
/** A scene's point in the game: lifted by LIFT. */
export const lifted = (p) => [p[0], p[1] + LIFT, p[2]];
const MAP = {
    structure: "map",
    current: 1,
    migrate: {},
    read(o, at) {
        object(o, at, ["format", "id", "name", "scene", "base", "sky", "clock", "gameLook", "light", "music", "ambient", "joins"]);
        return {
            id: text(o.id, at.field("id"), { pattern: ID }),
            name: localized(o.name, at.field("name")),
            scene: path(o.scene ?? "map.glb", at.field("scene"), [".glb"]),
            base: optional(o, "base", at, (v, a) => text(v, a, { pattern: GAME_NAME })) ?? "SageRoom",
            sky: optional(o, "sky", at, (v, a) => text(v, a, { pattern: GAME_NAME })),
            clock: optional(o, "clock", at, (v, a) => {
                if (typeof v !== "boolean")
                    a.fail("wants true or false");
                return v;
            }),
            gameLook: optional(o, "gameLook", at, (v, a) => {
                if (typeof v !== "boolean")
                    a.fail("wants true or false");
                return v;
            }),
            light: optional(o, "light", at, readLight),
            music: optional(o, "music", at, (v, a) => path(v, a, [".ogg", ".wav"])),
            ambient: optional(o, "ambient", at, (v, a) => path(v, a, [".ogg", ".wav"])),
            joins: (optional(o, "joins", at, (v, a) => list(v, a, { max: 8 })) ?? []).map((v, i) => text(v, at.field("joins").index(i), { pattern: ID })),
        };
    },
};
export function readMapFile(file, value) {
    return readFile(MAP, file, value);
}
const round = (v) => Math.round(v * 1000) / 1000;
const v3 = (v) => [round(v[0]), round(v[1]), round(v[2])];
const deg = (rad) => round((rad * 180) / Math.PI);
function boxOf(n) {
    const b = n.bounds ?? { min: [-0.5, -0.5, -0.5], max: [0.5, 0.5, 0.5] };
    const size = v3([0, 1, 2].map((k) => Math.abs((b.max[k] - b.min[k]) * n.scale[k])));
    const centre = [0, 1, 2].map((k) => ((b.max[k] + b.min[k]) / 2) * n.scale[k]);
    // (the centre turned with the object about the up axis: Blender's boxes are mostly turned only about it)
    const c = Math.cos(n.turn);
    const s = Math.sin(n.turn);
    const position = v3([n.position[0] + c * centre[0] + s * centre[2], n.position[1] + centre[1], n.position[2] - s * centre[0] + c * centre[2]]);
    return { position, size, turn: deg(n.turn) };
}
/** A preset's name, as the game's physics settings name them (`HotStone`, `Floor_Abyss`). */
const PRESET = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
/** A wall's `presets`: the game's material presets, one or more by name, commas between (`"HotStone"`). */
function presetsOf(v, at) {
    const names = text(v, at).split(",").map((s) => s.trim());
    if (!names.length || names.length > 8 || names.some((s) => !PRESET.test(s)))
        at.fail("is one to eight of the game's material presets, by name, commas between (\"HotStone\", \"Material_Stone, Floor_Abyss\")");
    return names;
}
/** A solid's box: `navmesh = 0` on it, left out of the map's navmesh; a wall's `presets`, its surface's. */
function solidBox(n, x, here) {
    const b = x.navmesh === 0 ? { ...boxOf(n), navmesh: false } : boxOf(n);
    return "presets" in x && here ? { ...b, presets: presetsOf(x.presets, here.field("presets")) } : b;
}
/** A map's scene read: each object by its custom property (one kind an object; game/mods/campaign-maps/docs/map.md). */
/** An empty's `flag`: 1 or true (the game's reset, 24), or a reset type (a whole number above 1). */
function flagOf(v, at) {
    if (v === 1 || v === true)
        return {};
    return { reset: number(v, at, { min: 2, max: 0xffffffff, whole: true }) };
}
/** A game logic module's path, as a map's AiGroups name theirs. */
const LOGIC = /^Logic\/Module\/[A-Za-z0-9_]+\/[A-Za-z0-9_]+\.logic\.module\.ain$/;
/** A name a logic module knows an actor by (`Area_6575`), and a path in a group (`_5913/Area_6575`). */
const REF_ID = /^[A-Za-z0-9_]{1,63}$/;
const REF_PATH = /^[A-Za-z0-9_]{1,63}(\/[A-Za-z0-9_]{1,63}){0,3}$/;
/** An empty's `rail`: points from the actor, x, y (up), z in the game's axes, written one after the other
 *  ([x, y, z, x, y, z...]: a Blender property is a flat list), 2 to 64 of them. */
function railOf(v, at) {
    if (!Array.isArray(v) || v.length % 3 !== 0 || v.length < 6 || v.length > 192)
        at.fail("wants 2 to 64 points, x, y, z one after the other");
    const n = v.map((x, k) => number(x, at.index(k), { min: -1000, max: 1000 }));
    const out = [];
    for (let k = 0; k < n.length; k += 3)
        out.push(v3([n[k], n[k + 1], n[k + 2]]));
    return out;
}
/** One of the campaign's own flags, by its id (letters, digits and _, a letter first). */
const FLAG_ID = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;
/** An `on` flag: one of the campaign's, letters and digits, short enough for its placements' own (`<flag>On<n>`) to be
 *  flags of the game's content too (at most 24, no `_`). */
const ON_ID = /^[A-Za-z][A-Za-z0-9]{0,17}$/;
/** An empty's `presence`: a flag's id, `!` before it for "while it is not set". */
function presenceOf(v, at) {
    const t = text(v, at, { pattern: /^!?([A-Za-z][A-Za-z0-9_]{0,63}|@Lens)$/ });
    const not = t.startsWith("!");
    const flag = not ? t.slice(1) : t;
    // (the lens: the game's own flag)
    if (flag === LENS_WORD)
        return { flag: LENS_FLAG, game: true, ...(not ? { not: true } : {}) };
    return not ? { flag, not: true } : { flag };
}
/** An object's `lens` as its presence: "shown" there only while Link sees through the Lens of Truth, "hidden" gone
 *  while he does (`@Lens`, `!@Lens`); a `presence` beside it must say the same (the exporter writes both). */
function withLens(x, at) {
    if (!("lens" in x))
        return x;
    const lens = text(x.lens, at.field("lens"), { pattern: /^(shown|hidden)$/ });
    const presence = lens === "shown" ? LENS_WORD : `!${LENS_WORD}`;
    if ("presence" in x && x.presence !== presence)
        at.field("lens").fail("and presence both: one flag an object (the lens is its presence)");
    return { ...x, presence };
}
/** An empty's `eye` (the flag a shot sets) and `by` (the shot it takes: seed, arrow or fire). */
function eyeOf(x, at) {
    const flag = text(x.eye, at.field("eye"), { pattern: FLAG_ID });
    if (!("by" in x))
        return { flag };
    const by = text(x.by, at.field("by"));
    if (!SHOTS.includes(by))
        at.field("by").fail(`wants ${SHOTS.join(", ")}`);
    return { flag, by: by };
}
/** An actor's `lens`: the game's own lens actors show and hide themselves (leave it out on them). */
function lensOf(actor, at) {
    if (GAME_LENS.test(actor))
        at.fail(`is the game's own for ${actor}, a lens actor of the game's: leave it out`);
    return {};
}
/** An empty's `rotate`: three angles in degrees (each -360 to 360), made radians. */
function degrees(v, at) {
    if (!Array.isArray(v) || v.length !== 3)
        at.fail("wants three angles in degrees, about X, Y and Z");
    const a = v.map((d, k) => number(d, at.field(String(k)), { min: -360, max: 360 }));
    return [(a[0] * Math.PI) / 180, (a[1] * Math.PI) / 180, (a[2] * Math.PI) / 180];
}
/** An empty's `size`: its scale along the game's x, y (up) and z, each more than 0. */
function sizeOf(v, at) {
    if (!Array.isArray(v) || v.length !== 3)
        at.fail("wants three sizes, along the game's x, y (up) and z");
    const a = v.map((d, k) => number(d, at.index(k), { min: 0.001, max: 1000 }));
    return [a[0], a[1], a[2]];
}
/** An empty's `params` (its placement's parameters): names of letters, digits and _, each a value or `{ value, type }`. */
function paramsOf(v, at) {
    if (v === null || typeof v !== "object" || Array.isArray(v))
        at.fail("wants an object");
    const o = v;
    const out = {};
    for (const [k, p] of Object.entries(o)) {
        const here = at.field(k);
        if (!/^[A-Za-z0-9_]+$/.test(k))
            here.fail("is not a parameter's name (letters, digits and _)");
        const plain = (x) => ["boolean", "number", "string"].includes(typeof x);
        const q = p !== null && typeof p === "object" && !Array.isArray(p) ? p : null;
        if (plain(p))
            out[k] = p;
        else if (q && plain(q.value) && typeof q.type === "string")
            out[k] = { value: q.value, type: q.type };
        else
            here.fail("wants true/false, a number, a text, or { value, type }");
    }
    return out;
}
export function layoutOf(file, nodes) {
    const at = new At(file);
    // (links name other empties: made indices once every actor is read)
    const linking = [];
    // (each fall's hanging mark, by its object's name: resolved once every actor is read)
    const falling = [];
    const index = new Map();
    const out = { starts: [], actors: [], solids: [], waters: [], turfs: [], navAreas: [], exits: [], joins: [], groups: [], looks: [], pieces: [], sun: [], lamps: [], rooms: [] };
    // (the rooms' meshes and walls, by their room's name: a moving room's boxes are its own, read once every room is)
    const inRoom = [];
    const roomOfNode = (x, here) => {
        if (!("room" in x) || typeof x.room !== "string")
            return null;
        if ("presence" in x)
            here.field("room").fail("is in a room and there by a flag: a room is shown from code, a piece by its flag (one of the two)");
        return text(x.room, here.field("room"), { pattern: ROOM_NAME });
    };
    // (groups name actors and other groups by their objects' names: made indices once every object is read)
    const grouping = [];
    // (the walk paths' points, by path: put in order once every object is read)
    const walking = new Map();
    for (const n of nodes) {
        const here = at.field(n.name);
        const x = withLens(n.extras, here);
        const kinds = ["actor", "pickup", "shelf", "start", "exit", "join", "wall", "water", "turf", "group"].filter((k) => k in x);
        if (kinds.length > 1)
            here.fail(`is both ${kinds.join(" and ")}: one kind an object`);
        // (a piece by a flag: a mesh of the look or a wall; an arrival, a way out, a seam or water is not one)
        if ("presence" in x && ["start", "exit", "join", "water", "turf", "group"].some((k) => k in x)) {
            const k = ["start", "exit", "join", "water", "turf", "group"].find((k) => k in x);
            here.field("presence").fail(k === "exit" ? "is not an exit's: an exit is open by a flag with open" : k === "water" ? "is not yet a water's: water by a flag needs Longshot (content.map's waters by a flag)" : `is not a ${k}'s: a piece by a flag is a mesh of the look or a wall`);
        }
        // (a solid left out of the navmesh: navmesh = 0; a navmesh area is the exporter's node nav, its stand-in not exported)
        if ("navmesh" in x && x.navmesh !== 0)
            here.field("navmesh").fail(x.navmesh === 1 ? "= 1 is a navmesh area's stand-in, exported as its triangles by game/mods/campaign-maps/tools/export_map.py (a node nav), never as a mesh" : "is 0 (a solid left out of the navmesh) or 1 (an area: game/mods/campaign-maps/tools/map_kit.py's nav_area)");
        if ("navmesh" in x && !("wall" in x) && (kinds.length || !n.bounds))
            here.field("navmesh").fail("= 0 is on a wall or a mesh of the look (a solid left out of the navmesh)");
        if ("nav" in x) {
            const t = x.nav;
            if (kinds.length || !Array.isArray(t) || !t.length || t.length % 9 !== 0)
                here.field("nav").fail("wants a navmesh area's triangles, nine numbers each (the exporter's)");
            const n = t.map((v, k) => number(v, here.field("nav").index(k), { min: -100000, max: 100000 }));
            for (let k = 0; k < n.length; k += 9)
                out.navAreas.push([v3(n.slice(k, k + 3)), v3(n.slice(k + 3, k + 6)), v3(n.slice(k + 6, k + 9))]);
            if (out.navAreas.length > NAV_TRIANGLES)
                here.field("nav").fail(`makes the map's navmesh areas more than ${NAV_TRIANGLES} triangles`);
        }
        else if ("room" in x && x.room !== null && typeof x.room === "object") {
            out.rooms.push(roomOf(n.name.replace(/^Room/, ""), v3(n.position), x.room, here.field("room")));
        }
        else if ("sun" in x) {
            if (out.sun.length)
                here.fail("is a second Sun: one a map");
            out.sun = [...readLight(x.sun, here.field("sun"))];
        }
        else if ("walk" in x) {
            const m = WALK_POINT.exec(text(x.walk, here.field("walk")));
            if (!m)
                here.field("walk").fail('wants "<path>/<k>": the path\'s name (lower case, -) and the point\'s place along it from 0');
            const closed = "closed" in x && x.closed !== 0 && x.closed !== false;
            walking.set(m[1], [...(walking.get(m[1]) ?? []), { k: Number(m[2]), at: v3(n.position), closed, here }]);
        }
        else if ("lamp" in x) {
            out.lamps.push(readLamp(n.name, v3(n.position), x.lamp, here.field("lamp"), "presence" in x ? presenceOf(x.presence, here.field("presence")) : undefined));
        }
        else if ("start" in x) {
            const name = text(x.start, here.field("start"), { pattern: GAME_NAME });
            // (Link faces along the empty's arrow as Blender shows it, when it lies near the ground; an upright empty, its front)
            out.starts.push({ name, position: v3(n.position), turn: deg(n.facing) });
        }
        else if ("actor" in x) {
            const actor = text(x.actor, here.field("actor"), { pattern: GAME_NAME });
            const scaled = n.scale.some((s) => Math.abs(s - 1) > 1e-4);
            // (an actor stands upright, turned about the up axis to face along the empty's arrow, as an arrival does: the
            // arrow empty's own tilt, lying along the ground, is not the actor's)
            const yaw = n.facing;
            const turned = Math.abs(yaw) > 1e-4;
            index.set(n.name, out.actors.length);
            if ("falls" in x || "hangs" in x || "landed" in x) {
                for (const k of ["falls", "hangs", "landed"])
                    if (!(k in x))
                        here.field(k).fail("goes with falls, hangs and landed: the flag that drops it, the object name of the mark it hangs at, the flag set once down");
                falling.push({ actor: out.actors.length, flag: text(x.falls, here.field("falls"), { pattern: FLAG_ID }), hangs: x.hangs,
                    landed: text(x.landed, here.field("landed"), { pattern: FLAG_ID }), at: here.field("hangs") });
            }
            if ("links" in x) {
                if (!Array.isArray(x.links))
                    here.field("links").fail("wants a list of other actors' object names");
                linking.push({ from: out.actors.length, names: x.links, at: here.field("links") });
            }
            out.actors.push({
                actor,
                ...("place_name" in x ? { name: text(x.place_name, here.field("place_name"), { pattern: GAME_NAME }) } : {}),
                position: v3(n.position),
                // (or the rotation the custom property `rotate` names, degrees about the game's X, Y, Z: a Gold Skulltula
                // hanging upside down in a tree's crown, [180, yaw, 180], as the game places its own)
                ...("rotate" in x ? { rotate: v3(degrees(x.rotate, here.field("rotate"))) } : turned ? { rotate: v3([0, yaw, 0]) } : {}),
                // (or the size the custom property `size` names, per axis of the game's (x, y up, z): an area's box)
                ...("size" in x ? { scale: v3(sizeOf(x.size, here.field("size"))) } : scaled ? { scale: v3(n.scale) } : {}),
                ...(x.static === 1 || x.static === true ? { fixed: true } : {}),
                ...("params" in x ? { params: paramsOf(x.params, here.field("params")) } : {}),
                // (its saved done flag: `flag = 1`, or the game's reset type (24 when 1))
                ...("flag" in x ? { flag: flagOf(x.flag, here.field("flag")) } : {}),
                // (there only while a campaign flag says so; the flag set when it is struck)
                ...("presence" in x ? { presence: presenceOf(x.presence, here.field("presence")) } : {}),
                ...("struck" in x ? { struck: text(x.struck, here.field("struck"), { pattern: FLAG_ID }) } : {}),
                ...("gone" in x ? { gone: text(x.gone, here.field("gone"), { pattern: FLAG_ID }) } : {}),
                ...("on" in x ? { on: text(x.on, here.field("on"), { pattern: ON_ID }) } : {}),
                // (with on: its own flag's name; a torch lit by a flag)
                ...("own" in x ? ("on" in x ? { own: text(x.own, here.field("own"), { pattern: ON_ID }) } : here.field("own").fail("is the own flag of a placement with on: it goes with on")) : {}),
                ...("lit" in x ? { lit: text(x.lit, here.field("lit"), { pattern: FLAG_ID }) } : {}),
                ...("shot" in x ? { shot: text(x.shot, here.field("shot"), { pattern: FLAG_ID }) } : {}),
                ...("heave" in x ? { heave: text(x.heave, here.field("heave"), { pattern: GAME_NAME }) } : {}),
                ...("rail" in x ? { rail: railOf(x.rail, here.field("rail")) } : {}),
                // (an eye switch's flag, set when a shot hits it; `by` the shot it takes)
                ...("eye" in x ? { eye: eyeOf(x, here) } : "by" in x ? here.field("by").fail("is the shot an eye switch takes: it goes with eye") : {}),
                ...("lens" in x ? lensOf(actor, here.field("lens")) : {}),
            });
        }
        else if ("pickup" in x) {
            // (the item lies as it is turned in the scene, upright)
            const yaw = n.facing;
            out.actors.push({
                actor: "",
                pickup: text(x.pickup, here.field("pickup"), { pattern: ID }),
                position: v3(n.position),
                ...(Math.abs(yaw) > 1e-4 ? { rotate: v3([0, yaw, 0]) } : {}),
            });
        }
        else if ("shelf" in x) {
            // (the keeper or the goods stand as turned in the scene, upright: the keeper faces Link's side of the counter)
            const yaw = n.facing;
            index.set(n.name, out.actors.length);
            out.actors.push({
                actor: "",
                shelf: text(x.shelf, here.field("shelf"), { pattern: /^[a-z][a-z0-9]*(-[a-z0-9]+)*(\/\d{1,2})?$/ }),
                position: v3(n.position),
                ...(Math.abs(yaw) > 1e-4 ? { rotate: v3([0, yaw, 0]) } : {}),
            });
        }
        else if ("exit" in x) {
            const to = text(x.exit, here.field("exit"), { pattern: /^[a-z][a-z0-9]*(-[a-z0-9]+)*:[A-Za-z][A-Za-z0-9_]*$/ });
            const [map, start] = to.split(":");
            out.exits.push({ ...boxOf(n), to: map, start, ...("open" in x ? { open: text(x.open, here.field("open"), { pattern: FLAG_ID }) } : {}) });
        }
        else if ("join" in x) {
            out.joins.push({ ...boxOf(n), to: text(x.join, here.field("join"), { pattern: ID }) });
        }
        else if ("group" in x) {
            const refs = x.refs;
            if (refs === null || typeof refs !== "object" || Array.isArray(refs) || !Object.keys(refs).length)
                here.field("refs").fail("wants the actors (and groups) it runs over: { id: object name }");
            grouping.push({ name: n.name, logic: text(x.group, here.field("group"), { pattern: LOGIC }), refs: refs, at: here });
        }
        else if ("wall" in x && roomOfNode(x, here)) {
            // (its presets with it: a room's lava is lava)
            inRoom.push({ room: roomOfNode(x, here), box: solidBox(n, x, here), at: here });
        }
        else if ("wall" in x) {
            if ("presence" in x)
                out.pieces.push({ name: n.name, presence: presenceOf(x.presence, here.field("presence")), drawn: false, box: boxOf(n) });
            else
                out.solids.push(solidBox(n, x, here));
        }
        else if ("water" in x) {
            // (a water there by a flag: its look could be (the game's planes by their Presence), not the water Link swims in,
            // which Longshot writes into the map's collision once: game/mods/campaign-maps/docs/map.md, Not yet)
            if ("level" in x)
                here.field("level").fail("is not yet: a water's level by a flag needs Longshot (content.map's waters by a flag); place the game's water planes with presence for its look (game/mods/campaign-maps/docs/map.md, Not yet)");
            const plane = "plane" in x ? text(x.plane, here.field("plane"), { pattern: GAME_NAME }) : undefined;
            out.waters.push(plane ? { ...boxOf(n), plane } : boxOf(n));
        }
        else if ("turf" in x) {
            const kind = text(x.turf, here.field("turf"));
            if (!TURF_KINDS.includes(kind))
                here.field("turf").fail(`wants one of ${TURF_KINDS.join(", ")} (the game's turf kinds Hyrule Field has)`);
            out.turfs.push({ ...boxOf(n), kind: kind });
        }
        else if (n.bounds && "presence" in x) {
            out.pieces.push({ name: n.name, presence: presenceOf(x.presence, here.field("presence")), drawn: true, box: x.solid !== 0 ? boxOf(n) : null });
        }
        else if (n.bounds && roomOfNode(x, here)) {
            // (drawn from its room's file, not the look)
            if (x.solid !== 0)
                inRoom.push({ room: roomOfNode(x, here), box: solidBox(n, x), at: here });
        }
        else if (n.bounds) {
            out.looks.push(n.name);
            if (x.solid !== 0)
                out.solids.push(solidBox(n, x));
        }
    }
    for (const r of inRoom) {
        const room = out.rooms.find((o) => o.name === r.room);
        if (!room)
            return r.at.field("room").fail(`names no room of the scene (a collection with the custom property room = "${r.room}")`);
        // (a fixed room's walls are the map's; a moving one's follow it)
        if (room.moves)
            room.boxes.push(r.box);
        else
            out.solids.push(r.box);
    }
    const roomNames = new Set();
    for (const r of out.rooms) {
        if (roomNames.has(r.name))
            at.field(`Room${r.name}`).fail("is a second room of that name");
        roomNames.add(r.name);
    }
    if (!out.starts.length)
        at.fail("has no arrival point (an empty with the custom property start)");
    for (const l of linking) {
        const links = l.names.map((v, k) => {
            // (a name, a Reference; or [name, type])
            const [name, type] = Array.isArray(v) ? v : [v, undefined];
            const to = index.get(text(name, l.at.field(String(k))));
            if (to === undefined || to === l.from)
                return l.at.field(String(k)).fail("names no other actor of the scene (an empty with the custom property actor)");
            return { to, ...(type === undefined ? {} : { type: text(type, l.at.field(String(k)), { pattern: GAME_NAME }) }) };
        });
        out.actors[l.from].links = links;
    }
    for (const f of falling) {
        const from = index.get(text(f.hangs, f.at));
        if (from === undefined || from === f.actor)
            f.at.fail("names no other actor of the scene (an empty with the custom property actor): the mark it hangs at");
        out.actors[f.actor].falls = { flag: f.flag, from, landed: f.landed };
    }
    // (each group after the one holding it: the held are written in their holder only)
    const groupNames = new Set(grouping.map((g) => g.name));
    const holder = new Map();
    for (const g of grouping) {
        for (const [id, v] of Object.entries(g.refs)) {
            const name = Array.isArray(v) ? v[0] : v;
            if (typeof name === "string" && groupNames.has(name)) {
                if (name === g.name || holder.has(name))
                    g.at.field("refs").field(id).fail(`holds ${name}, which is ${name === g.name ? "itself" : `${holder.get(name)}'s already`}`);
                holder.set(name, g.name);
            }
        }
    }
    const depth = (name, seen = 0) => {
        const h = holder.get(name);
        if (seen > grouping.length)
            throw new Error(`${file}: the groups hold each other in a ring`);
        return h === undefined ? 0 : 1 + depth(h, seen + 1);
    };
    const ordered = [...grouping].sort((a, b) => depth(a.name) - depth(b.name));
    const groupIndex = new Map(ordered.map((g, k) => [g.name, k]));
    for (const g of ordered) {
        const refs = Object.entries(g.refs).map(([id, v]) => {
            const here = g.at.field("refs").field(id);
            if (!REF_ID.test(id))
                here.fail("is not a name a logic module knows (letters, digits and _)");
            const [name, path] = Array.isArray(v) ? v : [v, undefined];
            const object = text(name, here, { pattern: /^.{1,63}$/ });
            const where = path === undefined ? {} : { path: text(path, here.index(1), { pattern: REF_PATH }) };
            const held = groupIndex.get(object);
            if (held !== undefined)
                return { id, group: held, ...where };
            const to = index.get(object);
            if (to === undefined)
                here.fail("names no actor or group of the scene (an empty with the custom property actor or group)");
            return { id, to, ...where };
        });
        out.groups.push({ logic: g.logic, refs });
    }
    const walks = [];
    for (const [name, ps] of walking) {
        ps.sort((a, b) => a.k - b.k);
        ps.forEach((p, k) => {
            if (p.k !== k)
                p.here.field("walk").fail(`leaves a gap in ${name}: its points are numbered 0, 1, 2... (${k} is missing)`);
        });
        const closed = ps.some((p) => p.closed);
        if (ps.length < (closed ? 3 : 2))
            ps[0].here.field("walk").fail(`${name} has ${ps.length} point${ps.length > 1 ? "s" : ""}: a path has 2 or more (3 to go round)`);
        walks.push({ name, points: ps.map((p) => p.at), closed });
    }
    return walks.length ? { ...out, walks } : out;
}
/** A box as one of the map's solids (Longshot's content.map writes them as the map's collision): at its centre,
 *  lifted, its size, its turn about the up axis. The game's placed walls and floors hold nothing in a map of a mod's
 *  own (the game bakes their collision into its maps' own files). */
export function solidOf(b) {
    return { position: lifted(b.position), size: b.size, ...(b.turn ? { turn: b.turn } : {}) };
}
