// The HUD's client, for the campaign's other submods: `hudLine(id, text)` shows a line of theirs on the campaign's HUD
// (the hud submod's export `show`), null takes it away. Only a change is sent; one said before the HUD has started (a
// mod's own start: the submods start together) is sent again each frame until it is taken. A mod that uses it names
// the hud submod in its dependencies (optional), and needs `state.read` (it waits for the next frame: game.update). The id is
// this mod's own: the HUD keeps a line by the mod that said it, so another mod's line of the same id is another line.
// The hud submod is optional (`"? <its id> >= 0.1.0"`): with no HUD in the game (not installed, turned off:
// ../data/siblings.ts) the lines are not shown, nothing is sent and nothing else changes, said once in the mod's log.
// With a HUD that is there and does not answer (stopped by a fault): after 10 s without it, a change is tried once, not
// every frame.

import { update } from "longshot/game";
import { MODS } from "../data/mods.ts";
import { reach } from "../data/reach.ts";
import { there } from "../data/siblings.ts";

export const HUD_MOD = MODS.hud;

/** The hud submod's export. */
export type HudLib = { show(id: string, text: string | null): Promise<void> };

/** The lines as this mod wants them, and as the HUD has taken them. */
const wanted = new Map<string, string | null>();
const taken = new Map<string, string | null>();
let sending = false;
/** The HUD did not answer through a whole run of tries: taken as not there, until it answers. */
let absent = false;

const behind = (): [string, string | null][] => [...wanted].filter(([id, t]) => !taken.has(id) || taken.get(id) !== t);
const frame = (): Promise<void> =>
  new Promise((done) => {
    const sub = update.on(() => {
      sub.off();
      done();
    });
  });

/** How many frames a line is sent again while the HUD is not there (10 s). */
export const TRIES = 600;

/** The lines the HUD has not taken yet sent, in order; again at the next frame while it is not there (10 s at most,
 *  then once a change: a mod played without the HUD does not ask for it every frame). */
async function send(): Promise<void> {
  if (sending) return;
  sending = true;
  try {
    let tries = 0;
    for (const most = absent ? 1 : TRIES; tries < most && behind().length; tries++) {
      const hud = await reach<HudLib>(HUD_MOD, FEATURE);
      for (const [id, text] of behind()) {
        if (!hud) break;
        try {
          await hud.show(id, text);
          taken.set(id, text);
          absent = false;
        } catch {
          break;
        }
      }
      if (behind().length) await frame();
    }
    if (tries >= TRIES) absent = true;
  } finally {
    sending = false;
  }
}

/** What is off with no HUD, as the log says it once. */
const FEATURE = "its lines over the game";

/** The line `id` on the HUD now: `text`, or none (null). Called every frame is fine: only a change is sent. */
export function hudLine(id: string, text: string | null): void {
  if (wanted.has(id) && wanted.get(id) === text) return;
  wanted.set(id, text);
  // (no HUD in this game: the line is kept as wanted and never sent)
  if (!there(HUD_MOD, FEATURE)) return;
  void send();
}
