// A mod that reads Progress's counts, for its tests (progress.test.ts), as an achievements mod would: it logs each
// "changed" it hears, and calls totals() when the test's driver (a stand-in, test/driver) says so in its event "do".
import log from "longshot/log";
import { event, self } from "longshot/mods";
import { totals } from "mod:system/progress";

event("system/progress:changed").on(() => log.info("changed"));
event("test/driver:do").on(async (d) => {
  if (d.to !== self) return;
  try {
    log.info("answer " + JSON.stringify(await totals()));
  } catch (e) {
    log.info("error " + e.name + (e.permission ? " " + e.permission : ""));
  }
});
