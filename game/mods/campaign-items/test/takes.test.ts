// The game's items taken over (a tier's `takes`) change only what their file states, over a campaign of the tests'
// (test/fixture-takes: the lamp states a description alone, the note an icon alone, the torch a name alone): no name,
// get message or look of the game's is written that the file does not give, but a stated name is the get box's line too
// when no getMessage is (the box says the new name, as a new item's does). Two tiers taking over one game item are refused by name (Longshot
// changes an actor once a mod: a second change would stop all of the mod's content).

import type { FakeGame, Tests } from "longshot/testing";

import { DataError, type Json } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { checkCatalog, readItemFile } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";

type Def = { actor?: string; label?: string; file?: string; icon?: unknown; model?: string };
const decls = (game: FakeGame): { kind: string; def: Def }[] =>
  (game.content?.plan as { decls?: { kind: string; def: Def }[] } | undefined)?.decls ?? [];

async function started(game: FakeGame): Promise<void> {
  game.addMod("test/fixture-takes");
  await game.start();
  for (let n = 0; n < 240 && !game.content?.error && !game.logs.some((l) => /^items: started$/.test(l.text)); n++)
    await game.frames(1).catch(() => {});
}

export default {
  "a taken item changes only what its file states: the lamp its description, the note its icon, the torch its name and so its get box":
    async (game: FakeGame, assert) => {
      await started(game);
      assert.equal(game.content?.error ?? null, null);
      const ours = decls(game).filter((d) => /Item_Test_/.test(JSON.stringify(d.def)));
      const texts = ours
        .filter((d) => d.kind === "text")
        .map((d) => d.def.label)
        .sort();
      assert.deepEqual(
        texts,
        ["Item_Test_Lamp_Caption", "Item_Test_Lamp_GetCaption", "Item_Test_Torch_GetMessage", "Item_Test_Torch_Name"],
        "the lamp's description alone; the torch's name and its get box; nothing of the note's texts",
      );
      const torch = ours
        .filter((d) => d.kind === "text" && /^Item_Test_Torch_/.test(d.def.label ?? ""))
        .map((d) => JSON.stringify((d.def as { text?: unknown }).text));
      assert.deepEqual(
        torch,
        [JSON.stringify("Ember Torch"), JSON.stringify("Ember Torch")],
        "the torch's name and get box: the new name, stated once",
      );
      const changed = ours
        .filter((d) => d.kind === "changeActor")
        .map((d) => ({ actor: d.def.actor, icon: !!d.def.icon, model: !!d.def.model }));
      assert.deepEqual(
        changed,
        [{ actor: "Item_Test_Note", icon: true, model: false }],
        "the note's icon alone; the lamp's actor untouched",
      );
      assert.deepEqual(
        ours.filter((d) => d.kind !== "text" && d.kind !== "changeActor").map((d) => d.kind),
        [],
        "nothing else of theirs",
      );
      const out = JSON.stringify(game.content?.outputs ?? {});
      for (const l of [
        "Item_Test_Lamp_Name",
        "Item_Test_Lamp_GetMessage",
        "Item_Test_Note_Name",
        "Item_Test_Note_GetMessage",
        "Item_Test_Note_Caption",
        "Item_Test_Torch_Caption",
      ]) {
        assert.ok(!out.includes(l), `the game's ${l} is not written`);
      }
      assert.deepEqual(game.faults, []);
    },

  "two tiers taking over one game item are refused by name": (_game: FakeGame, assert) => {
    const item = (id: string) =>
      readItemFile(`data/items/${id}/item.json`, {
        format: "flame.item/1",
        id,
        kind: "key",
        from: "Item_Test_Lamp",
        tiers: [{ id, takes: "Item_Test_Lamp", name: id }],
      } as unknown as Json);
    let why = "(nothing thrown)";
    try {
      checkCatalog([
        { file: "data/items/lamp/item.json", item: item("lamp") },
        { file: "data/items/torch/item.json", item: item("torch") },
      ]);
    } catch (e) {
      if (!(e instanceof DataError)) throw e;
      why = e.message;
    }
    assert.equal(
      why,
      `data/items/torch/item.json at tiers[0].takes: Item_Test_Lamp is taken over by data/items/lamp/item.json's "lamp" already: one tier takes over a game item (state all it changes there)`,
    );
    // (one tier taking it, stating nothing but its look or its name: read)
    assert.equal(
      readItemFile("data/items/lamp/item.json", {
        format: "flame.item/1",
        id: "lamp",
        kind: "key",
        from: "Item_Test_Lamp",
        tiers: [{ id: "lamp", takes: "Item_Test_Lamp", description: "Warm." }],
      } as unknown as Json).tiers[0].unnamed,
      true,
    );
  },
} satisfies Tests;
