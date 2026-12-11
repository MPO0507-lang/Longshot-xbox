// The fixture campaign's own reward: a chest of the game's gives another item, as the pickups mod's taken chests do,
// beside the minigames mod's prizes (two mods' rewards at once, each its own place).
import * as log from "longshot/log";
import { rewards } from "longshot/rules";

try {
  rewards.add({ where: { location: "TestRange/00000000000000c3" }, give: { item: "Item_Test_Bomb" } });
  log.info("fixture: a chest rewarded");
} catch (e) {
  log.warn(`fixture: the chest's reward refused: ${String(e)}`);
}
