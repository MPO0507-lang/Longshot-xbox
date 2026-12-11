// "Take this one": the starting files for one of the game's characters, taken where it stands (npc/3's `takes`:
// game/mods/campaign-npcs/docs/npc.md), from what the game says of the character Link looks at: its actor and where it stands
// (`player.attention()`), the map Link is in (`state().map`, `state().age`) and that map's placements of the actor
// (`read.placements`). The npc.json changes nothing until a field is added; the dialog's skeleton is its words to
// write (with the dialogs mod). No text of the game's is copied: names and the placement's id only. Shared code (the
// NPCs' debug page shows and logs them; tools/take.py writes the same from mod catalog's files).

import { sharingSchedule } from "./names.ts";

type V = { readonly x: number; readonly z: number };

/** One of the map's placements, as `read.placements` gives it: its file's layer too (a schedule's placement, and the
 *  placement patch of `place` and `changes`, are of the static file). */
export type Placed = { readonly id: string; readonly actor: string; readonly layer?: "dynamic" | "static"; readonly position: readonly [number, number, number] };

/** The starting files and what to know of them, or why there are none. */
export type Taken = { readonly npc: object; readonly dialog: object; readonly notes: readonly string[] } | { readonly why: string };

/** The map's name and the age its file is, from the game's map (`KakarikoVillage_Child`: KakarikoVillage, child); a
 *  map with one file for both ages is named alone, the age the one Link is. */
export function mapAndAge(map: string, age: "child" | "adult"): { map: string; age: "child" | "adult" } {
  const m = /^(.+?)_(Child|Adult)(_.+)?$/.exec(map);
  return m ? { map: m[1], age: m[2] === "Child" ? "child" : "adult" } : { map, age };
}

/** An NPC id made from the actor's name (`Npc_Hylia_012_Child`: `hylia-012-child`), 20 characters at most. */
export function idOf(actor: string): string {
  const s = actor
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^npc-/, "")
    .replace(/^-+|-+$/g, "")
    .slice(0, 20)
    .replace(/-+$/, "");
  return /^[a-z]/.test(s) ? s : `n-${s}`.slice(0, 20).replace(/-+$/, "");
}

/** The files that take the character `actor` standing at `at`, in the game's map `map` (`state().map`), Link being
 *  `age`: its placement, of the map's placements of that actor (`placed`, null: the game has no such map), the one
 *  nearest to where it stands of the map's static file (where a day, a place or a change can be given it); one of
 *  the dynamic file only when the static has none, said in the notes (its name can still be given). */
export function takeOne(actor: string, at: V, map: string, age: "child" | "adult", placed: readonly Placed[] | null): Taken {
  if (!/^Npc_/.test(actor)) return { why: `${actor} is not one of the game's characters (an Npc_ actor): it has no day or talk to take` };
  if (placed === null) return { why: `the game has no map "${map}" to read the placements of` };
  const mine = placed.filter((p) => p.actor === actor);
  if (!mine.length) return { why: `${map} does not place ${actor}: the game brings it in itself (a scene, a state of the story), so it cannot be taken where it stands` };
  const far = (p: Placed): number => Math.hypot(p.position[0] - at.x, p.position[2] - at.z);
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
