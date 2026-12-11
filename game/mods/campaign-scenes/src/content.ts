// The scenes' content module: the game's own cutscenes a scene's file ends early (`ends`), each a flow patch of the
// game's flow: a check before the event it ends at, on to an end of its own while the flag is set. A campaign flag
// (`:id`) stands in the flow as a content flag of this mod's (`endFlag`), kept equal to it by the runtime; a game flag
// is read by its name. A scene with no `ends` declares nothing here: the game's cutscenes stay as they are.

import { flag, patch } from "longshot/content";
import * as log from "longshot/log";

import { anchoredAtData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { endFlag, endPatches, readScenes } from "../vendor/@longshot/campaign-lib@0.1.0/dist/scenes/scene.js";

anchoredAtData();
const scenes = readScenes();
let flags = 0;
for (const s of scenes) {
  s.ends.forEach((e, k) => {
    if (!e.while.startsWith(":")) return;
    flag({ id: endFlag(s, k), kind: "bool" });
    flags++;
  });
}
const flows = endPatches(scenes);
for (const p of flows) patch(p as Parameters<typeof patch>[0]);
if (flows.length)
  log.info(
    `scenes: ${scenes.reduce((n, s) => n + s.ends.length, 0)} of the game's cutscenes ended early under a flag, in ${flows.length} flows (${flags} flags of the campaign's stood for)`,
  );
