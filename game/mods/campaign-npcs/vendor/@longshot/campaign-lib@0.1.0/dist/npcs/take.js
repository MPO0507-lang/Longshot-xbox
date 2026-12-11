import { sharingSchedule } from "./names.js";
export function mapAndAge(map, age) {
    const m = /^(.+?)_(Child|Adult)(_.+)?$/.exec(map);
    return m ? { map: m[1], age: m[2] === "Child" ? "child" : "adult" } : { map, age };
}
export function idOf(actor) {
    const s = actor
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-")
        .replace(/^npc-/, "")
        .replace(/^-+|-+$/g, "")
        .slice(0, 20)
        .replace(/-+$/, "");
    return /^[a-z]/.test(s) ? s : `n-${s}`.slice(0, 20).replace(/-+$/, "");
}
export function takeOne(actor, at, map, age, placed) {
    if (!/^Npc_/.test(actor))
        return { why: `${actor} is not one of the game's characters (an Npc_ actor): it has no day or talk to take` };
    if (placed === null)
        return { why: `the game has no map "${map}" to read the placements of` };
    const mine = placed.filter((p) => p.actor === actor);
    if (!mine.length)
        return { why: `${map} does not place ${actor}: the game brings it in itself (a scene, a state of the story), so it cannot be taken where it stands` };
    const far = (p) => Math.hypot(p.position[0] - at.x, p.position[2] - at.z);
    const fixed = mine.filter((x) => x.layer !== "dynamic");
    const p = (fixed.length ? fixed : mine).reduce((best, x) => (far(x) < far(best) ? x : best));
    const dynamic = p.layer === "dynamic";
    const where = mapAndAge(map, age);
    const id = idOf(actor);
    const shared = sharingSchedule(actor).slice(1);
    const notes = [
        ...(mine.length > 1 ? [`${map} places ${actor} ${mine.length} times: this is the placement nearest to it; a day or a talk given it is every placement's`] : []),
        ...(shared.length ? [`${shared.join(", ")} share${shared.length === 1 ? "s" : ""} its schedule file: a day or a talk given it is theirs too`] : []),
        ...(dynamic ? [`${map} places ${actor} in its dynamic file only: a "day", a "place" or "changes" is not yet (Longshot's schedule and placement patch are of the static file); its "name" can be given`] : []),
    ];
    return {
        npc: { format: "npc/3", id, takes: { actor, map: where.map, placement: p.id }, age: where.age },
        dialog: { format: "dialog/2", id, npc: id, triggers: [{ id: "everyday", inquiries: ["(its words)"] }] },
        notes,
    };
}
