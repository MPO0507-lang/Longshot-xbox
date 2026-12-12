// Tests that only the fake game can run (Longshot's testing.md: "A test that needs something only the fake game can
// make ... says so, and runs only there"): they make up actors, maps, a navmesh or stand-in mods with the fake game's
// own helpers (setActor, enterMap, navmesh, addMod, fakeMod), which the real game refuses. Marked `fake: true`, the
// real game's test mode (`mod test --game`) reports them skipped rather than failed.

import type { Tests } from "longshot/testing";

/** Each test of `tests` marked to run in the fake game only. */
export function fakeOnly<T extends Tests>(tests: T): T {
  const out: { [name: string]: unknown } = {};
  for (const [name, t] of Object.entries(tests))
    out[name] = typeof t === "function" ? { fake: true, run: t } : { ...t, fake: true };
  return out as T;
}
