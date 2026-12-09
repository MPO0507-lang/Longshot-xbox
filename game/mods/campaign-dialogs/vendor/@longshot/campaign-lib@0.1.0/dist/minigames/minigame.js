// The minigame structure, "flame.minigame/1" (game/mods/campaign-minigames/docs/minigame.md): a game Link plays for a prize, its host, its fee
// and time, and what it is made of. One kind so far, "dive": things set out under water, all to be picked up in time.
import { FLAG, GAME_NAME, ID, list, localized, number, path, object, optional, readFile, text, } from "../data/read.js";
function readVec(v, at) {
    const [x, y, z] = list(v, at, { min: 3, max: 3 }).map((n, i) => number(n, at.index(i), { min: -100000, max: 100000 }));
    return { x, y, z };
}
function readTarget(v, at) {
    const o = object(v, at, ["actor", "at"]);
    return { actor: text(o.actor, at.field("actor"), { pattern: GAME_NAME }), at: readVec(o.at, at.field("at")) };
}
function readThrow(v, at) {
    const o = object(v, at, ["eye", "look", "play", "every", "flight", "land"]);
    const land = optional(o, "land", at, (x, a) => number(x, a, { min: -100000, max: 100000 }));
    const play = optional(o, "play", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_]{0,63}$/ }));
    return {
        eye: readVec(o.eye, at.field("eye")),
        look: readVec(o.look, at.field("look")),
        ...(play !== undefined ? { play } : {}),
        every: optional(o, "every", at, (x, a) => number(x, a, { min: 0.1, max: 2 })) ?? 0.35,
        flight: optional(o, "flight", at, (x, a) => number(x, a, { min: 0.3, max: 3 })) ?? 1,
        ...(land !== undefined ? { land } : {}),
    };
}
function readPrize(v, at) {
    const o = object(v, at, ["item", "count", "rupees"]);
    const item = optional(o, "item", at, (x, a) => text(x, a));
    if (item !== undefined && !ID.test(item) && !GAME_NAME.test(item))
        at.field("item").fail(`"${item}" is neither a tier of the campaign's nor an item of the game's`);
    const rupees = optional(o, "rupees", at, (x, a) => number(x, a, { min: 1, max: 999, whole: true })) ?? 0;
    if (item === undefined && rupees === 0)
        at.fail("gives nothing: wants an item, rupees or both");
    return {
        ...(item !== undefined ? { item } : {}),
        count: optional(o, "count", at, (x, a) => number(x, a, { min: 1, max: 99, whole: true })) ?? 1,
        rupees,
    };
}
function readMinigame(o, at) {
    object(o, at, ["format", "id", "name", "kind", "host", "map", "fee", "time", "origin", "targets", "prizes", "requires", "throw", "music", "win", "lose"]);
    const kind = text(o.kind, at.field("kind"));
    if (kind !== "dive")
        at.field("kind").fail('wants "dive" (the one kind so far)');
    const host = optional(o, "host", at, (x, a) => text(x, a));
    if (host !== undefined && !ID.test(host) && !GAME_NAME.test(host))
        at.field("host").fail(`"${host}" is neither an NPC of the campaign's nor an actor of the game's`);
    const map = optional(o, "map", at, (x, a) => text(x, a, { pattern: /^[A-Za-z][A-Za-z0-9_-]{0,63}$/ }));
    const origin = optional(o, "origin", at, (x, a) => text(x, a)) ?? "map";
    const thrown = optional(o, "throw", at, readThrow);
    const music = optional(o, "music", at, (x, a) => path(x, a, [".ogg", ".wav"]));
    const win = optional(o, "win", at, (x, a) => path(x, a, [".ogg", ".wav"]));
    const lose = optional(o, "lose", at, (x, a) => path(x, a, [".ogg", ".wav"]));
    if (thrown && host === undefined)
        at.field("throw").fail('is the host\'s: wants a "host"');
    if (origin !== "map" && origin !== "player")
        return at.field("origin").fail('wants "map" or "player"');
    return {
        id: text(o.id, at.field("id"), { pattern: ID, max: 40 }),
        name: localized(o.name ?? at.field("name").fail("wants its name"), at.field("name")),
        kind: "dive",
        ...(host !== undefined ? { host } : {}),
        ...(map !== undefined ? { map } : {}),
        fee: optional(o, "fee", at, (x, a) => number(x, a, { min: 0, max: 999, whole: true })) ?? 0,
        time: number(o.time, at.field("time"), { min: 5, max: 600 }),
        origin,
        // 16: what a mod may have spawned at once.
        targets: list(o.targets, at.field("targets"), { min: 1, max: 16 }).map((x, i) => readTarget(x, at.field("targets").index(i))),
        prizes: list(o.prizes, at.field("prizes"), { min: 1, max: 8 }).map((x, i) => readPrize(x, at.field("prizes").index(i))),
        requires: (optional(o, "requires", at, (x, a) => list(x, a, { max: 16 })) ?? []).map((f, i) => text(f, at.field("requires").index(i), { pattern: FLAG })),
        ...(thrown ? { throw: thrown } : {}),
        ...(music !== undefined ? { music } : {}),
        ...(win !== undefined ? { win } : {}),
        ...(lose !== undefined ? { lose } : {}),
    };
}
export const MINIGAME = { structure: "minigame", current: 1, migrate: {}, read: readMinigame };
export function readMinigameFile(file, value) {
    return readFile(MINIGAME, file, value);
}
