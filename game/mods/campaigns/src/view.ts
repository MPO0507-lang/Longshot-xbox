// The story entry's data, apart from the game (and so tested alone): which of the list's mods are campaigns, the one
// played, the switches a choice asks of the loader, and the entry's own steps (its text, a press's effect). A campaign is a mod whose mod.toml has `[campaign]`
// (docs/modding/campaigns.md); the loader plays the first one on in the list, and while it is played only its own mods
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
    out.push({ id: m.id, title: c.title, description: c.description, on: m.enabled, titleScreen: own });
  }
  return out;
}

/** The campaign the list plays (the first on), or ORIGINAL. */
export function playedOf(campaigns: readonly Campaign[]): string {
  return campaigns.find((c) => c.on)?.id ?? ORIGINAL;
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

/** The entry's text: the story's title, between arrows while a choice is being made. */
export function labelOf(stories: readonly Story[], s: EntryState): string {
  const title = stories[s.shown]?.title ?? "";
  return s.choosing ? `< ${title} >` : title;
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
    // (the story already played: the choice ends, nothing to switch)
    return s.shown === played ? { state: { shown: played, choosing: false } } : { state: { shown: s.shown, choosing: false }, apply: s.shown };
  }
  if (!s.choosing) return { state: s };
  if (button === "b") return { state: { shown: played, choosing: false } };
  if (button === "left") return { state: { shown: (s.shown + n - 1) % n, choosing: true } };
  if (button === "right") return { state: { shown: (s.shown + 1) % n, choosing: true } };
  return { state: s };
}
