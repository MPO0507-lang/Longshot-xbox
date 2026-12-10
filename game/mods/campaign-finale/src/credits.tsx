// The credits: once the Flame Altar is kindled (its scene's seen flag) and they have not rolled yet, they roll over the
// game, page by page in the middle of the screen (a dark box: the page's heading, its lines under it), the game's HUD
// hidden and Link held still meanwhile; at their end the game is given back and their seen flag set: they roll once.
// The play leaving in the middle (the menu's title, a load) stops them unseen: they roll again the next time.
// Rolled from the debug page before the altar is kindled, they are a look at the pages: their seen flag is left, so
// the playthrough's own credits still roll after its kindling.

import { state as gameState, update } from "longshot/game";
import { lang } from "longshot/i18n";
import { pad } from "longshot/input";
import * as log from "longshot/log";
import { Box, Text, hideGameHud, mount, styles } from "longshot/ui";
import { Column } from "longshot/ui/kit";
import type { Handle, Subscription } from "longshot";

import { flagsReady, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { type Finale, pageAt, said } from "../vendor/@longshot/campaign-lib@0.1.0/dist/finale/finale.js";

const s = styles({
  page: { background: "#000000c8", padding: { left: 48, right: 48, top: 28, bottom: 32 }, borderRadius: 12 },
  title: { color: "#ffb347", fontSize: "$text.title", textWrapMode: "noWrap" },
  line: { color: "#ffffff", fontSize: "$text.large", textWrapMode: "noWrap" },
});

function Page(props: { finale: Finale; index: number }) {
  const page = props.finale.credits.pages[props.index];
  const l = lang();
  return (
    <Box style={s.page}>
      <Column gap={10} align="center">
        <Text style={s.title}>{said(page.title, l)}</Text>
        {page.lines.map((line, i) => (
          <Text key={String(i)} style={s.line}>{said(line, l)}</Text>
        ))}
      </Column>
    </Box>
  );
}

type Rolling = { t: number; page: number; shown: ReturnType<typeof mount>; hud: Handle | null; hold: Subscription };

/** The credits rolled now, whatever the flags (the debug page's Roll the credits): set by startCredits. */
let rollNow: (() => boolean) | null = null;

/** The debug page's Roll the credits: they roll now, in play, unless they are rolling; their seen flag is set at the
 *  end as after a kindling, when the altar is kindled (before it they are only shown). False outside play or while
 *  they roll. */
export function rollCredits(): boolean {
  return rollNow ? rollNow() : false;
}

export function startCredits(finale: Finale): void {
  const kindled = `:${finale.altar.kindled}`;
  const seen = `:${finale.credits.seen}`;
  /** Seconds the altar has been kindled with the credits not rolled, before they start. */
  let waited = 0;
  let rolling: Rolling | null = null;

  const stop = (done: boolean) => {
    const r = rolling;
    if (!r) return;
    rolling = null;
    r.shown.unmount();
    r.hud?.release();
    r.hold.off();
    if (!done) return log.info("finale: the credits stopped before their end: they roll again");
    // (seen once the playthrough's altar is kindled: a roll from the debug page before it leaves the flag)
    if (!flagsReady() || getFlag(kindled) !== 1) return log.info(`finale: the credits rolled (the altar not kindled: ${finale.credits.seen} left)`);
    log.info(setFlag(seen, 1) ? `finale: the credits rolled, ${finale.credits.seen} set` : `finale: the credits rolled, ${finale.credits.seen} not kept: they roll again`);
  };

  const begin = () => {
    let hud: Rolling["hud"] = null;
    try {
      hud = hideGameHud();
    } catch (e) {
      log.warn(`finale: the game's HUD not hidden: ${String(e)}`);
    }
    const shown = mount(<Page finale={finale} index={0} />, { surface: "hud", region: "center", id: "credits", title: "Credits", hideWithGame: false });
    rolling = { t: 0, page: 0, shown, hud, hold: pad.intercept((d) => d.cancel()) };
    log.info(`finale: the credits roll (${finale.credits.pages.length} pages)`);
  };

  rollNow = () => {
    const g = gameState();
    if (rolling || g.mode !== "play" || g.loading) return false;
    begin();
    return true;
  };

  update.on((e) => {
    const g = gameState();
    if (rolling) {
      if (g.mode !== "play" || g.loading) return stop(false);
      const r = rolling;
      r.t += e.dt;
      const i = pageAt(finale, r.t);
      if (i === null) return stop(true);
      if (i !== r.page) {
        r.page = i;
        r.shown.update(<Page finale={finale} index={i} />);
      }
      return;
    }
    if (g.mode !== "play" || g.loading || !flagsReady() || getFlag(kindled) !== 1 || getFlag(seen) === 1) {
      waited = 0;
      return;
    }
    waited += e.dt;
    if (waited >= finale.credits.after) {
      waited = 0;
      begin();
    }
  });
}
