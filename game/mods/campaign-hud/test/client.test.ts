// The HUD's client (the shared package's hud/client.ts) over a HUD of the test's own: a line said while a change is
// on its way is sent too, also after the HUD was taken as absent (it did not answer through a whole run of tries)
// and came back. Game-free: the frames are the test's.

import type { FakeGame, Tests } from "longshot/testing";

import { type HudLib, TRIES, lineSender } from "../vendor/@longshot/campaign-lib@0.1.0/dist/hud/client.js";

export default {
  "a change said while the HUD takes another is sent too, after the HUD was absent and came back": async (
    _game: FakeGame,
    assert,
  ) => {
    let hud: HudLib | null = null;
    let frames = 0;
    const next = async (): Promise<void> => {
      frames++;
    };
    const s = lineSender(
      async () => hud,
      next,
      () => true,
    );
    s.line("clock", "1 s");
    await s.settled();
    assert.equal(frames, TRIES, "tried each frame through a whole run");
    assert.ok(s.absent, "then taken as absent");
    // (the HUD answers again; while it takes the clock's change, the mod says a second line)
    const shown: [string, string | null][] = [];
    hud = {
      show: async (id, text) => {
        shown.push([id, text]);
        if (id === "clock") s.line("wave", "Wave 1 / 2");
      },
    };
    s.line("clock", "2 s");
    await s.settled();
    await s.settled();
    assert.deepEqual(
      shown,
      [
        ["clock", "2 s"],
        ["wave", "Wave 1 / 2"],
      ],
      "the line said meanwhile is sent too",
    );
    assert.ok(!s.absent, "the HUD answers");
  },

  "with no HUD answering, a change is tried once, not every frame": async (_game: FakeGame, assert) => {
    let frames = 0;
    const s = lineSender(
      async () => null,
      async () => {
        frames++;
      },
      () => true,
    );
    s.line("clock", "1 s");
    await s.settled();
    assert.ok(s.absent);
    frames = 0;
    s.line("clock", "2 s");
    await s.settled();
    await s.settled();
    assert.equal(frames, 1, "one try for the change");
  },
} satisfies Tests;
