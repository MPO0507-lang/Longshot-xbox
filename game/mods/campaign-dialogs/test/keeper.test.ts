// A character of the game's whose own talk is more than words (a shop keeper: his talk opens his shop), taken and
// given a dialog of ours (test/fixture-keeper): the dialog replaces his whole talk, so his shop is gone while the
// campaign is played. Not refused (the mapmaker may mean it): said in the log at the start, naming him and what is
// lost. Which characters those are is the data list src/game-talks.json.

import * as longshot from "longshot";
import type { FakeGame, Tests } from "longshot/testing";

import { MODS } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/mods.js";
import { lostWithTalk, moreThanWords } from "../src/game-talks.ts";

const said = (game: FakeGame) => game.logs.map((l) => l.text);
const SIBLINGS = ["flags", "items", "maps", "minigames", "npcs", "quests", "shops"] as const;
const STAND: { [s: string]: object } = { flags: { all: () => ({}), set: () => true }, maps: { laid: () => null, music: () => false } };
const talks = () => (longshot as { has?: (f: string) => boolean }).has?.("content.changeActor.talk") === true;

export default {
  "a shop keeper of the game's given a dialog: started, his talk ours, and the loss of his shop said by name": async (game: FakeGame, assert) => {
    for (const s of SIBLINGS) game.fakeMod(MODS[s], { exports: (STAND[s] ?? {}) as never });
    game.addMod("test/fixture-keeper");
    await game.start();
    for (let n = 0; n < 240 && !game.content?.error && !said(game).some((l) => /; started$/.test(l)); n++) await game.frames(1).catch(() => {});
    assert.equal(game.content?.error ?? null, null);
    if (!talks()) return;
    const warned = game.logs.filter((l) => / is a shop keeper: /.test(l.text));
    assert.equal(warned.length, 1, said(game).join(" | "));
    assert.equal(warned[0].level, "warn");
    assert.equal(warned[0].text, lostWithTalk("keeper", "Npc_Test_001_Shop_Child"));
    assert.ok(/^dialogs: keeper \(Npc_Test_001_Shop_Child\) is a shop keeper: .*its shop .* is lost while the campaign is played/.test(warned[0].text), warned[0].text);
    assert.deepEqual(game.faults, []);
  },

  "the list knows the game's shop keepers by name; a character of words alone is none": (_game: FakeGame, assert) => {
    for (const a of ["Npc_Goron_011_Shop_Child", "Npc_Kokiri_001_Shop_Child", "Npc_Kokiri_001_Shop_Child_ShortStock", "Npc_Hylia_BottleShop_Adult"]) {
      assert.equal(moreThanWords(a)?.is, "a shop keeper", a);
    }
    for (const a of ["Npc_Hylia_012_Adult", "Npc_Test_Smith", "Npc_Shopper"]) assert.equal(moreThanWords(a), null, a);
    assert.equal(lostWithTalk("smith", "Npc_Test_Smith"), null);
  },
} satisfies Tests;
