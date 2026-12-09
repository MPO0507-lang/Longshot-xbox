// Two lines at its start; at its 30th frame the first changed and the second taken away.
import { update } from "longshot/game";

import { hudLine } from "../vendor/@longshot/campaign-lib@0.1.0/dist/hud/client.js";

hudLine("battle", "Wave 1 / 2   2 left");
hudLine("dive", "3 / 5   40 s");
let n = 0;
const sub = update.on(() => {
  if (++n < 30) return;
  hudLine("battle", "Wave 2 / 2   1 left");
  hudLine("dive", null);
  sub.off();
});
