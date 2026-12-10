// The finale (game/mods/campaign-finale/docs/finale.md), with the campaign beside it: once the Flame Altar is kindled (its scene's seen
// flag, AltarKindled), the credits roll page by page in the middle of the screen, the game's HUD hidden and Link held
// still, then all given back and CreditsSeen set: once. A load in the middle stops them unseen. The altar, its talk
// and its scene are tested with the campaign (its test/quests.test.ts, game/mods/campaign-scenes, game/mods/campaign-npcs).

import type { AddedFakeMod, FakeGame, Tests } from "longshot/testing";

import type { Json } from "@longshot/campaign-lib/data/read";
import { pageAt, readFinaleFile, said } from "../vendor/@longshot/campaign-lib@0.1.0/dist/finale/finale.js";
import { FLAGS, inCampaign, started, storedFlags } from "./campaign.ts";

function playthrough(game: FakeGame, flags: { [id: string]: number }): void {
  (game.mod(FLAGS) as AddedFakeMod).seedStorage("save", { flags: { "start.begun": 1, ...flags } }, { slot: 0 });
  game.loadSlot(0);
}

async function until(game: FakeGame, done: () => boolean, frames = 900): Promise<boolean> {
  for (let n = 0; n < frames && !done(); n += 5) await game.frames(5);
  return done();
}

const said_ = (game: FakeGame) => game.logs.map((l) => l.text);
const texts = (game: FakeGame) => game.ui.findAll({ kind: "Text" }).map((n) => String(n.text ?? ""));

export default inCampaign({
  "the credits roll once the altar is kindled: page by page, the game's HUD hidden and Link held, then given back, once": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    assert.ok(said_(game).includes("finale: flame-altar read, 4 credits pages; started"), said_(game).join(" | "));
    playthrough(game, { AltarLit: 1, AltarKindled: 1 });
    game.input.setPad({ buttons: { a: true } });
    game.enterMap("test-field", { timeOfDay: 9 });
    assert.ok(await until(game, () => texts(game).includes("Flame of Hope")), `the first page: ${said_(game).join(" | ")}`);
    assert.ok(texts(game).includes("A campaign for Longshot"));
    assert.equal(game.hudHidden, true, "the game's HUD hidden");
    assert.equal(game.input.gameReads.buttons.a, false, "Link held still");
    assert.ok(await until(game, () => texts(game).includes("Made by")), "the next page");
    assert.ok(texts(game).includes("MagicBean"), texts(game).join(" | "));
    assert.ok(!texts(game).some((t) => t.includes("@")), "no address in the credits");
    assert.ok(await until(game, () => texts(game).includes("Thank you for playing"), 1200), "the last page");
    assert.ok(await until(game, () => storedFlags(game).CreditsSeen === 1), "rolled to their end: seen");
    await game.frames(5);
    assert.equal(texts(game).includes("Thank you for playing"), false, "taken away");
    assert.equal(game.hudHidden, false, "the game's HUD back");
    assert.equal(game.input.gameReads.buttons.a, true, "the controller given back");
    await game.frames(300);
    assert.equal(said_(game).filter((t) => t.startsWith("finale: the credits roll (")).length, 1, `once: ${said_(game).filter((t) => t.startsWith("finale")).join(" | ")}`);
  },

  "a load in the middle stops them unseen: they roll again": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    playthrough(game, { AltarLit: 1, AltarKindled: 1 });
    game.enterMap("test-field", { timeOfDay: 9 });
    assert.ok(await until(game, () => texts(game).includes("Flame of Hope")), "rolling");
    game.setState({ mode: "loading" });
    await game.frames(3);
    assert.ok(said_(game).includes("finale: the credits stopped before their end: they roll again"));
    assert.equal(game.hudHidden, false);
    game.enterMap("test-field", { timeOfDay: 9 });
    assert.ok(await until(game, () => said_(game).filter((t) => t.startsWith("finale: the credits roll (")).length === 2), "again");
    assert.equal(storedFlags(game).CreditsSeen ?? 0, 0);
  },

  "no credits before the altar is kindled, nor once seen": async (game: FakeGame, assert) => {
    await game.start();
    await started(game);
    playthrough(game, { AltarLit: 1 });
    game.enterMap("test-field", { timeOfDay: 9 });
    await game.frames(240);
    assert.equal(texts(game).includes("Flame of Hope"), false, "lit, the scene not over: none");
    playthrough(game, { AltarKindled: 1, CreditsSeen: 1 });
    game.enterMap("test-field", { timeOfDay: 9 });
    await game.frames(240);
    assert.ok(!said_(game).some((t) => t.startsWith("finale: the credits roll (")), "seen: none");
  },

  "finale: its flags each its own, the credits' pages by the clock, a text in the menu's language": (_game: FakeGame, assert) => {
    const base = {
      format: "flame.finale/1", id: "f", map: "m",
      altar: { at: [0, 0, 0], lit: "Lit", kindled: "Kindled", look: { cold: "Obj_A", lit: "Obj_B", grass: "Obj_C", stone: "Tex_D" } },
      lore: { title: { en: "The Last Fire", fr: "Le Dernier Feu" }, text: "Once." },
      credits: { page: 5, seen: "Seen", pages: [{ title: "A", lines: ["a"] }, { title: "B", lines: ["b"] }] },
    };
    const f = readFinaleFile("f.json", base as unknown as Json);
    assert.equal(f.credits.after, 1, "a second after the kindling by default");
    assert.deepEqual([pageAt(f, 0), pageAt(f, 5.1), pageAt(f, 9.9), pageAt(f, 10)], [0, 1, 1, null]);
    assert.equal(said(f.lore.title, "fr"), "Le Dernier Feu");
    assert.equal(said(f.lore.title, "pt-BR"), "The Last Fire", "English for a language it lacks");
    assert.throws(() => readFinaleFile("x.json", { ...base, altar: { ...base.altar, kindled: "Lit" } } as unknown as Json), /lit flag/);
    assert.throws(() => readFinaleFile("x.json", { ...base, credits: { ...base.credits, seen: "Kindled" } } as unknown as Json), /altar's flags/);
    assert.throws(() => readFinaleFile("x.json", { ...base, credits: { ...base.credits, pages: [] } } as unknown as Json), /pages/);
    assert.throws(() => readFinaleFile("x.json", { ...base, altar: { ...base.altar, look: { ...base.altar.look, lit: "not a name" } } } as unknown as Json), /look/);
  },
}) satisfies Tests;
