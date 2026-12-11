// Campaigns, a system mod (system/campaigns): with a campaign installed, the title screen's list gets an entry of its
// own under Options (game.titleMenu's setEntry): the story played, by its name ("Original Story" for the game's own). Pressed,
// it becomes a choice (`< Zerim's Campaign >`): left and right change the story, A switches to it (the chosen campaign
// on, the others off) and starts the game again, since what a campaign adds and the saves it plays in are fixed as the
// game starts; B, or the focus moving away, leaves it as it was. The same choice is a command of the Insert menu (for a
// start that skips the title). Only a campaign's own mods load beside Longshot's while it is played (the resolver's
// rule); the original story plays in the player's own saves with the player's mods.

import { command } from "longshot/mods";
import * as host from "longshot/mods-host";
import { state, titleMenu, update } from "longshot/game";
import settings from "longshot/settings";
import log from "longshot/log";
import { ASK_KEY, ORIGINAL, campaignsOf, labelOf, playedOf, press, switchesFor } from "./view.ts";
import type { Campaign, EntryState, Story } from "./view.ts";

const ORIGINAL_STORY: Story = { id: ORIGINAL, title: "Original Story" };

function why(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

function readOnlyNow(): string | null {
  const s = host.state();
  return s.channel ? null : (s.why ?? "the game cannot change its mods now");
}

/** The frames a restart asked for has to come in before the story played is shown again (10 s at 60 fps). */
const RESTART_WAIT = 600;

/** Switches to `to` and restarts: true once the restart is asked for, false when nothing is to change. Each step's
 *  answer is checked: one that is not true is an error, with what it was. */
function choose(campaigns: readonly Campaign[], to: string): Promise<boolean> {
  const switches = switchesFor(campaigns, to);
  if (switches.length === 0)
    return Promise.resolve(false);
  log.info(`campaigns: ${to === ORIGINAL ? "the original story" : to} chosen: the game starts again`);
  return host.setMods(switches)
    .then((ok) => {
      if (ok !== true)
        throw new Error("the loader did not take the switches");
      return host.restartToApply();
    })
    .then((asked) => {
      if (asked !== true)
        throw new Error("the restart was not asked for");
      return true;
    });
}

/** `then` once `frames` frames have gone by. */
function after(frames: number, then: () => void): void {
  let left = frames;
  const sub = update.on(() => {
    if (--left > 0)
      return;
    sub.off();
    then();
  });
}

/** The title list's entry for `campaigns` (at least one). */
function entry(campaigns: readonly Campaign[]): void {
  const stories: Story[] = [ORIGINAL_STORY, ...campaigns.map((c) => ({ id: c.id, title: c.title }))];
  const played = Math.max(0, stories.findIndex((s) => s.id === playedOf(campaigns)));
  let now: EntryState = { shown: played, choosing: false };
  let switching = false;
  const show = (): void => {
    if (!titleMenu.setEntry(labelOf(stories, now)))
      log.warn("campaigns: another mod's entry holds the title list's place: no story entry");
  };
  const set = (next: EntryState): void => {
    if (next.choosing !== now.choosing)
      titleMenu.setCapture(next.choosing);
    now = next;
    show();
  };
  titleMenu.entryFocusChanged.on((e) => {
    // (the focus gone while choosing: the choice left as it was)
    if (!e.focused && now.choosing && !switching)
      set({ shown: played, choosing: false });
  });
  titleMenu.entryPressed.on((e) => {
    if (switching)
      return;
    const r = press(stories, played, now, e.button);
    set(r.state);
    if (r.apply === undefined)
      return;
    const readOnly = readOnlyNow();
    if (readOnly !== null) {
      log.warn(`campaigns: the story cannot be changed now: ${readOnly}`);
      set({ shown: played, choosing: false });
      return;
    }
    switching = true;
    choose(campaigns, stories[r.apply].id)
      .then((restarting) => {
        if (!restarting) {
          switching = false;
          return;
        }
        // (a restart that does not come: the entry back on the story played, so it is not stuck)
        after(RESTART_WAIT, () => {
          log.warn(`campaigns: the restart did not come in ${RESTART_WAIT} frames: the story played is shown again`);
          switching = false;
          set({ shown: played, choosing: false });
        });
      })
      .catch((err: unknown) => {
        log.warn(`campaigns: the switch failed: ${why(err)}`);
        switching = false;
        set({ shown: played, choosing: false });
      });
  });
  show();
  log.info(`campaigns: ${campaigns.length} campaign(s) installed: the story entry is in the title list`);
}

/** The played campaign's own title screen: its logo, video and music. A choice restarts the game, so it is the played
 *  one's, entry or none. */
function look(campaigns: readonly Campaign[]): void {
  const playing = campaigns.find((c) => c.id === playedOf(campaigns));
  if (!playing?.titleScreen)
    return;
  if (titleMenu.showCampaign(playing.id))
    log.info(`campaigns: ${playing.title}'s title screen in place of the game's`);
  else
    log.info(`campaigns: ${playing.title}'s title screen cannot be shown in this start (the title screen is another mod's)`);
}

/** The Insert menu's command for `campaigns` (at least one). */
function commandFor(campaigns: readonly Campaign[]): void {
  const stories: Story[] = [ORIGINAL_STORY, ...campaigns];
  const current = stories.find((s) => s.id === playedOf(campaigns))?.title ?? ORIGINAL_STORY.title;
  command(
    {
      id: "story",
      label: "Choose your story",
      help: "Play the original story or a campaign. Changing the story restarts the game; each story keeps its own saves.",
      args: [{ name: "story", label: "Story", type: "choice", options: stories.map((s) => s.title), default: current }],
    },
    (args) => {
      const picked = typeof args.story === "string" ? stories.find((s) => s.title === args.story) : undefined;
      const readOnly = readOnlyNow();
      if (readOnly !== null)
        log.warn(`campaigns: the story cannot be changed now: ${readOnly}`);
      else if (picked)
        choose(campaigns, picked.id).catch((e: unknown) => log.warn(`campaigns: the switch failed: ${why(e)}`));
    },
  );
}

// The tab is the loader's, built as it is read: at the mod's start it can still be empty. So the campaigns are read at
// the title, once the tab lists any mod (Longshot's own are always in it), and at most TRIES frames. The tab, the
// played campaign's title screen and the story entry are each a frame's work of their own: the tab and the title
// screen's files are milliseconds each, and a built-in mod's frame has 5 ms of CPU.
const TRIES = 600;
let tries = 0;
let steps: (() => void)[] = [];
const watch = update.on(() => {
  const next = steps.shift();
  if (next) {
    next();
    if (steps.length === 0)
      watch.off();
    return;
  }
  const s = state();
  if (s.mode !== "title" || s.loading)
    return;
  const tab = host.tab();
  if (tab.mods.length === 0 && ++tries < TRIES)
    return;
  const campaigns = campaignsOf(tab);
  if (campaigns.length === 0) {
    watch.off();
    log.info("campaigns: none installed: only the original story");
    return;
  }
  steps = [
    () => commandFor(campaigns),
    () => look(campaigns),
    () => {
      if (settings.get(ASK_KEY) !== false)
        entry(campaigns);
      else
        log.info(`campaigns: ${campaigns.length} campaign(s) installed: no story entry (its setting is off)`);
    },
  ];
});
