// Which achievements are met, from what the game says now: the items Link holds (`held`), the game's flags and the
// four counts of list.ts. No state of its own: main.ts asks it and keeps the unlocks.

import { ACHIEVEMENTS, BOTTLES, MILK, SONGS } from "./list.ts";
import type { Achievement, Condition } from "./list.ts";

/** What a condition reads: the game's, or a test's stand-in. */
export type Reader = {
  /** How many of an item Link holds; null when the game cannot say (no save loaded). */
  held(item: string): number | null;
  /** A flag's value; null when this build does not know the name or the game's flags are not made yet. */
  flag(name: string): number | null;
  /** A quest step flag's value by its name (`Complete` at the end); null as `flag`'s. */
  step(name: string): string | null;
  /** Whether one of `items` arrived in this run for `reason` (`granted`'s). */
  got(items: readonly string[], reason: string): boolean;
  /** Link's heart containers in quarter hearts (`player.state().maxLife`); null when it cannot be read. */
  maxLife(): number | null;
};

/** The sum of the counts of `names`; null as soon as one is not known. */
function sum(read: Reader, names: readonly string[]): number | null {
  let total = 0;
  for (const name of names) {
    const n = read.held(name);
    if (n === null)
      return null;
    total += n;
  }
  return total;
}

/** A condition's value now (its count), or null when it cannot be read. */
export function value(read: Reader, c: Condition): number | null {
  if ("item" in c)
    return read.held(c.item);
  if ("flag" in c)
    return read.flag(c.flag);
  if ("quest" in c) {
    const step = read.step(c.quest);
    return step === null ? null : step === "Complete" ? 1 : 0;
  }
  if ("got" in c)
    return read.got(c.got, c.reason) ? 1 : 0;
  if (c.count === "bottles")
    return sum(read, BOTTLES);
  if (c.count === "milk")
    return sum(read, MILK);
  if (c.count === "hearts") {
    const quarters = read.maxLife();
    return quarters === null ? null : Math.floor(quarters / 4);
  }
  // (a song learned reads 1: the songs learned, not the times played)
  let learned = 0;
  for (const song of SONGS) {
    const n = read.held(song);
    if (n === null)
      return null;
    learned += n > 0 ? 1 : 0;
  }
  return learned;
}

/** Whether a condition holds now: its value at least its `atLeast` (1 when left out). Unreadable is not met. */
export function holds(read: Reader, c: Condition): boolean {
  const v = value(read, c);
  return v !== null && v >= ("atLeast" in c ? c.atLeast ?? 1 : 1);
}

/** Whether an achievement is met now. */
export function met(read: Reader, a: Achievement): boolean {
  return "all" in a ? a.all.every((c) => holds(read, c)) : a.any.some((c) => holds(read, c));
}

/** The achievements met now that `unlocked` does not have yet, in the list's order. */
export function newlyMet(read: Reader, unlocked: ReadonlySet<string>): Achievement[] {
  return ACHIEVEMENTS.filter((a) => !unlocked.has(a.id) && met(read, a));
}

/** Every flag name the list reads, its quests' step flags too. */
export function flagNames(): string[] {
  const names = new Set<string>();
  for (const a of ACHIEVEMENTS)
    for (const c of "all" in a ? a.all : a.any)
      if ("flag" in c)
        names.add(c.flag);
      else if ("quest" in c)
        names.add(c.quest);
  return [...names];
}
