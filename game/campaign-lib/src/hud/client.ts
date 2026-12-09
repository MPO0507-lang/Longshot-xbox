// The HUD's client, for the campaign's other submods: `hudLine(id, text)` shows a line of theirs on the campaign's HUD
// (the hud submod's export `show`), null takes it away. Only a change is sent; one said before the HUD has started (a
// mod's own start: the submods start together) is sent again each frame until it is taken. A mod that uses it names
// the hud submod in its dependencies, and needs `state.read` (it waits for the next frame: game.update).

import { update } from "longshot/game";
import { load } from "longshot/mods";
import { MODS } from "../data/mods.ts";

export const HUD_MOD = MODS.hud;

/** The hud submod's export. */
export type HudLib = { show(id: string, text: string | null): Promise<void> };

/** The lines as this mod wants them, and as the HUD has taken them. */
const wanted = new Map<string, string | null>();
const taken = new Map<string, string | null>();
let sending = false;

const behind = (): [string, string | null][] => [...wanted].filter(([id, t]) => !taken.has(id) || taken.get(id) !== t);
const frame = (): Promise<void> =>
  new Promise((done) => {
    const sub = update.on(() => {
      sub.off();
      done();
    });
  });

/** The lines the HUD has not taken yet sent, in order; again at the next frame while it is not there (10 s at most). */
async function send(): Promise<void> {
  if (sending) return;
  sending = true;
  try {
    for (let tries = 0; tries < 600 && behind().length; tries++) {
      const hud = (await (load(HUD_MOD) as Promise<HudLib | null>).catch(() => null)) ?? null;
      for (const [id, text] of behind()) {
        if (!hud) break;
        try {
          await hud.show(id, text);
          taken.set(id, text);
        } catch {
          break;
        }
      }
      if (behind().length) await frame();
    }
  } finally {
    sending = false;
  }
}

/** The line `id` on the HUD now: `text`, or none (null). Called every frame is fine: only a change is sent. */
export function hudLine(id: string, text: string | null): void {
  if (wanted.has(id) && wanted.get(id) === text) return;
  wanted.set(id, text);
  void send();
}
