// The Progress window's rules, apart from its drawing (main.tsx): the list the window shows, from the catalogue and the
// lines' states that longshot/progress gives (the game works the states out, once for every mod), and each line's
// texts. Pure, so the tests run it alone.
//
// The list is the launcher's Progress page's: the story's next steps first, then area by area (the area Link is in
// first, then those with something feasible, then the story's order), each area's lines by kind, what is done or
// feasible first. What it shows is one choice of three (Show: what is feasible now, what is left, or all of the game
// with what is done); the first two stop at the current chapter. Each line's value cell says the one thing to know
// about it, by what it is (cell()).

import type { IconName } from "longshot/ui";
import type { lists } from "longshot/progress";

/** A line of the catalogue (longshot/progress's catalogue(), what the window uses of it) */
export interface Line {
  /** Its named id, `<kind>.<area>.<name>`: its texts' key */
  id: string;
  kind: string;
  /** The game's map key it happens in */
  area: string;
  /** Where the catalogue lists it: an area key, STORY or SideQuests */
  place: string;
  chapter: number;
  /** What it gives (a key of the catalogue's rewards) */
  reward: string;
  /** The placement ids (16 hex digits) where a map has the thing: a chest, a Piece of Heart, a Gold Skulltula */
  placements: string[];
}

/** The catalogue and its lists, as longshot/progress's catalogue() and lists() give them */
export interface Catalogue {
  lines: Line[];
  /** How many chapters the story has */
  chapters: number;
  /** Every key a line's place or area can be */
  places: string[];
  /** The game's areas in the order the story reaches them (one unknown goes last) */
  areas: string[];
  /** The kinds of lines, in the order an area shows them */
  kinds: string[];
  /** The kinds whose lines say what they give by their kind or name (a Piece of Heart, a token) */
  rewardInName: ReadonlySet<string>;
  /** The kinds of reward the window filters by; the last takes what no other fits */
  rewards: string[];
}

/** The catalogue as the window keeps it, from longshot/progress's catalogue() (its lines) and lists() */
export function catalogueOf(lines: readonly Line[], ls: ReturnType<typeof lists>): Catalogue {
  return {
    lines: lines.map(({ id, kind, area, place, chapter, reward, placements }) =>
      ({ id, kind, area, place, chapter, reward, placements })),
    chapters: ls.chapters.length,
    places: ls.places.map((p) => p.key),
    areas: ls.areas.map((a) => a.key),
    kinds: ls.kinds.map((k) => k.key),
    rewardInName: new Set(ls.kinds.filter((k) => k.rewardInName).map((k) => k.key)),
    rewards: ls.rewards.map((r) => r.key),
  };
}

/** A line's state now */
export interface State {
  done: boolean;
  /** Feasible now (done or not): one of its paths has every requirement met */
  feasible: boolean;
}

const DONE: State = { done: true, feasible: true };
const AVAILABLE: State = { done: false, feasible: true };
const LOCKED: State = { done: false, feasible: false };

/** A state of longshot/progress's states() as the window reads it */
export function stateOf(s: string): State {
  return s === "done" ? DONE : s === "available" ? AVAILABLE : LOCKED;
}

/** Each kind's built-in icon (longshot/ui's Icon names) */
export const KIND_ICONS: Record<string, IconName> = {
  story: "flag", quest: "flag", minigame: "clock", trade: "rupee", chest: "key", heart: "heart", fairy: "plus",
  bean: "dot", poe: "eye", skulltula: "star",
};

/** The lines worth a mark in the world now: feasible, not done, with a placement in `positions` (by its id); at most
 *  `max`, the nearest to `from` first when it is known, and none farther than `reach` metres from it */
export function marks(c: Catalogue, states: State[], positions: ReadonlyMap<string, [number, number, number]>,
  from: [number, number, number] | null, max: number, reach = Infinity): { line: number; at: [number, number, number] }[] {
  // (each one's distance worked out once, not at every comparison of the sort; none farther than reach from `from`)
  const out: { line: number; at: [number, number, number]; d: number }[] = [];
  const far = from ? reach * reach : Infinity;
  for (let i = 0; i < c.lines.length; i++) {
    if (states[i].done || !states[i].feasible)
      continue;
    // (a Gold Skulltula's placement is its second id (+2), not the first: both are listed)
    for (const id of c.lines[i].placements) {
      const at = positions.get(id);
      if (at) {
        const d = from ? (at[0] - from[0]) ** 2 + (at[1] - from[1]) ** 2 + (at[2] - from[2]) ** 2 : 0;
        if (d <= far)
          out.push({ line: i, at, d });
        break;
      }
    }
  }
  if (from)
    out.sort((a, b) => a.d - b.d);
  return out.slice(0, max).map(({ line, at }) => ({ line, at }));
}

const rank = (list: readonly string[], key: string): number => {
  const i = list.indexOf(key);
  return i < 0 ? list.length : i;
};

/** The areas the map Hyrule Field holds */
const IN_FIELD = new Set(["HyruleField", "LakeHylia", "LonLonRanch"]);

/** A map's placements read for their positions (only the catalogue's lines', by id), the one map Link is in. A read
 *  refused, at once (LimitError with the content queue full of other mods' reads: `ask` throws) or later, is asked again
 *  for that map after FIRST_MS, doubling up to MAX_MS, when `warn` says it once for that map. `ask` and `clock` are
 *  the game's (content.read.placements, time.now), a test's in the tests. */
export class PlacementReads {
  static readonly FIRST_MS = 1000;
  static readonly MAX_MS = 30000;
  /** The map whose placements were read last (or are being read), and their positions by id */
  private map = "";
  private positions = new Map<string, [number, number, number]>();
  private failedMap = "";
  private retryAt = 0;
  private retryMs = 0;
  /** The maps whose failure `warn` has said */
  private readonly said = new Set<string>();

  constructor(
    private readonly ask: (map: string) => Promise<readonly { id: string; position: [number, number, number] }[] | null>,
    private readonly clock: () => number,
    private readonly warn: (map: string, e: unknown) => void,
  ) {}

  /** The positions in `map` of `c`'s placements, by id: empty until its placements are read */
  of(c: Catalogue, map: string | null): ReadonlyMap<string, [number, number, number]> {
    if (map && map !== this.map && (map !== this.failedMap || this.clock() >= this.retryAt)) {
      this.map = map;
      this.positions = new Map();
      const got = this.positions, wanted = new Set(c.lines.flatMap((l) => l.placements));
      let asked: Promise<readonly { id: string; position: [number, number, number] }[] | null>;
      try {
        asked = this.ask(map);
      } catch (e) {
        asked = Promise.reject(e);   // (refused at once: as a read refused later, asked again)
      }
      asked.then((list) => {
        // (another map's read since, or a load: that one's, its backoff too)
        if (this.positions !== got)
          return;
        if (this.failedMap === map)
          this.failedMap = "";
        for (const p of list ?? [])
          if (wanted.has(p.id))
            got.set(p.id, p.position);
      }, (e: unknown) => {
        // (another map's read since, or a load: that one's)
        if (this.positions !== got)
          return;
        this.map = "";
        this.retryMs = this.failedMap === map ? Math.min(this.retryMs * 2, PlacementReads.MAX_MS) : PlacementReads.FIRST_MS;
        this.failedMap = map;
        this.retryAt = this.clock() + this.retryMs;
        if (this.retryMs === PlacementReads.MAX_MS && !this.said.has(map)) {
          this.said.add(map);
          this.warn(map, e);
        }
      });
    }
    return this.positions;
  }

  /** A map loaded: what was read or refused before goes, its next read asked at once */
  reset(): void {
    this.map = "";
    this.positions = new Map();
    this.failedMap = "";
    this.retryMs = 0;
  }
}

/** Of the lines of Hyrule Field's areas placed in `positions` (the map's), the area of the one nearest `at`: the game
 *  keeps no place of Link's to read inside the field (its own place volumes only show a banner, the ranch's at its
 *  gate), so its lines tell the lake, the ranch and the field apart */
export function nearestArea(c: Catalogue, positions: ReadonlyMap<string, [number, number, number]>,
  at: [number, number, number]): string | null {
  let best = Infinity, area: string | null = null;
  for (const l of c.lines) {
    if (!IN_FIELD.has(l.place))
      continue;
    for (const id of l.placements) {
      const p = positions.get(id);
      if (!p)
        continue;
      const d = (p[0] - at[0]) ** 2 + (p[1] - at[1]) ** 2 + (p[2] - at[2]) ** 2;
      if (d < best) {
        best = d;
        area = l.place;
      }
    }
  }
  return area;
}

/** The area Link is in: the map's name to its first "_"; inside Hyrule Field, the area of the nearest line (`near`,
 *  nearestArea's), else Lake Hylia or Lon Lon Ranch when the game's last saved place says so (the map holds both) */
export function areaOf(map: string | null, savedPlace: string | null, near: string | null = null): string {
  const area = (map ?? "").split("_")[0];
  if (area === "HyruleField" && near)
    return near;
  if (area === "HyruleField" && (savedPlace === "LakeHylia" || savedPlace === "LonLonRanch"))
    return savedPlace;
  return area;
}

/** What the list shows */
export const SHOWS = ["feasible", "left", "all"] as const;
export type Show = (typeof SHOWS)[number];

/** The current chapter: the first whose story is not done (the last when all is) */
export function current(c: Catalogue, states: State[]): number {
  for (let ch = 0; ch < c.chapters; ch++)
    if (c.lines.some((l, i) => l.chapter === ch && l.place === STORY && !states[i].done))
      return ch;
  return Math.max(0, c.chapters - 1);
}

/** The story, as the atlas's first entry is keyed */
export const STORY = "Story";

/** An entry of the atlas's list of areas: the story first, then the areas in the story's order */
export interface Zone {
  key: string;
  done: number;
  /** Feasible now and not done */
  feasible: number;
  total: number;
}

/** The atlas's list: the story, then every area of the catalogue in the story's order (its lines whatever the choice
 *  of what is shown, so its counts and bars do not move with it) */
export function zones(c: Catalogue, states: State[]): Zone[] {
  const by = new Map<string, Zone>();
  c.lines.forEach((l, i) => {
    const key = l.place === STORY ? STORY : l.area;
    const z = by.get(key) ?? { key, done: 0, feasible: 0, total: 0 };
    by.set(key, z);
    z.total++;
    if (states[i].done)
      z.done++;
    else if (states[i].feasible)
      z.feasible++;
  });
  return [...by.values()].sort((a, b) => Number(b.key === STORY) - Number(a.key === STORY)
    || rank(c.areas, a.key) - rank(c.areas, b.key));
}

/** One kind's lines in an area, as shown */
export interface Group {
  kind: string;
  /** Of the kind's lines in the area, whatever is shown */
  done: number;
  total: number;
  lines: number[];
}

/** An area's lines (STORY: the story's) as shown, kind by kind: what is feasible first, then what is not yet, then what
 *  is done; the rewards switched off left out. "feasible" and "left" stop at the current chapter */
export function groups(c: Catalogue, states: State[], zone: string, show: Show, rewardsOff: ReadonlySet<string>): Group[] {
  const cur = current(c, states);
  const by = new Map<string, Group>();
  c.lines.forEach((l, i) => {
    if ((zone === STORY) !== (l.place === STORY) || (zone !== STORY && l.area !== zone))
      return;
    const g = by.get(l.kind) ?? { kind: l.kind, done: 0, total: 0, lines: [] };
    by.set(l.kind, g);
    g.total++;
    g.done += states[i].done ? 1 : 0;
    const s = states[i];
    // (what is feasible now is, whatever its chapter, so the area's count and its list agree; what is left stops at the
    // current chapter)
    const shown = show === "all" || (show === "left" ? !s.done && l.chapter <= cur : s.feasible && !s.done);
    if (shown && !rewardsOff.has(l.reward))
      g.lines.push(i);
  });
  const order = (i: number): number => (states[i].done ? 2 : states[i].feasible ? 0 : 1);
  for (const g of by.values())
    g.lines.sort((a, b) => order(a) - order(b) || c.lines[a].chapter - c.lines[b].chapter);
  return [...by.values()].filter((g) => g.lines.length).sort((a, b) => rank(c.kinds, a.kind) - rank(c.kinds, b.kind));
}

/** The story's next step: its first line not done, what is feasible first (-1 when all is done) */
export function nextStep(c: Catalogue, states: State[]): number {
  let best = -1;
  c.lines.forEach((l, i) => {
    if (l.place !== STORY || states[i].done)
      return;
    if (best < 0 || (states[i].feasible && !states[best].feasible)
      || (states[i].feasible === states[best].feasible && l.chapter < c.lines[best].chapter))
      best = i;
  });
  return best;
}

/** Done and all of one kind, over the whole catalogue (the header's Skulltulas, and its hearts: Pieces of Heart and Heart Containers) */
export function kindCount(c: Catalogue, states: State[], kind: string): { done: number; total: number } {
  let done = 0, total = 0;
  c.lines.forEach((l, i) => {
    if (l.kind === kind) {
      total++;
      done += states[i].done ? 1 : 0;
    }
  });
  return { done, total };
}

// ---- the texts ----

/** The words the needs texts use in one language (longshot/progress's needsWords): what only one age uses, what an
 *  adult has had since the way to the Master Sword, the words for an age at a needs text's end, and "or" */
export interface Words {
  /** " · <adult>" at the end of a needs text, " · <child>" */
  adult: RegExp;
  child: RegExp;
  adultOnly: RegExp;
  childOnly: RegExp;
  adultHas: RegExp;
  /** The words between two ways ("or") */
  or: string[];
}

const escape = (s: string): string => s.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
/** A needs word's text ("a|b|c", lower case): its alternatives, each as written */
const choices = (t: string): string[] => t.split("|").map((x) => x.trim()).filter((x) => x);
const anyOf = (t: string): string => choices(t).map(escape).join("|") || "(?!)";

/** The catalogue's texts in one language, each read once: `of` is longshot/progress's text (a test's table in the
 *  tests), its keys a line's id for its name, `<id>.reward`, `.needs`, `.detail`, `chapter.<n>`, `place.<key>`,
 *  `kind.<kind>`, `reward.<reward>` and `needs.<word>` */
export class Texts {
  private readonly kept = new Map<string, string>();
  private readonly partsOf = new Map<string, [string, string, string]>();
  private w: Words | null = null;

  constructor(private readonly of: (key: string) => string | null) {}

  /** The text of `key` ("" when the catalogue has none) */
  get(key: string): string {
    let t = this.kept.get(key);
    if (t === undefined) {
      t = this.of(key) ?? "";
      this.kept.set(key, t);
    }
    return t;
  }

  name(l: Line): string {
    return this.get(l.id) || l.id;
  }

  chapter(n: number): string {
    return this.get(`chapter.${n}`);
  }

  place(key: string): string {
    return this.get(`place.${key}`) || key;
  }

  kind(key: string): string {
    return this.get(`kind.${key}`) || key;
  }

  reward(key: string): string {
    return this.get(`reward.${key}`) || key;
  }

  get words(): Words {
    if (!this.w) {
      const n = (k: string): string => this.get(`needs.${k}`);
      this.w = {
        adult: new RegExp(`^ · (${anyOf(n("adult"))})$`),
        child: new RegExp(`^ · (${anyOf(n("child"))})$`),
        adultOnly: new RegExp(`^(${anyOf(n("adult_only"))})$`),
        childOnly: new RegExp(`^(${anyOf(n("child_only"))})$`),
        adultHas: new RegExp(`^(${anyOf(n("adult_has"))})$`),
        or: choices(n("or")),
      };
    }
    return this.w;
  }

  /** Reward, needs, detail: each with a capital, the needs without an age an item already says */
  parts(l: Line): [string, string, string] {
    let p = this.partsOf.get(l.id);
    if (!p) {
      // (each part shows on its own: it starts with a capital, "arc des fées" or not)
      p = [capital(this.get(`${l.id}.reward`)), capital(ageless(this.get(`${l.id}.needs`), this.words)),
        capital(this.get(`${l.id}.detail`))];
      this.partsOf.set(l.id, p);
    }
    return p;
  }
}

/** A line's needs without its age when an item it needs is that age's alone ("Fairy Bow · as an adult": "Fairy Bow");
 *  an item that is one way of several (in "or" or in brackets) does not tell the age */
export function ageless(needs: string, w: Words): string {
  const at = needs.lastIndexOf(" · ");
  if (at < 0)
    return needs;
  const items = needs.slice(0, at), age = needs.slice(at);
  const ages: [RegExp, RegExp][] = [[w.adult, w.adultOnly], [w.child, w.childOnly]];
  for (const [word, only] of ages)
    if (word.test(age.toLowerCase()) && items.split(", ").some((x) => only.test(x.trim().toLowerCase())))
      return items;
  return needs;
}

/** What a value cell says, and how it reads */
export interface Cell {
  tone: "plain" | "missing" | "done";
  text: string;
}

/** The reward when the line's name does not say it already */
export function reward(c: Catalogue, tx: Texts, l: Line): string {
  const r = tx.parts(l)[0];
  if (c.rewardInName.has(l.kind))
    return "";
  return !r || tx.name(l).toLowerCase().includes(r.toLowerCase()) ? "" : r;
}

const capital = (s: string): string => s ? s[0].toUpperCase() + s.slice(1) : s;
/** Needs as they show: each condition with a capital ("Grappin, Bombes · Adulte"), the first and each after ", " or
 *  " · ", its word after an "or" that starts it ("Bombes · ou Adulte"); what is in brackets as it is written */
export function conditions(needs: string, w: Words): string {
  const or = w.or.length ? `(?:(?:${w.or.map(escape).join("|")}) )?` : "";
  const first = new RegExp(`(^|, | · )(${or})(\\p{Ll})`, "gu"), next = new RegExp(`(, | · )(${or})(\\p{Ll})`, "gu");
  return needs.split(/(\([^)]*\))/).map((p, i) => i % 2 ? p
    : p.replace(i === 0 ? first : next, (_, at: string, o: string, c: string) => at + o + c.toUpperCase())).join("");
}
const join = (p: string[]): string => p.filter((x) => x).join(" · ");
/** The first of two ways ("A · ou B", "A or B") */
const firstWay = (s: string, w: Words): string => w.or.length
  ? s.split(new RegExp(w.or.map((o) => ` · ${escape(o)} | ${escape(o)} `).join("|")))[0] : s;
/** Night, when the detail asks for it (what is there by day is there at night too) */
const moment = (d: string): string => ["la nuit", "de nuit", "at night"].find((n) => d.toLowerCase().includes(n)) ?? "";
/** The first price in the detail */
const cost = (d: string): string => /(\d+ (?:rubis|rupees))/.exec(d)?.[1] ?? "";
/** The detail to its first ':', ';' or '(' */
const firstClause = (d: string): string => d.split(/[:;(]/)[0].trimEnd();

/** A line's needs as the value cell says them: the first way, without what is in brackets (the detail below says it
 *  in full) and, when it asks for an adult, without what an adult has already ("Ocarina · as an adult": "As an adult") */
export function brief(needs: string, w: Words): string {
  const way = firstWay(needs.replace(/\s*\([^)]*\)/g, ""), w).trim();
  const at = way.lastIndexOf(" · "), age = at < 0 ? "" : way.slice(at);
  if (!w.adult.test(age.toLowerCase()))
    return conditions(fit(way), w);
  const items = way.slice(0, at).split(", ").filter((x) => !w.adultHas.test(x.trim().toLowerCase()));
  return conditions(fit(items.length ? ageless(items.join(", ") + age, w) : age.slice(3)), w);
}

/** What the value cell holds on one line (560 px at 17 px): past it, the first items and how many more */
const BRIEF_MAX = 60;
function fit(needs: string): string {
  if (needs.length <= BRIEF_MAX)
    return needs;
  const at = needs.lastIndexOf(" · "), age = at < 0 ? "" : needs.slice(at);
  const items = (at < 0 ? needs : needs.slice(0, at)).split(", ");
  for (let n = items.length - 1; n > 0; n--) {
    const short = `${items.slice(0, n).join(", ")} +${items.length - n}${age}`;
    if (short.length <= BRIEF_MAX)
      return short;
  }
  return needs;
}

/** The value cell's one thing to know, by what the line is: done; not feasible yet, what it needs (its first way) or
 *  that it comes later in the story; a chest's, a side quest's, a minigame's or the story's reward; for the rest, what
 *  it takes (what to bring, the night unless the needs say it, the price), else the start of how to do it */
export function cell(c: Catalogue, tx: Texts, l: Line, s: State, words: { done: string; later: string }): Cell {
  if (s.done)
    return { tone: "done", text: words.done };
  const [, needs, detail] = tx.parts(l);
  const w = tx.words;
  if (!s.feasible)
    return { tone: "missing", text: needs ? brief(needs, w) : words.later };
  const r = reward(c, tx, l), said = needs ? brief(needs, w) : "", price = cost(detail);
  const night = moment(detail), when = night && !said.toLowerCase().includes(night) ? night : "";
  if (r && (rank(c.kinds, l.kind) <= rank(c.kinds, "minigame") || l.kind === "chest"))
    return { tone: "plain", text: capital(join([r, when])) };
  const how = join([said, when, price]);
  return { tone: "plain", text: capital(how || firstClause(detail)) };
}
