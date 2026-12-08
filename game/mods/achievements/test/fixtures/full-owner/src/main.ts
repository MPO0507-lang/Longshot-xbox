import { update } from "longshot/game";
import log from "longshot/log";
import player from "longshot/player";
import { register } from "mod:system/achievements";

const entry = (index: number) => ({
  id: "award-" + index,
  tier: "green" as const,
  title: "Test achievement " + index,
  description: "An entry in the registration limit test.",
});

async function fill() {
  for (let index = 0; index < 64; index++) await register(entry(index));
  log.info("Registration limit reached");
  const subscription = update.on(() => {
    if (player.state()?.rupees !== 1) return;
    subscription.off();
    void register(entry(64)).catch((error: unknown) => log.info(String(error)));
  });
}

void fill().catch((error: unknown) => log.error(String(error)));
