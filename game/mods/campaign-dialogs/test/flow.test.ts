// The talks' event flows as the content module makes them (src/declare.ts), over the fixture campaign (test/fixture:
// one NPC, a question on a quest step that is in the game's quest log, a question that starts a round): every op of a
// flow is on a way from its entry, so nothing a talk is made to do is left out of it. Game-free: the content plan.

import type { FakeGame, Tests } from "longshot/testing";

type Op = {
  op: string;
  id: string;
  next?: string;
  cases?: string[];
  then?: string;
  before?: string;
  to?: string;
  action?: string;
};
type Decl = { kind: string; def: { target?: string; flow?: Op[] } };

/** The flows made, by their file. */
function flows(game: FakeGame): { target: string; ops: Op[] }[] {
  if (!game.content) throw new Error("no content stage");
  return (game.content.plan as { decls: Decl[] }).decls.flatMap((d) =>
    d.kind === "patch" && d.def.flow ? [{ target: d.def.target ?? "", ops: d.def.flow }] : [],
  );
}

/** The ops no way from the entry reaches (an `actor` op is a cast member, not a step). A branch is put before
 *  another op: the way to that op goes through it, on to its `then` or on to the op itself. */
export function unreached(ops: readonly Op[]): string[] {
  const byId = new Map(ops.map((o) => [o.id, o] as const));
  const seen = new Set<string>();
  const todo = ops.filter((o) => o.op === "entry").map((o) => o.id);
  while (todo.length) {
    const id = todo.pop()!;
    if (seen.has(id)) continue;
    seen.add(id);
    const o = byId.get(id);
    if (!o) continue;
    for (const n of [o.next, o.then, o.before, o.to, ...(o.cases ?? [])]) if (n !== undefined) todo.push(n);
  }
  return ops.filter((o) => o.op !== "actor" && !seen.has(o.id)).map((o) => o.id);
}

export default {
  "every op of a talk's flow is reached from its entry: a question on a quest step moves the quest log on at yes": {
    fake: true,
    run: async (game: FakeGame, assert) => {
      // (the fixture's shop is a shelf, which asks for the maps mod: a stand-in says it is in the game)
      game.fakeMod("system/campaign-maps", { exports: { laid: () => null } });
      // (and its diver hides in a seek, which asks for the minigames mod)
      game.fakeMod("system/campaign-minigames", { exports: {} });
      // (and its quest's step is done with an NPC, which asks for the NPCs mod)
      game.fakeMod("system/campaign-npcs", { exports: {} });
      // (and its dialog does a quest's step and names items, which ask for the quests and items mods)
      game.fakeMod("system/campaign-quests", { exports: {} });
      game.fakeMod("system/campaign-items", { exports: {} });
      game.fakeMod("system/campaign-shops", { exports: {} });
      game.addMod("test/fixture");
      await game.start();
      assert.equal(game.content?.error ?? null, null);
      const made = flows(game);
      const talk = made.find((f) => /_Talk_diver\.bfevfl\.zs$/.test(f.target));
      assert.ok(talk, `the diver's talk made: ${made.map((f) => f.target).join(", ")}`);
      // (the step's trigger asks, and its quest is in the game's quest log: the log's op is in its flow)
      const log = talk!.ops.filter((o) => o.action === "EventExecuteProgressChallengeStep");
      assert.equal(log.length, 1, "the quest log moved on by the step's talk");
      for (const f of made) assert.deepEqual(unreached(f.ops), [], `${f.target}: ops no answer leads to`);
    },
  },
} satisfies Tests;
