// Each export of the maps mod called once, what it answered said in the log: "caller: <export>: <answer or error>".
import { load } from "longshot/mods";
import * as log from "longshot/log";

const maps = await load("system/campaign-maps");
const calls = [
  ["goTo", () => maps.goTo("hall")],
  ["music", () => maps.music(null)],
  ["room", () => maps.room("hall", "Door", { shown: true })],
  ["rooms", () => maps.rooms()],
  ["laid", () => maps.laid()],
];
for (const [name, call] of calls) {
  try {
    const r = await call();
    log.info(`caller: ${name}: answered ${r === null ? "null" : typeof r}`);
  } catch (e) {
    log.info(`caller: ${name}: ${e && e.name}`);
  }
}
