// Campaigns, a system mod (system/campaigns): with a campaign installed, the title screen's list gets an entry of its
// own under Options (game.titleMenu's setEntry): the story played, by its name ("Original Story" for the game's own).
// Pressed, it becomes a choice (`< Hero's Journey >`): left and right change the story, A switches to it (the chosen
// campaign on, the others off) and starts the game again, since what a campaign adds and the saves it plays in are fixed
// as the game starts; B, or the focus moving away, leaves it as it was. The same choice is a command of the Insert menu
// (for a start that skips the title). Only a campaign's own mods load beside Longshot's while it is played (the
// resolver's rule); the original story plays in the player's own saves with the player's mods.

import { command } from "longshot/mods";
import * as host from "longshot/mods-host";
import { titleMenu, update } from "longshot/game";
import settings, { changed } from "longshot/settings";
import log from "longshot/log";
import { t, tGame } from "longshot/i18n";
import { ASK_KEY, ORIGINAL, campaignsOf, labelOf, playedOf, press, switchesFor } from "./view.ts";
import type { Campaign, EntryState, Story } from "./view.ts";

// (the entry sits among the game's own rows, drawn with its font: the game's language, which changes only with a
// restart; the command is the Insert menu's, in the menu's language)
const ORIGINAL_STORY: Story = { id: ORIGINAL, title: tGame("Original Story") };

function why(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

function readOnlyNow(): string | null {
  const s = host.state();
  return s.channel ? null : (s.why ?? "the game cannot change its mods now");
}

// ---- what the list holds: read at the start, then again whenever the Mods tab's data moves on ----

/** The story this start plays: the list's at the first read. A switch made later in the Mods tab plays from the next
 *  start, so the entry keeps showing this one. null until the tab is read. */
let played: string | null = null;
/** The campaigns of the list now, with their switches now. */
let campaigns: Campaign[] = [];
/** The entry's stories: the original first, then each campaign. */
let stories: Story[] = [];

function playedAt(): number {
  return Math.max(0, stories.findIndex((s) => s.id === played));
}

/** The frames a restart asked for has to come in before the story played is shown again (10 s at 60 fps). */
const RESTART_WAIT = 600;

/** Plays `to` from the next start: the list's switches made to play it, as they are now (a switch the player made in
 *  the Mods tab since the start kept or undone as `to` needs), then a restart when `to` is not the story this start
 *  plays. True once the restart is asked for, false when there is none to ask for. Each step's answer is checked: one
 *  that is not true is an error. */
function choose(to: string): Promise<boolean> {
  const switches = switchesFor(campaigns, to);
  const restart = to !== played;
  if (switches.length === 0 && !restart)
    return Promise.resolve(false);
  const name = to === ORIGINAL ? "the original story" : to;
  const set = switches.length === 0 ? Promise.resolve(true) : host.setMods(switches);
  return set.then((ok) => {
    if (ok !== true)
      throw new Error("the loader did not take the switches");
    if (!restart) {
      log.info(`campaigns: ${name} chosen: the story this start plays, the Mods tab's switches since undone`);
      return false;
    }
    log.info(`campaigns: ${name} chosen: the game starts again`);
    return host.restartToApply().then((asked) => {
      if (asked !== true)
        throw new Error("the restart was not asked for");
      return true;
    });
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

// ---- the entry in the title list ----

let now: EntryState = { shown: 0, choosing: false };
/** A choice is being applied: the game is about to start again. */
let switching = false;
let entryShown = false;
let warned = false;

function wanted(): boolean {
  return campaigns.length > 0 && settings.get(ASK_KEY) !== false;
}

/** The entry as `now` and the setting have it: set, changed or removed. */
function show(): void {
  if (!wanted()) {
    if (entryShown) {
      titleMenu.removeEntry();
      log.info("campaigns: no story entry (its setting is off)");
    }
    entryShown = false;
    return;
  }
  if (!titleMenu.setEntry(labelOf(stories, now))) {
    if (!warned)
      log.warn("campaigns: another mod holds the title screen: no story entry");
    warned = true;
    entryShown = false;
    return;
  }
  if (!entryShown)
    log.info(`campaigns: ${campaigns.length} campaign(s) installed: the story entry is in the title list`);
  entryShown = true;
}

function set(next: EntryState): void {
  if (next.choosing !== now.choosing)
    titleMenu.setCapture(next.choosing);
  now = next;
  show();
}

/** Back to the story played, no choice under way. */
function reset(): void {
  set({ shown: playedAt(), choosing: false });
}

titleMenu.entryFocusChanged.on((e) => {
  // (the focus gone while choosing: the choice left as it was)
  if (!e.focused && now.choosing && !switching)
    reset();
});

titleMenu.entryPressed.on((e) => {
  if (switching || !entryShown)
    return;
  const r = press(stories, playedAt(), now, e.button);
  set(r.state);
  if (r.apply === undefined)
    return;
  const readOnly = readOnlyNow();
  if (readOnly !== null) {
    log.warn(`campaigns: the story cannot be changed now: ${readOnly}`);
    reset();
    return;
  }
  switching = true;
  choose(stories[r.apply].id)
    .then((restarting) => {
      if (!restarting) {
        switching = false;
        reset();
        return;
      }
      // (a restart that does not come: the entry back on the story played, so it is not stuck)
      after(RESTART_WAIT, () => {
        log.warn(`campaigns: the restart did not come in ${RESTART_WAIT} frames: the story played is shown again`);
        switching = false;
        reset();
      });
    })
    .catch((err: unknown) => {
      log.warn(`campaigns: the switch failed: ${why(err)}`);
      switching = false;
      reset();
    });
});

// (the setting followed at once: off, the entry is gone; on again, it is back on the story played)
changed.on(ASK_KEY, () => {
  if (!switching)
    now = { shown: playedAt(), choosing: false };
  show();
});

// ---- the played campaign's own title screen, and the Insert menu's command ----

/** The played campaign's own title screen: its logo, video and music. A choice restarts the game, so it is the played
 *  one's, entry or none. */
function look(): void {
  const playing = campaigns.find((c) => c.id === played);
  if (!playing?.titleScreen)
    return;
  if (titleMenu.showCampaign(playing.id))
    log.info(`campaigns: ${playing.title}'s title screen in place of the game's`);
  else
    log.info(`campaigns: ${playing.title}'s title screen cannot be shown in this start (the title screen is another mod's)`);
}

/** The Insert menu's command: the stories as they are at the start (a campaign installed later comes with a restart). */
function commandNow(): void {
  const all: Story[] = [ORIGINAL_STORY, ...campaigns.map((c) => ({ id: c.id, title: c.title }))];
  const options = all.map((s) => s.title);
  command(
    {
      id: "story",
      label: t("Choose your story"),
      help: t("Play the original story or a campaign. Changing the story restarts the game; each story keeps its own saves."),
      args: [{ name: "story", label: t("Story"), type: "choice", options, default: options[Math.max(0, playedAt())] }],
    },
    (args) => {
      const at = typeof args.story === "string" ? options.indexOf(args.story) : -1;
      const readOnly = readOnlyNow();
      if (readOnly !== null)
        log.warn(`campaigns: the story cannot be changed now: ${readOnly}`);
      else if (at >= 0)
        choose(all[at].id).catch((e: unknown) => log.warn(`campaigns: the switch failed: ${why(e)}`));
    },
  );
  log.info("campaigns: the Insert menu's Choose your story is there");
}

// ---- reading the list ----

// The tab is the loader's, published once its mods have started: this mod's start can come before it, so the first
// read is tried each frame, in any mode (a start that skips the title too), until the tab lists any mod (Longshot's own
// are always in it), at most TRIES frames. After it, the tab is read again on the Mods tab's stateChanged and
// profileChanged, never polled. The command, the title screen and the entry are each a frame's work of their own: the
// tab and the title screen's files are milliseconds each, and a built-in mod's frame has 5 ms of CPU.
const TRIES = 600;
const steps: (() => void)[] = [];
let stepping: { off(): void } | null = null;
let commanded = false;
let looked = false;

function later(step: () => void): void {
  steps.push(step);
  stepping ??= update.on(() => {
    steps.shift()?.();
    if (steps.length === 0) {
      stepping?.off();
      stepping = null;
    }
  });
}

/** The tab read: false while it lists no mod yet. */
function read(): boolean {
  const tab = host.tab();
  if (tab.mods.length === 0)
    return false;
  campaigns = campaignsOf(tab);
  const first = played === null;
  if (first)
    played = playedOf(campaigns);
  stories = [ORIGINAL_STORY, ...campaigns.map((c) => ({ id: c.id, title: c.title }))];
  if (campaigns.length === 0) {
    if (first)
      log.info("campaigns: none installed: only the original story");
    later(show);
    return true;
  }
  if (!commanded) {
    commanded = true;
    later(commandNow);
  }
  if (!looked) {
    looked = true;
    later(look);
  }
  later(() => {
    if (!switching && (!now.choosing || now.shown >= stories.length))
      now = { shown: playedAt(), choosing: false };
    show();
  });
  return true;
}

let tries = 0;
const watch = update.on(() => {
  if (read() || ++tries >= TRIES) {
    watch.off();
    if (played === null)
      log.warn(`campaigns: the Mods tab listed no mod in ${TRIES} frames: no story entry`);
  }
});
const again = () => {
  if (played !== null)
    read();
};
host.stateChanged.on(again);
host.profileChanged.on(again);
