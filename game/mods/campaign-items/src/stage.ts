// An item's look as a scene stages it (the scenes submod, through the export `stageLook`): its look on Link (its mesh
// and its effects: the blade's flames) hidden while the scene has it elsewhere (the blade laid on the altar's wood), and
// its effects scaled (the blade's fire made more ardent once it is struck: its tongues larger and quicker). The scale
// eased toward what was asked over `over` seconds; all given back as the scene ends.

export type Staged = { hidden: boolean; effects: number };

type State = Staged & { target: number; rate: number };
const states = new Map<string, State>();
const AS_IT_IS: Readonly<Staged> = { hidden: false, effects: 1 };

/** How the item (its id) is staged now: as it is when no scene stages it. */
export const staged = (item: string): Readonly<Staged> => states.get(item) ?? AS_IT_IS;

/** What a scene asks of an item's look: hidden or shown, and its effects' scale (1 as its data has them, 2 twice as
 *  large), reached over `over` seconds. */
export function stage(item: string, want: { hidden?: boolean; effects?: number; over?: number }): void {
  // (asked by another mod, through the export: what is no switch and no number is left as it was, never kept: a
  // scale that is no number would never ease back, and the item would stay staged)
  if (typeof item !== "string" || want === null || typeof want !== "object") return;
  const s = states.get(item) ?? { hidden: false, effects: 1, target: 1, rate: 0 };
  if (typeof want.hidden === "boolean") s.hidden = want.hidden;
  if (typeof want.effects === "number" && Number.isFinite(want.effects)) {
    s.target = Math.max(0.2, Math.min(5, want.effects));
    const over = typeof want.over === "number" && Number.isFinite(want.over) ? Math.max(0, want.over) : 0;
    s.rate = over > 0 ? Math.abs(s.target - s.effects) / over : Infinity;
    if (s.rate === Infinity) s.effects = s.target;
  }
  states.set(item, s);
}

/** Each item's scale eased toward its target, each frame; an item back as it is no longer staged. */
export function stageFrame(dt: number): void {
  for (const [id, s] of states) {
    if (s.effects !== s.target) {
      const step = s.rate * dt;
      s.effects =
        Math.abs(s.target - s.effects) <= step ? s.target : s.effects + Math.sign(s.target - s.effects) * step;
    }
    if (!s.hidden && s.effects === 1 && s.target === 1) states.delete(id);
  }
}
