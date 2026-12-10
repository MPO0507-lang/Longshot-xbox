// The fixture campaign's own part, in short, as the test's driver (a stand-in mod, "test/driver") says: the NPCs
// spawned where Link is told to the scenes mod (its export `npcsHere`, as the mod that spawns a campaign's NPCs tells
// them), and the camera held by another mod for a while (as a minigame's throw holds it).
import camera from "longshot/camera";
import * as log from "longshot/log";
import { event, load } from "longshot/mods";

let held = null;
event("test/driver:npcs").on((keys) => {
  void load("system/campaign-scenes")
    .then((lib) => lib.npcsHere(keys))
    .catch((e) => log.warn(`fixture: npcsHere: ${String(e)}`));
});
event("test/driver:camera").on(({ hold }) => {
  if (hold) held = camera.override();
  else held?.release();
  if (!hold) held = null;
});
