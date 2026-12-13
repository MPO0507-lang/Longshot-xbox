// Achievements, a system mod: 57 milestones of the game (list.ts, in the RetroAchievements set's order, in Longshot's
// own words and icons), each unlocked once on this PC, with a pop-up as one is earned and a page in the Mods tab
// that lists them all. TypeScript, through the public API alone: the items Link holds and the game's flags
// (state.read, items.read), the mod's own storage (storage), a HUD root (ui.hud) and its page (ui.settings).
//
// When: once a second while the game is in play, and at the next frame after an item reaches Link's pouch (each
// check reads only the rows still locked). A save loaded counts at once: what it already holds unlocks at its first
// frame in play, so old adventures and imported saves count too.
// Kept: storage.global's "unlocked", { <id>: <UTC time> }, for every save and mod list on this PC (an achievement
// earned in any slot stays earned, as on consoles). An id this build does not know is kept, so going back a version
// loses nothing.
// Debug tools: once the Cheats mod's Enable cheats (system/cheats:debug_tools) has been on in a run, nothing unlocks
// for the rest of it, and the page says why.

import { has } from "longshot";
import game, { update } from "longshot/game";
import { granted, held } from "longshot/items";
import log from "longshot/log";
import player from "longshot/player";
import settings, { readChanged } from "longshot/settings";
import storage from "longshot/storage";
import { every } from "longshot/time";
import { mount } from "longshot/ui";
import type { Mounted } from "longshot/ui";
import { ACHIEVEMENTS } from "./list.ts";
import type { Achievement } from "./list.ts";
import { Page, Toast } from "./page.tsx";
import { flagNames, newlyMet } from "./track.ts";
import type { Reader } from "./track.ts";

/** The Cheats mod's Enable cheats row, read only (null while that mod does not run). */
const TOOLS = "system/cheats:debug_tools";
/** The storage key of the unlocks. */
const KEY = "unlocked";
/** Seconds a pop-up shows. */
const TOAST_S = 5;
/** More than this many at once show as one "N achievements unlocked". */
const TOAST_ROWS = 3;

/** The unlocks: id to the UTC time it was earned (ids this build does not know included). */
function loadUnlocked(): Record<string, string> {
  const v = storage.global.get(KEY);
  if (v === null || typeof v !== "object" || Array.isArray(v))
    return {};
  const out: Record<string, string> = {};
  for (const [id, at] of Object.entries(v as Record<string, unknown>))
    if (typeof at === "string")
      out[id] = at;
  return out;
}

let unlocked = loadUnlocked();
let paused = false;          // (a debug tool was on in this run)
let due = true;              // (a check at the next frame in play)
const arrived = new Set<string>();   // ("<item> <reason>" of each item granted in this run, for the `got` rows)
let toast: Mounted | null = null;

/** The game's reads, with the flags this build does not know read as null (and said once). Only a flag found is
 *  remembered: one not found is asked for again, so an answer that came too early locks no row for the run. */
const flagKnown = new Set<string>();
const flagMissed = new Set<string>();

function knows(name: string): boolean {
  if (flagKnown.has(name))
    return true;
  if (has("game.flags.has") && game.flags.has(name)) {
    flagKnown.add(name);
    return true;
  }
  if (!flagMissed.has(name)) {
    flagMissed.add(name);
    log.warn(`achievements: no flag ${name} in this game build; the rows that read it stay locked`);
  }
  return false;
}

const reader: Reader = {
  held: (item) => held(item),
  got: (items, reason) => items.some((item) => arrived.has(`${item} ${reason}`)),
  flag: (name) => knows(name) ? game.flags.get(name) : null,
  step: (name) => knows(name) ? game.flags.enumValue(name) : null,
  maxLife: () => player.state()?.maxLife ?? null,
};

/** Whether the debug tools are on now (and so for the rest of the run). */
function toolsOn(): boolean {
  if (!paused && settings.get(TOOLS as never) === true) {
    paused = true;
    log.info("achievements: Enable cheats is on, so none unlock until the game starts again");
    page.update(<Page unlocked={unlocked} paused />);
  }
  return paused;
}

function showToast(earned: Achievement[]) {
  if (settings.get("achievement_alerts") !== true)
    return;
  toast?.unmount();
  toast = mount(<Toast earned={earned} rows={TOAST_ROWS} />,
    { surface: "hud", id: "toast", title: "Achievement unlocked", region: "top-right", margin: 32, for: TOAST_S });
}

/** Look at the rows still locked, and unlock the ones met. */
function check() {
  due = false;
  if (toolsOn())
    return;
  const earned = newlyMet(reader, new Set(Object.keys(unlocked)));
  if (!earned.length)
    return;
  const at = new Date().toISOString().replace(/\.\d+Z$/, "Z");
  unlocked = { ...unlocked };
  for (const a of earned) {
    unlocked[a.id] = at;
    log.info(`achievements: unlocked ${a.id} (${a.title})`);
  }
  storage.global.set(KEY, unlocked);
  page.update(<Page unlocked={unlocked} paused={paused} />);
  showToast(earned);
}

const page = mount(<Page unlocked={unlocked} paused={paused} />, { surface: "settings" });

const known = ACHIEVEMENTS.filter((a) => unlocked[a.id] !== undefined).length;
log.info(`achievements: ${known} of ${ACHIEVEMENTS.length} unlocked`);

let wasPlaying = false;
update.on(() => {
  const playing = game.state().mode === "play";
  if (playing && (due || !wasPlaying))
    check();
  wasPlaying = playing;
});
every(1, () => {
  due = true;
});
granted.on((e) => {
  arrived.add(`${e.item} ${e.reason}`);
  due = true;
});
readChanged.on(({ mod, id }) => {
  if (`${mod}:${id}` === TOOLS)
    toolsOn();
});

/** For the tests: the flags the list reads, and the unlocks so far. */
export const flags = flagNames;
export const state = () => ({ unlocked: { ...unlocked }, paused });
