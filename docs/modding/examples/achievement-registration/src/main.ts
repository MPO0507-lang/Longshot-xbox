import log from "longshot/log";
import player from "longshot/player";
import { every } from "longshot/time";
import { register, reportProgress } from "mod:system/achievements";

const id = "ten-rupees";
const warn = (error: unknown) => log.warn(String(error));

function report(): void {
  const count = player.state()?.rupees;
  if (typeof count === "number") void reportProgress(id, count).catch(warn);
}

void register({
  id,
  tier: "blue",
  title: "Carry Ten Rupees",
  description: "Carry ten rupees at the same time.",
  target: 10,
}).then(() => {
  report();
  every(1, report);
}, warn);
