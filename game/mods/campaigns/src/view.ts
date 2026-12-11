// The story entry's data, apart from the game (and so tested alone): which of the list's mods are campaigns, the one
// played, the switches a choice asks of the loader, and the entry's own steps (its text, a press's effect). A campaign is a mod whose mod.toml has `[campaign]`
// (docs/modding/campaigns.md); the loader plays the first one on in the list that can load, and while it is played only its own mods
// load (the resolver's reason "campaign"). Longshot's own system mods are never switched here.

import type { ModsHostTab } from "longshot/mods-host";

/** The game's own story: no campaign on. */
export const ORIGINAL = "";
export const ASK_KEY = "ask_at_title";

/** A campaign of the list, as the menu offers it. */
export interface Campaign {
  readonly id: string;
  readonly title: string;
  readonly description: string;
  /** Its switch now. */
  readonly on: boolean;
  /** It loaded in this start (its page's status is not `off`, `notLoaded` or `cannot`): on and loaded, it is played. */
  readonly loaded: boolean;
  /** It declares a title screen of its own (`[campaign.titleScreen]`: a logo, a video or music). */
  readonly titleScreen: boolean;
}

/** A switch the loader is asked to make. */
export interface Switch {
  readonly id: string;
  readonly on: boolean;
}

/** The campaigns of the list, in its order. */
export function campaignsOf(tab: ModsHostTab): Campaign[] {
  const out: Campaign[] = [];
  for (const m of tab.mods) {
    const c = m.page?.campaign;
    if (!c) continue;
    const t = c.titleScreen;
    const own = !!t && (t.logo !== null || t.video !== null || t.music !== null);
    const status = m.page?.status;
    const loaded = status !== "off" && status !== "notLoaded" && status !== "cannot";
    out.push({ id: m.id, title: c.title, description: c.description, on: m.enabled, loaded, titleScreen: own });
  }
  return out;
}

/** The campaign this start plays, or ORIGINAL: the first on that loaded. One switched on that cannot load (a dependency
 *  of its missing) is not played: the loader plays the next one on, else the original story. */
export function playedOf(campaigns: readonly Campaign[]): string {
  return campaigns.find((c) => c.on && c.loaded)?.id ?? ORIGINAL;
}

/**
 * The switches that play `chosen` (a campaign's id, or ORIGINAL), changed ones only: it on, every other campaign off.
 * The player's own mods are never switched: while a campaign is played the loader holds them, and with ORIGINAL they
 * load again as the list has them.
 */
export function switchesFor(campaigns: readonly Campaign[], chosen: string): Switch[] {
  return campaigns.filter((c) => c.on !== (c.id === chosen)).map((c) => ({ id: c.id, on: c.id === chosen }));
}

/** A story the entry offers: the original first, then each campaign. */
export interface Story {
  readonly id: string;
  readonly title: string;
}

/** The entry: the story it shows (an index of the stories) and whether a choice is being made (left and right). */
export interface EntryState {
  readonly shown: number;
  readonly choosing: boolean;
}

/** The most characters the title list's entry shows (game.titleMenu's setEntry). */
export const LABEL_MAX = 60;

/** `title` in at most `max` characters: a control character a space, a longer title cut with `…`. */
function fit(title: string, max: number): string {
  const chars = [...title.replace(/[\u0000-\u001f\u007f-\u009f]/g, " ")];
  return chars.length <= max ? chars.join("") : `${chars.slice(0, max - 1).join("")}…`;
}

/** The entry's text: the story's title, between arrows while a choice is being made, in the entry's 60 characters (a
 *  campaign's title is up to 64 bytes). */
export function labelOf(stories: readonly Story[], s: EntryState): string {
  const title = stories[s.shown]?.title ?? "";
  return s.choosing ? `< ${fit(title, LABEL_MAX - 4)} >` : fit(title, LABEL_MAX);
}

/** What a press on the entry makes of it, and the story to switch to when one is chosen (`apply`). */
export function press(
  stories: readonly Story[],
  played: number,
  s: EntryState,
  button: "a" | "b" | "left" | "right" | "up" | "down",
): { state: EntryState; apply?: number } {
  const n = stories.length;
  if (button === "a") {
    if (!s.choosing) return { state: { shown: s.shown, choosing: true } };
    // (the story played chosen too: its switches are made as the list is now, which undoes a switch made in the Mods
    // tab since the start; choose() asks no restart for it and changes nothing when nothing is to change)
    return { state: { shown: s.shown, choosing: false }, apply: s.shown };
  }
  if (!s.choosing) return { state: s };
  if (button === "b") return { state: { shown: played, choosing: false } };
  if (button === "left") return { state: { shown: (s.shown + n - 1) % n, choosing: true } };
  if (button === "right") return { state: { shown: (s.shown + 1) % n, choosing: true } };
  return { state: s };
}
