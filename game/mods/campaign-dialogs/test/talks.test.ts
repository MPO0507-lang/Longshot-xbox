// The dialogs' own parts, this submod tested beside the campaign: its debug page's Talk (what talking to an NPC says and
// does, as the game's talk would) and a talk's rupees as the game's rupees. (Link talking to an NPC in a map, the NPCs'
// copies spawned: the campaign's test/talks.test.ts, where the campaign's systems run whole.)

import type { FakeGame, Tests } from "longshot/testing";

import { mapGameName as gameName } from "../vendor/@longshot/campaign-lib@0.1.0/dist/maps/names.js";
import { rupeePieces } from "../src/declare.ts";
import { type Moment, holds, readDialogFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";
import { inCampaign, ownPage, started } from "./campaign.ts";

export default inCampaign({
  "talking to the smith from the debug page says his words, and opens no shop window": async (
    game: FakeGame,
    assert,
  ) => {
    await game.start();
    await started(game);
    game.loadSlot(0);
    game.enterMap(gameName("emberfall"), { timeOfDay: 9 });
    game.setPlayer({ rupees: 100 });
    await ownPage(game);
    assert.ok(
      game.ui.findAll({ kind: "Text" }).some((t) => t.text === "emberfall, Crouch_Ed"),
      "where he is at 9:00, before Link first talks to him: mourning at his forge",
    );
    game.ui.activate(game.ui.find({ kind: "Pressable", label: "Talk to smith" }));
    await game.frames(2);
    assert.ok(
      game.ui.findAll({ kind: "Text" }).some((t) => /forge|fire|steel/i.test(String(t.text))),
      "his words",
    );
    assert.equal(
      game.ui.findAll({ kind: "Pressable", label: "Buy Ember Blade" }).length,
      0,
      "no window: he sells in the game's talk",
    );
  },
  "its talks are made: each NPC's flow and row, its message file": async (game: FakeGame, assert) => {
    await game.start();
    assert.equal(game.content?.error, null);
    const decls = (game.content?.plan as { decls: { kind: string; def: { target?: string } }[] }).decls;
    assert.ok(
      decls.some((d) => d.kind === "patch" && /_Talk_smith\.bfevfl\.zs$/.test(d.def.target ?? "")),
      "the smith's talk",
    );
    assert.ok(
      decls.some((d) => d.kind === "messages"),
      "its message file",
    );
    assert.ok(
      game.logs.some((l) => /^dialogs: \d+ dialogs read; \d+ NPCs' talks made$/.test(l.text)),
      "its content's line",
    );
  },
  "a talk's rupees are given as the fewest of the game's rupees, each in its item-get scene": (
    _game: FakeGame,
    assert,
  ) => {
    const B = "Obj_Rupee_Blue";
    assert.deepEqual(rupeePieces(10), [B, B]);
    assert.deepEqual(rupeePieces(5), [B]);
    assert.deepEqual(rupeePieces(0), []);
    assert.deepEqual(rupeePieces(276), ["Obj_Rupee_Gold", "Obj_Rupee_Purple", "Obj_Rupee_Red", B, "Obj_Rupee_Green"]);
  },
  "a trigger's going holds while the NPC walks to that action's place, not once it stands there (at)": (
    _game: FakeGame,
    assert,
  ) => {
    const d = readDialogFile("data/npcs/smith/dialog.json", {
      format: "flame.dialog/2",
      id: "smith",
      npc: "smith",
      triggers: [
        { id: "to-the-well", when: { going: "well" }, inquiries: ["Off to the well."] },
        { id: "everyday", inquiries: ["Have a look."] },
      ],
    } as never);
    const m = (at: string | null, going: string | null): Moment => ({
      done: ["the-last-fire/the-forge", "the-last-fire/the-third-forge"],
      waiting: [],
      flag: () => true,
      count: () => 0,
      hour: 21,
      at,
      going,
      held: () => 0,
      wears: () => false,
    });
    const toWell = d.triggers.find((t) => t.id === "to-the-well")!;
    assert.ok(holds(toWell.when!, m("well", "well")), "on his way to the well");
    assert.equal(holds(toWell.when!, m("well", null)), false, "standing at the well: not going there");
    assert.equal(holds(toWell.when!, m("forge", "forge")), false, "going elsewhere");
  },
}) satisfies Tests;
