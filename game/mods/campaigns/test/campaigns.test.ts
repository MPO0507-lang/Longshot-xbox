// Campaigns' tests on the fake game (Longshot.exe mod test game/mods/campaigns): the story entry in the title screen's
// list (game.titleMenu) with the campaigns of a tab the test gives (game.modsTab.put), a choice made on it with the pad
// (game.input.setPad), the switches it asks of the loader and the restart after them (game.modsTab.edits), and the view's
// steps. The mods are made up. That only a campaign's own mods load while it is played is the resolver's.

import type { FakeGame, Tests } from "longshot/testing";
import { ORIGINAL, campaignsOf, labelOf, playedOf, press as step, switchesFor } from "../src/view.ts";

const SYSTEM = { id: "system/menu", name: "Menu", system: true, required: true };
const HUD = { id: "local/heart-log", name: "Heart Log" };
const journey = (on: boolean) => ({
  id: "mooki/journey",
  name: "Hero's Journey",
  enabled: on,
  page: { campaign: { title: "Hero's Journey", description: "Another story." } },
});
const withLogo = (on: boolean) => ({
  id: "mooki/legacy",
  name: "Legacy",
  enabled: on,
  page: {
    campaign: {
      title: "Legacy",
      titleScreen: { logo: "test/logo.png", video: "test/title.webm", music: "test/title.ogg" },
    },
  },
});
const other = (on: boolean) => ({
  id: "mooki/other",
  name: "Other Tale",
  enabled: on,
  page: { campaign: { title: "Other Tale" } },
});

async function atTitle(game: FakeGame, mods: object[]) {
  game.modsTab.put({ mods });
  await game.start();
  game.toTitle();
  game.titleMenu.list(true, false);
  // (the tab read, then the command, the title screen and the entry, a frame each)
  await game.frames(5);
}

/** The focus moved onto the entry. */
async function focus(game: FakeGame) {
  game.titleMenu.list(true, true);
  await game.frames(2);
}

/** A press of `button` (the fake pad's name) and its release. */
async function tap(game: FakeGame, button: string) {
  game.input.setPad({ buttons: { [button]: true } });
  await game.frames(2);
  game.input.setPad({ buttons: { [button]: false } });
  await game.frames(2);
}

/** A title of 64 bytes, the most a manifest takes. */
const LONG = "A Campaign Whose Title Is Sixty-Four Bytes Long, The Most It Can";
const long = (on: boolean) => ({
  id: "mooki/long",
  name: "Long",
  enabled: on,
  page: { campaign: { title: LONG } },
});

export default {
  "a title of 64 bytes is cut to the entry's 60 characters, arrows and all, and nothing faults": async (
    game,
    assert,
  ) => {
    await atTitle(game, [SYSTEM, HUD, long(true)]);
    assert.deepEqual(game.faults, []);
    const shown = game.titleMenu.label ?? "";
    assert.ok(shown.length > 0 && shown.length <= 60, `shown: ${shown}`);
    assert.ok(shown.endsWith("…"), `cut: ${shown}`);
    await focus(game);
    await tap(game, "a");
    const choosing = game.titleMenu.label ?? "";
    assert.ok(choosing.startsWith("< ") && choosing.endsWith(" >") && choosing.length <= 60, `choosing: ${choosing}`);
    assert.deepEqual(game.faults, []);
  },

  // (the entry sits among the game's own rows, drawn with its font: the game's language, not the Insert menu's)
  "the entry's Original Story is in the game's language, whatever the menu's": {
    fake: true,
    run: async (game, assert) => {
      game.menu.setGameLang("fr");
      game.menu.setLang("de");
      await atTitle(game, [SYSTEM, HUD, journey(false)]);
      assert.equal(game.titleMenu.label, "Histoire originale");
    },
  },

  "a campaign switched on that cannot load is not the story played: the row says what this start plays": async (
    game,
    assert,
  ) => {
    // (the loader did not load it: a dependency of its missing; the original story is played, with the player's mods)
    const broken = { ...journey(true), page: { ...journey(true).page, status: "notLoaded" } };
    await atTitle(game, [SYSTEM, HUD, broken]);
    assert.equal(game.titleMenu.label, "Original Story");
    await focus(game);
    await tap(game, "a");
    await tap(game, "a");
    assert.deepEqual(
      game.modsTab.edits(),
      ["switch mooki/journey off"],
      "its switch undone, no restart: none is needed",
    );
  },

  "no campaign installed: no entry": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD]);
    assert.equal(game.titleMenu.label, null, "no entry");
    assert.deepEqual(game.modsTab.edits(), []);
  },

  "the entry shows the story played, by its name": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(true), other(false)]);
    assert.equal(game.titleMenu.label, "Hero's Journey");
    assert.deepEqual(game.faults, []);
  },

  "with no campaign on, the entry reads Original Story": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(false)]);
    assert.equal(game.titleMenu.label, "Original Story");
  },

  "a tab filled only after the title is up still gets the entry (the loader builds it as it is read)": async (
    game,
    assert,
  ) => {
    game.modsTab.put({ mods: [] });
    await game.start();
    game.toTitle();
    await game.frames(5);
    assert.equal(game.titleMenu.label, null, "no tab yet: no entry");
    game.modsTab.put({ mods: [SYSTEM, HUD, journey(false)] });
    await game.frames(5);
    assert.equal(game.titleMenu.label, "Original Story", "the entry, once the tab lists the mods");
    assert.ok(game.logs.some((l) => l.text.includes("the story entry is in the title list")));
  },

  "pressed, left and right change the story; pressed again it switches and starts the game again": async (
    game,
    assert,
  ) => {
    await atTitle(game, [SYSTEM, HUD, journey(false), other(true)]);
    await focus(game);
    await tap(game, "a");
    assert.equal(game.titleMenu.label, "< Other Tale >", "a choice: between arrows");
    await tap(game, "dpadLeft");
    assert.equal(game.titleMenu.label, "< Hero's Journey >");
    assert.deepEqual(game.modsTab.edits(), [], "nothing switched while choosing");
    await tap(game, "a");
    assert.deepEqual(game.modsTab.edits(), ["switch mooki/journey on", "switch mooki/other off", "restartToApply"]);
  },

  "a restart asked for that does not come gives the entry back, on the story played": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(false)]);
    await focus(game);
    await tap(game, "a");
    await tap(game, "dpadRight");
    await tap(game, "a");
    assert.deepEqual(game.modsTab.edits(), ["switch mooki/journey on", "restartToApply"]);
    // (the fake game never restarts: the game's restart can be refused too, and the entry must not stay stuck)
    await game.frames(620);
    assert.equal(game.titleMenu.label, "Original Story", "the story this start plays");
    await focus(game); // (the fake list, up again: the game's is each frame)
    await tap(game, "a");
    assert.equal(game.titleMenu.label, "< Original Story >", "and it answers presses again");
  },

  "a switch made in the Mods tab since the start is seen: the story played chosen again undoes it, with no restart":
    async (game, assert) => {
      await atTitle(game, [SYSTEM, HUD, journey(false)]);
      // (the player turns the campaign on in the Mods tab, then closes the menu without restarting)
      game.menu.open(true);
      game.modsTab.put({ mods: [SYSTEM, HUD, journey(true)] });
      await game.frames(3);
      game.menu.open(false);
      await game.frames(3);
      assert.equal(game.titleMenu.label, "Original Story", "the entry shows the story this start plays");
      await focus(game);
      await tap(game, "a");
      await tap(game, "a");
      assert.deepEqual(game.modsTab.edits(), ["switch mooki/journey off"], "the switch undone; no restart");
    },

  "the setting turned off hides the entry at once, and back on shows it": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(false)]);
    assert.equal(game.titleMenu.label, "Original Story");
    game.setSetting("ask_at_title", false);
    await game.frames(3);
    assert.equal(game.titleMenu.label, null, "gone");
    game.setSetting("ask_at_title", true);
    await game.frames(3);
    assert.equal(game.titleMenu.label, "Original Story", "back");
  },

  "a start that skips the title still has the Insert menu's Choose your story": async (game, assert) => {
    game.modsTab.put({ mods: [SYSTEM, HUD, journey(false)] });
    await game.start();
    game.enterMap("Field"); // (in play from the start: no title screen)
    await game.frames(10);
    assert.ok(
      game.logs.some((l) => l.text.includes("Choose your story is there")),
      JSON.stringify(game.logs.map((l) => l.text)),
    );
  },

  "right goes round to the original story, which turns every campaign off": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(true)]);
    await focus(game);
    await tap(game, "a");
    await tap(game, "dpadRight");
    assert.equal(game.titleMenu.label, "< Original Story >");
    await tap(game, "a");
    assert.deepEqual(game.modsTab.edits(), ["switch mooki/journey off", "restartToApply"]);
  },

  "B leaves the story as it was": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(false)]);
    await focus(game);
    await tap(game, "a");
    await tap(game, "dpadRight");
    await tap(game, "b");
    assert.equal(game.titleMenu.label, "Original Story");
    assert.deepEqual(game.modsTab.edits(), []);
  },

  "the focus moving away leaves the story as it was": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(false)]);
    await focus(game);
    await tap(game, "a");
    await tap(game, "dpadRight");
    game.titleMenu.list(true, false);
    await game.frames(2);
    assert.equal(game.titleMenu.label, "Original Story");
    assert.deepEqual(game.modsTab.edits(), []);
  },

  "the story played, chosen again, restarts nothing": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(false)]);
    await focus(game);
    await tap(game, "a");
    await tap(game, "a");
    assert.equal(game.titleMenu.label, "Original Story");
    assert.deepEqual(game.modsTab.edits(), []);
  },

  "presses away from the entry do nothing": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(false)]);
    await tap(game, "a");
    await tap(game, "dpadRight");
    assert.equal(game.titleMenu.label, "Original Story");
    assert.deepEqual(game.modsTab.edits(), []);
  },

  "the campaign played shows its own logo in place of the game's": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, withLogo(true)]);
    assert.deepEqual(game.titleMenu.logo, { width: 64, height: 32, bytes: game.titleMenu.logo?.bytes ?? -1 });
  },

  "the campaign played has its own video and music at the title": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, withLogo(true)]);
    assert.equal(game.titleMenu.video, "title.webm");
    assert.equal(game.titleMenu.music, "system/campaigns's mooki/legacy's music");
  },

  "the original story played keeps the game's logo (a campaign's shows only once it is played)": async (
    game,
    assert,
  ) => {
    await atTitle(game, [SYSTEM, HUD, withLogo(false)]);
    assert.equal(game.titleMenu.logo, null);
    await focus(game);
    await tap(game, "a");
    await tap(game, "dpadRight");
    assert.equal(game.titleMenu.label, "< Legacy >");
    assert.equal(game.titleMenu.logo, null, "browsing does not show it: the switch restarts the game");
    assert.equal(game.titleMenu.video, null);
    assert.equal(game.titleMenu.music, null);
  },

  "with the entry's setting off the played campaign's logo still shows": async (game, assert) => {
    game.setSetting("ask_at_title", false);
    await atTitle(game, [SYSTEM, HUD, withLogo(true)]);
    assert.equal(game.titleMenu.label, null);
    assert.equal(game.titleMenu.logo?.width, 64);
  },

  "a campaign with no logo keeps the game's": async (game, assert) => {
    await atTitle(game, [SYSTEM, HUD, journey(true)]);
    assert.equal(game.titleMenu.logo, null);
  },

  "with the setting off no entry shows": async (game, assert) => {
    game.setSetting("ask_at_title", false);
    await atTitle(game, [SYSTEM, HUD, journey(false)]);
    assert.equal(game.titleMenu.label, null);
  },

  "the entry's steps: A starts a choice, left and right go round, B ends it": (_game, assert) => {
    const stories = [
      { id: ORIGINAL, title: "Original Story" },
      { id: "z", title: "Zerim's Campaign" },
    ];
    let s = { shown: 0, choosing: false };
    assert.equal(labelOf(stories, s), "Original Story");
    s = step(stories, 0, s, "a").state;
    assert.equal(labelOf(stories, s), "< Original Story >");
    s = step(stories, 0, s, "left").state;
    assert.equal(labelOf(stories, s), "< Zerim's Campaign >", "left from the first goes round to the last");
    const r = step(stories, 0, s, "a");
    assert.equal(r.apply, 1, "A on another story switches to it");
    assert.equal(step(stories, 0, { shown: 0, choosing: true }, "a").apply, 0, "A on the story played chooses it too");
    assert.deepEqual(step(stories, 0, { shown: 1, choosing: true }, "b").state, { shown: 0, choosing: false });
    assert.deepEqual(
      step(stories, 0, { shown: 0, choosing: false }, "right").state,
      { shown: 0, choosing: false },
      "left and right do nothing outside a choice",
    );
  },

  "the entry's text fits its 60 characters, and a control character shows as a space": (_game, assert) => {
    const stories = [
      { id: ORIGINAL, title: "Original Story" },
      { id: "l", title: LONG },
      { id: "t", title: "Tab\there" },
    ];
    for (const choosing of [false, true]) {
      const text = labelOf(stories, { shown: 1, choosing });
      assert.ok([...text].length <= 60, `${text}: ${[...text].length}`);
    }
    assert.equal(labelOf(stories, { shown: 1, choosing: false }), `${LONG.slice(0, 59)}…`);
    assert.equal(labelOf(stories, { shown: 1, choosing: true }), `< ${LONG.slice(0, 55)}… >`);
    assert.equal(labelOf(stories, { shown: 2, choosing: false }), "Tab here");
    assert.equal(labelOf(stories, { shown: 0, choosing: true }), "< Original Story >", "a short one as it is");
  },

  "the entries list the original story first, then each campaign": (_game, assert) => {
    const campaigns = campaignsOf({ mods: [SYSTEM, HUD, journey(true), other(false)] } as never);
    assert.deepEqual(
      campaigns.map((c) => c.id),
      ["mooki/journey", "mooki/other"],
      "campaigns only, in the list's order",
    );
    assert.equal(campaigns[0].title, "Hero's Journey");
    assert.equal(campaigns[0].description, "Another story.");
    assert.equal(playedOf(campaigns), "mooki/journey", "the first on is played, as the resolver plays it");
  },

  "no campaign installed: no story to offer": (_game, assert) => {
    const campaigns = campaignsOf({ mods: [SYSTEM, HUD] } as never);
    assert.deepEqual(campaigns, []);
    assert.equal(playedOf(campaigns), ORIGINAL);
  },

  "choosing a campaign turns it on, the others off, and restarts": (_game, assert) => {
    const campaigns = campaignsOf({ mods: [SYSTEM, journey(false), other(true)] } as never);
    assert.deepEqual(switchesFor(campaigns, "mooki/journey"), [
      { id: "mooki/journey", on: true },
      { id: "mooki/other", on: false },
    ]);
  },

  "choosing the original story turns every campaign off; the player's mods are left as they are": (_game, assert) => {
    const campaigns = campaignsOf({ mods: [SYSTEM, HUD, journey(true)] } as never);
    assert.deepEqual(switchesFor(campaigns, ORIGINAL), [{ id: "mooki/journey", on: false }]);
  },

  "choosing the story already played asks for no switch": (_game, assert) => {
    const campaigns = campaignsOf({ mods: [SYSTEM, journey(false)] } as never);
    assert.deepEqual(switchesFor(campaigns, ORIGINAL), []);
  },
} satisfies Tests;
