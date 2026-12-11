// The credits: once the finale's flag is set (`when`: the campaign's ending) and they have not rolled yet, they roll over the
// game, page by page in the middle of the screen (a dark box: the page's heading, its lines under it), the game's HUD
// hidden and Link held still meanwhile; at their end the game is given back and their seen flag set: they roll once.
// The play leaving in the middle (the menu's title, a load) stops them unseen: they roll again the next time.
// Rolled from the debug page before that flag is set, they are a look at the pages: their seen flag is left, so
// the playthrough's own credits still roll after its ending. With no flags mod in the game no flag is ever set: they
// roll from the debug page only (said once).

import { state as gameState, update } from "longshot/game";
import { lang } from "longshot/i18n";
import { pad } from "longshot/input";
import * as log from "longshot/log";
import { Box, Text, hideGameHud, mount, styles } from "longshot/ui";
import { Column } from "longshot/ui/kit";
import type { Handle, Subscription } from "longshot";

import { flagsKept, flagsReady, getFlag, setFlag } from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";
import { type Finale, pageAt, said } from "../vendor/@longshot/campaign-lib@0.1.0/dist/finale/finale.js";

/** A page's styles, in the finale's colours (`credits.style`): made once, as the credits are started. */
const stylesOf = (finale: Finale) =>
  styles({
    page: {
      background: finale.credits.style.box,
      padding: { left: 48, right: 48, top: 28, bottom: 32 },
      borderRadius: 12,
    },
    title: { color: finale.credits.style.title, fontSize: "$text.title", textWrapMode: "noWrap" },
    line: { color: finale.credits.style.line, fontSize: "$text.large", textWrapMode: "noWrap" },
  });
type Styles = ReturnType<typeof stylesOf>;

function Page(props: { finale: Finale; index: number; s: Styles }) {
  const page = props.finale.credits.pages[props.index];
  const l = lang();
  const s = props.s;
  return (
    <Box style={s.page}>
      <Column gap={10} align="center">
        <Text style={s.title}>{said(page.title, l)}</Text>
        {page.lines.map((line, i) => (
          <Text key={String(i)} style={s.line}>
            {said(line, l)}
          </Text>
        ))}
      </Column>
    </Box>
  );
}

type Rolling = { t: number; page: number; shown: ReturnType<typeof mount>; hud: Handle | null; hold: Subscription };

/** The credits rolled now, whatever the flags (the debug page's Roll the credits): set by startCredits. */
let rollNow: (() => boolean) | null = null;

/** The debug page's Roll the credits: they roll now, in play, unless they are rolling; their seen flag is set at the
 *  end as after the ending, when the finale's flag is set (before it they are only shown). False outside play or while
 *  they roll. */
export function rollCredits(): boolean {
  return rollNow ? rollNow() : false;
}

/** A flag as the log names it: the campaign's by its id, the game's by its name. */
const named = (flag: string): string => flag.replace(/^:/, "");

export function startCredits(finale: Finale): void {
  // (each by its full name: `when` the campaign's `:id` or one of the game's, only read; `seen` the campaign's)
  const when = finale.when;
  const seen = finale.credits.seen;
  const s = stylesOf(finale);
  // (no flags mod: nothing keeps them seen, so they never roll by themselves, a game flag's `when` included: they
  //  would roll again at each map)
  const kept = flagsKept();
  if (!kept) log.info(`finale: no flags mod keeps ${named(when)}: the credits roll from the debug page only`);
  /** Seconds the finale's flag has been set with the credits not rolled, before they start. */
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
    // (seen once the playthrough's ending is reached: a roll from the debug page before it leaves the flag)
    if (!flagsReady() || getFlag(when) === 0)
      return log.info(`finale: the credits rolled (${named(when)} not set: ${named(seen)} left)`);
    log.info(
      setFlag(seen, 1)
        ? `finale: the credits rolled, ${named(seen)} set`
        : `finale: the credits rolled, ${named(seen)} not kept: they roll again`,
    );
  };

  const begin = () => {
    let hud: Rolling["hud"] = null;
    try {
      hud = hideGameHud();
    } catch (e) {
      log.warn(`finale: the game's HUD not hidden: ${String(e)}`);
    }
    const shown = mount(<Page finale={finale} index={0} s={s} />, {
      surface: "hud",
      region: "center",
      id: "credits",
      title: "Credits",
      hideWithGame: false,
    });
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
        r.shown.update(<Page finale={finale} index={i} s={s} />);
      }
      return;
    }
    if (!kept || g.mode !== "play" || g.loading || !flagsReady() || getFlag(when) === 0 || getFlag(seen) !== 0) {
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
