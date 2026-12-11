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

/** How many frames a line is sent again while the HUD is not there (10 s). */
export const TRIES = 600;

/** What is off with no HUD, as the log says it once. */
const FEATURE = "its lines over the game";

/** A mod's lines and their way to a HUD: `hud` the HUD's exports (null while it is not there), `next` the next frame,
 *  `on` whether the game has a HUD at all. `hudLine` is the one over the hud submod; a test makes its own. */
export type LineSender = {
  /** The line `id` now: `text`, or none (null). Only a change is sent. */
  line(id: string, text: string | null): void;
  /** The HUD did not answer through a whole run of tries: taken as not there, until it answers. */
  readonly absent: boolean;
  /** Done when no sending is under way. */
  settled(): Promise<void>;
};

export function lineSender(hud: () => Promise<HudLib | null>, next: () => Promise<void>, on: () => boolean): LineSender {
  /** The lines as this mod wants them, and as the HUD has taken them. */
  const wanted = new Map<string, string | null>();
  const taken = new Map<string, string | null>();
  let sending: Promise<void> | null = null;
  /** A line changed while a sending was under way: it gets its own try once that one is done. */
  let again = false;
  let absent = false;

  const behind = (): [string, string | null][] => [...wanted].filter(([id, t]) => !taken.has(id) || taken.get(id) !== t);

  /** The lines the HUD has not taken yet sent, in order; again at the next frame while it is not there (10 s at most,
   *  then once a change: a mod played without the HUD does not ask for it every frame). */
  async function send(): Promise<void> {
    let tries = 0;
    // (the bound read at each try: a HUD taken as absent that answers again gets the whole run back)
    for (; tries < (absent ? 1 : TRIES) && behind().length; tries++) {
      const h = await hud();
      for (const [id, text] of behind()) {
        if (!h) break;
        try {
          await h.show(id, text);
          taken.set(id, text);
          absent = false;
        } catch {
          break;
        }
      }
      if (behind().length) await next();
    }
    if (tries >= TRIES) absent = true;
  }

  const start = (): void => {
    again = false;
    sending = send().finally(() => {
      sending = null;
      if (again && behind().length) start();
    });
  };

  return {
    line(id, text) {
      if (wanted.has(id) && wanted.get(id) === text) return;
      wanted.set(id, text);
      // (no HUD in this game: the line is kept as wanted and never sent)
      if (!on()) return;
      if (sending) again = true;
      else start();
    },
    get absent() {
      return absent;
    },
    settled: () => sending ?? Promise.resolve(),
  };
}

const frame = (): Promise<void> =>
  new Promise((done) => {
    const sub = update.on(() => {
      sub.off();
      done();
    });
  });

const sender = lineSender(() => reach<HudLib>(HUD_MOD, FEATURE), frame, () => there(HUD_MOD, FEATURE));

/** The line `id` on the HUD now: `text`, or none (null). Called every frame is fine: only a change is sent. */
export function hudLine(id: string, text: string | null): void {
  sender.line(id, text);
}
