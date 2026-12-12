// Tough Octoroks' content module (docs/modding/content.md#typed-patches): one typed patch, made at the start, giving
// every Octorok twelve life. A patch that never changes is simpler as a patches/ file; patch() is for one made from
// the mod's settings marked restart, its own files, or what its entry read of the player's game and remembered
// (docs/modding/content.md#building-from-the-players-game). It needs the permission content.patch.

import { patch } from "longshot/content";

patch({
  target: "Life/LifeParameters/Enemy_Octorok.game__life__LifeParameters.bgyml",
  ops: [{ op: "set", path: "MaxLife", value: 12 }],
});
