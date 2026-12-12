// A submod of the campaign in a test: anchored at the campaign's data folder, so the campaign plays beside it
// (game.addMod of the campaign's folder, two up), with the campaign's other submods (as the game runs them, each with
// what its manifest asks). The tested submod's content is `game.content`, its debug page `game.ui`'s. The same file
// in each submod's test/ (a mod's tests import nothing outside its folder).

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

/** The campaign's submods: id, folder (from a submod's own). */
const SUBMODS: readonly (readonly [string, string])[] = [
  ["system/campaign-battles", "../campaign-battles"],
  ["system/campaign-flags", "../campaign-flags"],
  ["system/campaign-dialogs", "../campaign-dialogs"],
  ["system/campaign-finale", "../campaign-finale"],
  ["system/campaign-hud", "../campaign-hud"],
  ["system/campaign-items", "../campaign-items"],
  ["system/campaign-quests", "../campaign-quests"],
  ["system/campaign-maps", "../campaign-maps"],
  ["system/campaign-minigames", "../campaign-minigames"],
  ["system/campaign-npcs", "../campaign-npcs"],
  ["system/campaign-pickups", "../campaign-pickups"],
  ["system/campaign-quest-log", "../campaign-quest-log"],
  ["system/campaign-scenes", "../campaign-scenes"],
  ["system/campaign-shops", "../campaign-shops"],
  ["system/campaign-start", "../campaign-start"],
];

export const FLAGS = "system/campaign-flags";

/** The campaign and its other submods beside the tested one. Played alone (the mod's folder out of the campaign,
 *  as installed on its own), they are not there: the test is skipped, saying so. Alone, the mod's alone and
 *  fixture tests run instead. */
export function withCampaign(game: FakeGame): AddedFakeMod {
  try {
    for (const [id, dir] of SUBMODS) if (id !== game.manifest.id && !game.mod(id)) game.addMod(dir);
    return game.addMod("../..");
  } catch (e) {
    if (/No such file|no mod\.toml/.test(String(e)))
      game.skip("needs Flame of Hope beside it: run inside the campaign");
    throw e;
  }
}

/** Each test with the campaign beside the tested submod, as the game plays it: in the fake game only (`fake: true`,
 *  testing.md), as the campaign is added with `game.addMod`, which the real game refuses (FakeOnlyError). */
export function inCampaign<T extends Tests>(tests: T): T {
  type Run = (g: FakeGame, a: unknown) => unknown;
  const out: { [name: string]: unknown } = {};
  for (const [name, t] of Object.entries(tests)) {
    const opts = typeof t === "function" ? { run: t as Run } : (t as { run: Run });
    out[name] = {
      ...opts,
      fake: true,
      run: (game: FakeGame, assert: unknown) => {
        withCampaign(game);
        return opts.run(game, assert);
      },
    };
  }
  return out as T;
}

/** The tested submod's entry done starting: its "<system>: started" line said, within 2 s. */
export async function started(game: FakeGame): Promise<void> {
  for (let n = 0; n < 120 && !game.logs.some((l) => / started$/.test(l.text)); n++) await game.frames(1);
}

/** The debug page drawn whole (it renders over a few frames). */
export async function drawn(game: FakeGame): Promise<void> {
  for (let n = 0; n < 120 && game.ui.pending; n++) await game.frames(1);
}

/** The tested submod's debug page open and drawn (its content renders once it is open): its own, by its id (the
 *  campaign's other submods have theirs). */
export async function ownPage(game: FakeGame): Promise<void> {
  await started(game);
  if (!game.ui.debugPage(game.manifest.id)?.open) {
    game.ui.openDebug(game.manifest.id);
    await game.frames(2);
  }
  await drawn(game);
}

/** The playthrough's campaign flags, as the flags submod keeps them (by id, no ":"). */
export function storedFlags(game: FakeGame, slot?: number): { [id: string]: number } {
  return ((game.mod(FLAGS) as AddedFakeMod | null)?.storedData("save", slot)?.flags ?? {}) as { [id: string]: number };
}

export const CAMPAIGN = "magicbean/flame-of-hope";

/** The campaign's own debug page open on one of its tabs (its Flags: a campaign flag set or cleared there), drawn. */
export async function campaignTab(game: FakeGame, title: string): Promise<void> {
  const root = game.mod(CAMPAIGN) as AddedFakeMod | null;
  for (let n = 0; n < 240 && !root?.logs.some((l) => l.text === "campaign: every system started"); n++)
    await game.frames(1);
  if (!game.ui.debugPage(CAMPAIGN)?.open) {
    game.ui.openDebug(CAMPAIGN);
    await game.frames(2);
  }
  for (let n = 0; n < 30 && game.ui.findAll({ kind: "Tabs" }).length === 0; n++) await game.frames(1);
  const tabs = game.ui.findAll({ kind: "Tabs" });
  if (tabs.length !== 1) throw new Error(`the campaign's debug page has ${tabs.length} tabs`);
  const k = (tabs[0].props?.options as string[] | undefined)?.indexOf(title) ?? -1;
  if (k < 0) throw new Error(`no tab ${title} on the campaign's debug page`);
  game.ui.change(tabs[0], k);
  await game.frames(2);
  await drawn(game);
}
