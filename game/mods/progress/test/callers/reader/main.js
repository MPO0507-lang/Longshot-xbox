// A mod that reads Progress's counts, for its tests (progress.test.ts), as an achievements mod would: it logs each
// "changed" it hears, and calls totals() when the test's driver (a stand-in, test/driver) says so in its event "do",
// logging what the test checks of the answer (the whole of it is longer than a log line).
import log from "longshot/log";
import { event, self } from "longshot/mods";
import { totals } from "mod:system/progress";

const KINDS = ["chest", "heart", "skulltula", "story"];

event("system/progress:changed").on(() => log.info("changed"));
event("test/driver:do").on(async (d) => {
  if (d.to !== self) return;
  try {
    const t = await totals();
    const pick = (counts) => Object.fromEntries(KINDS.map((k) => [k, counts[k] ?? null]));
    // (each kind's total over the areas, which the whole game's must equal)
    const sum = Object.fromEntries(KINDS.map((k) => [k, Object.values(t.areas).reduce((n, a) => n + (a[k]?.total ?? 0), 0)]));
    // (a log line is cut past some 240 characters: three of them, "answer" last)
    log.info("all " + JSON.stringify(pick(t.all)));
    log.info("valley " + JSON.stringify(pick(t.areas.GerudoValley)));
    log.info("answer " + JSON.stringify({ chapter: t.chapter, story: t.areas.Story?.story ?? null, sum }));
  } catch (e) {
    log.info("error " + e.name + (e.permission ? " " + e.permission : ""));
  }
});
