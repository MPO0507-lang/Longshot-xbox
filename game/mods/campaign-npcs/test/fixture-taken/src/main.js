// The fixture campaign hears the NPCs mod's event "here" as the scenes mod does, and says what it heard (a test reads
// its own mod's event only so).
import { event } from "longshot/mods";
import * as log from "longshot/log";

event("system/campaign-npcs:here").on(({ keys }) =>
  log.info(`heard here: ${Object.keys(keys).sort().join(",") || "none"}`),
);
