// The dialogs system's runtime: talking to an NPC is the game's own (its Talk prompt, A, its message box). While Link
// stands by an NPC of a dialog, the trigger to say is picked (dialog.ts `pick`: the step a talk would do, the step still
// waiting, the flags, the hour) and its say flag set, the others cleared: the NPC's talk takes that branch
// (content.ts beside it). As each line shows, its line flag is seen: its sound plays on the NPC (none: the NPC's
// voice). When the last line closes, the done flag is seen: what the talk does is done (`after`:
// the steps it said, a `once` remembered, the NPC's shop or minigame), once the game is in play again. From its first line to its done, the trigger is
// held, whatever changes meanwhile.

import { list } from "longshot/actors";
import audio from "longshot/audio";
import { flags, state as gameState, update } from "longshot/game";
import * as log from "longshot/log";
import player from "longshot/player";

import type { Npc } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import type { Present } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";
import {
  type Dialog,
  type Moment,
  type Trigger,
  names,
  numbered,
  pick,
  spoken,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";

/** How near Link stands for a trigger to be picked (metres): past the game's own talk reach. */
export const NEAR = 6;
/** Seconds between picks. */
const EVERY = 0.2;
/** A talk whose done is not seen after this long is let go (seconds). */
const HELD = 300;
/** How long the trigger a pick has just left is still watched for its first line (seconds): the game's talk branches
 *  on the say flags as it starts, and shows its first line within a frame or two. */
const JUST_LEFT = 2;

type Sound = ReturnType<typeof audio.load>;

export type Hooks = {
  /** Where the NPCs of the campaign's maps stand now (the NPCs submod's copies: `presentNow`). */
  readonly here: () => readonly Present[];
  /** What the talk knows about this NPC now. */
  readonly moment: (npc: Npc) => Moment;
  /** What a talk that said `said` does, once its last line closed. */
  readonly after: (npc: Npc, said: readonly Trigger[]) => void;
};

/** The game as the talks read and write it: this mod's content flags by their id (`Say0`: the talk's flow reads and
 *  sets them), whether the game is in play (not in a talk, an item-get, a menu), and whether the playthrough was left
 *  (the title screen: what a talk owed is dropped, never done in the next one). The game's own; a test hands its. */
export type Game = {
  readonly read: (id: string) => number;
  readonly write: (id: string, v: number) => void;
  readonly inPlay: () => boolean;
  readonly left?: () => boolean;
};

const GAME: Game = {
  read: (id) => {
    try {
      return flags.get(`:${id}`);
    } catch {
      return 0;
    }
  },
  write: (id, v) => {
    try {
      flags.set(`:${id}`, v);
    } catch (e) {
      log.warn(`dialogs: ${id}: ${String(e)}`);
    }
  },
  inPlay: () => gameState().mode === "play",
  left: () => gameState().mode === "title",
};

/** What the runtime lets the rest of the dialogs submod do with the talks. */
export type Talks = {
  /** The NPC's talk made to say its trigger `t` (said flags set, held from now as a talk going on), wherever Link
   *  stands: for the NPC to speak to Link at once (its talk's event then played with it as the starter). `false` when
   *  the NPC has no such trigger or a talk of its is going on. */
  readonly hold: (npc: string, t: Trigger) => boolean;
  /** A talk held by `hold` that never began (its event not played): let go, picked again as Link stands by. */
  readonly letGo: (npc: string) => void;
};

/** The talks started over the campaign's dialogs (sorted as their files, as the content part numbered them). */
export function startDialogs(
  dialogs: readonly Dialog[],
  npcs: readonly Npc[],
  hooks: Hooks,
  { read, write, inPlay, left = () => false }: Game = GAME,
): Talks {
  const sounds = new Map<string, Sound | null>();
  const sound = (file: string): Sound | null => {
    if (!sounds.has(file)) {
      try {
        sounds.set(file, audio.load(file));
      } catch (e) {
        log.error(`dialogs: ${file} could not be loaded: ${String(e)}`);
        sounds.set(file, null);
      }
    }
    return sounds.get(file)!;
  };
  // (`last`: each of the chosen trigger's line flags and the done flag as last read: a line plays, the talk ends, only
  // as its flag goes from 0 to 1, however long it stays up: a flag the script cannot clear never plays twice)
  // (`shown`: the NPC's show, its `when.shown` triggers, an event and a done flag of its own beside its talk's)
  // (`left`: the trigger the pick has just left, watched for `JUST_LEFT` seconds: the game's talk says the trigger
  // whose say flag it read as it started, which a pick made in that same moment may have changed since. `line`: its
  // first line's flag as last read)
  type Talk = {
    d: number;
    dialog: Dialog;
    npc: Npc;
    triggers: { k: number; t: Trigger }[];
    shown: boolean;
    done: string;
    chosen: number | null;
    held: number;
    begun: boolean;
    last: Map<string, number>;
    left: { k: number; line: number; time: number } | null;
  };
  const talks: Talk[] = numbered(dialogs).flatMap(({ d, dialog, triggers }) => {
    const npc = npcs.find((n) => n.id === dialog.npc);
    if (!npc) return [];
    const of = (shown: boolean): Talk => ({
      d,
      dialog,
      npc,
      triggers: triggers.filter(({ t }) => (t.when.shown !== undefined) === shown),
      shown,
      done: shown ? names.shownDone(d) : names.done(d),
      chosen: null,
      held: 0,
      begun: false,
      last: new Map<string, number>(),
      left: null,
    });
    return triggers.some(({ t }) => t.when.shown !== undefined) ? [of(false), of(true)] : [of(false)];
  });
  /** Whether the flag went up since it was last read. */
  const rose = (talk: Talk, id: string): boolean => {
    const v = read(id);
    const was = talk.last.get(id) ?? 0;
    talk.last.set(id, v);
    return v !== 0 && was === 0;
  };
  const choose = (talk: Talk, k: number | null) => {
    if (talk.chosen === k) return;
    // (the trigger left, should the game's talk have taken it already: its first line watched for a moment)
    talk.left =
      talk.chosen !== null && !talk.begun
        ? { k: talk.chosen, line: read(names.line(talk.chosen, 0)), time: JUST_LEFT }
        : null;
    for (const x of talk.triggers) if (x.k === talk.chosen || x.k === k) write(names.say(x.k), x.k === k ? 1 : 0);
    talk.chosen = k;
    talk.begun = false;
    talk.last.clear();
    const t = talk.triggers.find((x) => x.k === k);
    if (!t) return;
    // (the flags cleared for the new talk, and taken as they are now, should one stay up)
    for (const id of [
      ...spoken(t.t).map((_, i) => names.line(t.k, i)),
      talk.done,
      ...(t.t.ask ? [names.off(talk.d)] : []),
    ]) {
      write(id, 0);
      talk.last.set(id, read(id));
    }
  };
  /** The game's talk is saying `x`, which is not the trigger chosen now (the pick changed between the game's read of
   *  the say flags and its first line): `x` is the talk's from here, held to its end, so its lines' sounds play and
   *  what the talk does is `x`'s, never another trigger's. Its first line's flag is the one just seen go up; its other
   *  flags are taken as they are now, should one stay up. */
  const adopt = (talk: Talk, x: { k: number; t: Trigger }) => {
    const was = talk.triggers.find((y) => y.k === talk.chosen);
    log.info(`dialogs: ${talk.npc.id} says ${x.t.id}, begun before the pick chose ${was ? was.t.id : "none"}`);
    talk.chosen = x.k;
    talk.left = null;
    talk.begun = false;
    talk.last.clear();
    for (const id of [
      ...spoken(x.t)
        .map((_, i) => names.line(x.k, i))
        .slice(1),
      talk.done,
      ...(x.t.ask ? [names.off(talk.d)] : []),
    ])
      talk.last.set(id, read(id));
    talk.held = HELD;
  };
  /** Each say flag made what the pick wants (1 for the chosen trigger's, 0 for the others'), where it is not: a write
   *  the game refused (not in play: a round starting, an item-get) is made again once it takes it (the pick runs in
   *  play only). */
  const sync = (talk: Talk) => {
    for (const x of talk.triggers) {
      const want = x.k === talk.chosen ? 1 : 0;
      if (read(names.say(x.k)) !== want) write(names.say(x.k), want);
    }
  };
  const talkOf = (npc: string): Talk | undefined => talks.find((x) => x.npc.id === npc && !x.shown);
  const hold = (npc: string, t: Trigger): boolean => {
    const talk = talkOf(npc);
    const x = talk?.triggers.find((y) => y.t === t);
    if (!talk || !x) return false;
    if (talk.held > 0 && talk.chosen !== x.k) return false;
    choose(talk, x.k);
    sync(talk);
    talk.held = HELD;
    return true;
  };
  const letGo = (npc: string): void => {
    const talk = talkOf(npc);
    if (!talk || talk.held === 0) return;
    // (a line seen: the talk began, it is the game's to end)
    if (talk.begun) return;
    talk.held = 0;
    choose(talk, null);
  };
  // (what each talk ended does, done once the game is in play: its done flag rises in its own event, out of play,
  // where the game takes no rupees, no flag of its own and reads no purse (a gift's rupees, a step's price, a game flag
  // a step sets). Dropped if the playthrough is left meanwhile)
  const owed: { npc: Npc; said: readonly Trigger[] }[] = [];
  const pay = (): void => {
    if (!owed.length) return;
    if (left()) {
      log.warn(
        `dialogs: the playthrough was left before ${owed.map((o) => o.npc.id).join(", ")}'s talk was done: not done`,
      );
      owed.length = 0;
      return;
    }
    if (!inPlay()) return;
    for (const o of owed.splice(0)) {
      try {
        hooks.after(o.npc, o.said);
      } catch (err) {
        log.error(`dialogs: ${o.npc.id}'s talk: ${String(err)}`);
      }
    }
  };
  let wait = 0;
  let faults = 0;
  update.on((e) => {
    try {
      frame(e.dt);
    } catch (err) {
      // (never a fault of the campaign's: three in a minute stop the whole script)
      if (faults++ < 5) log.error(`dialogs: ${String(err)}`);
    }
  });
  function frame(dt: number): void {
    pay();
    // (where the NPCs stand, asked once a frame at most and only when needed: at a pick, as a line shows. It is the
    // game's actor list asked for each NPC)
    let asked: readonly Present[] | null = null;
    const here = (): readonly Present[] => (asked ??= hooks.here());
    for (const talk of talks) {
      // (the first line of the trigger the pick has just left shows, and no talk of the one chosen since has begun:
      // the game says the one left. Seen as its flag goes up)
      if (talk.left) {
        const left = talk.left;
        const v = read(names.line(left.k, 0));
        const x = talk.triggers.find((y) => y.k === left.k);
        if (x && v !== 0 && left.line === 0 && !talk.begun) adopt(talk, x);
        else if ((left.time -= dt) <= 0) talk.left = null;
        else left.line = v;
      }
      const chosen = talk.triggers.find((x) => x.k === talk.chosen);
      // (a talk going on: its lines and its end looked for every frame)
      if (chosen) {
        spoken(chosen.t).forEach((q, i) => {
          if (!rose(talk, names.line(chosen.k, i))) return;
          write(names.line(chosen.k, i), 0);
          talk.begun = true;
          if (talk.held === 0) talk.held = HELD;
          const p = here().find((x) => x.npc.id === talk.npc.id);
          const actor = p?.key ? list({ key: p.key })[0]?.actor : undefined;
          const file = q.sound ?? talk.npc.voice;
          const s = file ? sound(file) : null;
          try {
            if (s && actor) audio.playOn(s, actor, { near: 3, far: 25 });
            else if (s) audio.play(s);
          } catch (err) {
            log.warn(`dialogs: ${talk.npc.id}'s line: ${String(err)}`);
          }
        });
        if (rose(talk, talk.done)) {
          write(talk.done, 0);
          talk.held = 0;
          log.info(`dialogs: ${talk.npc.id} said ${chosen.t.id}${talk.shown ? " (shown)" : ""}`);
          choose(talk, null);
          owed.push({ npc: talk.npc, said: [chosen.t] });
          pay();
          continue;
        }
        // (a question answered no, or yes with too few rupees: the talk ended, nothing done)
        if (chosen.t.ask && rose(talk, names.off(talk.d))) {
          write(names.off(talk.d), 0);
          talk.held = 0;
          log.info(`dialogs: ${talk.npc.id} asked ${chosen.t.id}: nothing done`);
          choose(talk, null);
          continue;
        }
        if (talk.held > 0) {
          // (a talk begun is the game's until its event ends, however long its box stays open: the clock runs only
          // in play, for a talk whose end was never seen. One held and not begun yet (`hold`) is given its time)
          if (talk.begun && !inPlay()) continue;
          talk.held = Math.max(talk.held - dt, 0);
          if (talk.held > 0) continue;
          log.warn(`dialogs: ${talk.npc.id}: ${chosen.t.id} began but never ended: let go`);
          // (let go whole: its trigger no longer chosen nor begun, so the pick and `hold` take it afresh, its flags cleared)
          choose(talk, null);
        }
      }
    }
    // (the pick and the say flags' sync in play only: out of play (the talk's own event, an item-get, a menu) the game
    // takes no write of the mod's, so a trigger chosen there would be recorded with its flags left up, and not chosen
    // again once back in play: its next talk's lines and end never seen. Back in play, the first pick clears them)
    if (!inPlay()) return;
    wait -= dt;
    if (wait > 0) return;
    wait = EVERY;
    const at = player.state()?.position ?? null;
    for (const talk of talks) {
      if (talk.held > 0) continue;
      sync(talk);
      const p = here().find((x) => x.npc.id === talk.npc.id);
      const now = p?.key ? (list({ key: p.key })[0]?.position ?? p.at) : p?.at;
      const near = at && now && Math.hypot(now.x - at.x, now.z - at.z) <= NEAR && Math.abs(now.y - at.y) <= 3;
      if (!near) {
        choose(talk, null);
        continue;
      }
      const said = pick(talk.dialog, hooks.moment(talk.npc), talk.shown)[0];
      choose(talk, said ? talk.triggers.find((x) => x.t === said)!.k : null);
    }
  }
  return { hold, letGo };
}
