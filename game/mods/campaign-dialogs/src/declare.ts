// The dialogs system's content part: what each NPC says goes through the game's own talk, in the game's message box.
// Each dialog is a talk of its own: an event flow of the campaign's (`Event/EventFlow/<word>_Talk_<dialog>.bfevfl.zs`),
// made from a talk of the game's whose only character is the one who started it (`Npc_EventStarter`): so the NPC says
// it, and no other character of the game is cast in (a look's own talk names its cast, and the game makes each one it
// does not find). Its "Talk" starts at a check for each trigger, on a flag of the campaign's that the runtime sets while
// Link stands by the NPC and that trigger is the one to say: set, the talk says the trigger's lines, each a flag set (the
// runtime plays its sound) then the line (`EventTalk`, its animation the line's), and after the last one the dialog's
// done flag; none set, the talk ends at once. A character of the game's taken (npc/3 `takes`) turns to Link first,
// unless its dialog says `"turn": false`; its talk is given it where the game placed it (content.ts: changeActor's
// `talk`, the row in place of its own in its schedule file). An EventSetting row names the flow (`<word>_Talk_<npc>`, `talkRow`); the
// NPC's copies talk through it (the NPCs submod makes them, naming the row the same way: their schedule's OnPlayerTalk). The texts are one message file of
// the campaign's (`EventFlowMsg/<word>_Talk.msbt`). A trigger that asks (`ask`) ends on the game's two-way question:
// its last line names two answers (labels of four digits in that file: the game's `ChoiceLabel`), and a check of the
// answer (`GameSystemActor`'s `EventQueryTalkChoice2`) goes on to the done flag for yes, after the game's check of the
// fee for a minigame's host (`PouchSystemActor`'s `EventQueryHasRuppe`; the round takes it: the minigames submod),
// or to the lines for no or for a purse too light, then the dialog's off flag (ended, nothing done). A trigger that
// gives rupees gives them in the talk, after its lines (after yes, for a question), the way the game's talks give
// one: each of the game's rupees the amount is made of (the fewest: 10 is two blue ones) in the game's item-get scene
// (a subflow, `Dm_SY_GetInEvent`'s `GetInEvent_NotTurn`: Link holds it up, its line is said, it goes in the purse).
// An item it gives is given the same way, before the rupees: its game name in the item-get scene (one of it: the
// runtime gives the rest of a count), as Bolder hands over the ember. A trigger said as its NPC's minigame is won
// (`when.won`) gives that win's prize the same way, after its own gifts: the minigame's data says what it is.

import { flag, messages, patch } from "longshot/content";
import type { ContentPatchFlowOp } from "longshot/content";

import type { Localized } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import type { Prize } from "../vendor/@longshot/campaign-lib@0.1.0/dist/minigames/minigame.js";
import { showRow, talkRow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/names.js";
import { type Sale, saleOps } from "./sale.ts";
import { TALK, setFlag } from "./flow.ts";

import {
  type Dialog,
  type Inquiry,
  type Trigger,
  names,
  numbered,
  spoken,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/dialogs/dialog.js";

/** The game's rupees, largest first: a talk gives rupees as these, each in the game's item-get scene (the rupee
 *  held up, its line said), as the game's own talks give one (a Kokiri child's blue rupee). */
export const RUPEES: readonly (readonly [actor: string, value: number])[] = [
  ["Obj_Rupee_Gold", 200],
  ["Obj_Rupee_Purple", 50],
  ["Obj_Rupee_Red", 20],
  ["Obj_Rupee_Blue", 5],
  ["Obj_Rupee_Green", 1],
];

/** The rupees `n` is given as: the fewest of the game's (10: two blue ones). */
export const rupeePieces = (n: number): string[] => {
  const out: string[] = [];
  for (const [actor, v] of RUPEES) for (; n >= v; n -= v) out.push(actor);
  return out;
};

/** The rupees a trigger gives (in its talk). */
export const rupeesOf = (t: { readonly does: { readonly gives: readonly { readonly rupees: number }[] } }): number =>
  t.does.gives.reduce((n, g) => n + g.rupees, 0);

/** The prize a `when.won` trigger's talk gives: its minigame's prize of that number, if there is one. */
export const prizeOf = (t: Trigger, prizes: { readonly [minigame: string]: readonly Prize[] }): Prize | undefined =>
  t.when.won !== undefined && t.when.prize !== undefined ? prizes[t.when.won]?.[t.when.prize - 1] : undefined;

/** The game's talk each dialog's flow is made from: its actors are the one who started it, the flags' actor and the
 *  player, nothing else (Npc_EventStarter's EventTalk, GameDataActor's EventTriggerSetGameDataBool and
 *  EventQueryIsGameDataBool, which a flow patch needs). */
const BASE = "Npc_Hylia_001_Adult";
/** Its EventSetting row (a talk of the game's: NPCTalkNoPause, from the starter's place), each dialog's copied from. */
const BASE_ROW = "Npc_Hylia_001_Adult_D_T";
/** The game's event settings table. */
const EVENT_SETTINGS = "RSDB/EventSetting.Product.111.rstbl.byml.zs";
/** The game's table of what each event's flow uses (its sub-flows, loaded with it), a row by EventSetting row: an event
 *  without one does not start. Each dialog's is the base talk's, its flow being made of the base's. */
const EVENT_INFO = "RSDB/GameAnalyzedEventInfo.Product.111.rstbl.byml.zs";

/** The turn to Link a taken character's talk starts with, on a Longshot whose flow patches give no vector: the game's
 *  look-at (`EventTriggerLookAtObject`, Target 2 the player, no actor or instance named, no offset), its head and
 *  shoulders only. */
export const TURN = {
  Target: 2,
  ActorName: "",
  InstanceName: "",
  OffsetBase: 0,
  ResetArriveTransformFixed: false,
} as const;
/** The whole-body turn to Link: the game's own turn (`EventNPCTurnToTarget`, Target 2 the player, its params as the
 *  game's talks give them; its `WorldPos` and `PosOffset` vectors, unused for the player, a flow patch gives on a
 *  Longshot with `BODY_TURN`), `IsConfront` true: it ends facing Link (false stops it some 60 degrees short, seen in
 *  the game). The game's talks turn the character in their shared start (InitTalk's subflow), which a talk of this
 *  mod's, starting at its own events, does not reach. */
export const TURN_BODY = {
  Target: 2,
  IsWaitEnd: true,
  FaceControlType: 1,
  IsConfront: true,
  ActorName: "",
  InstanceName: "",
  WorldPos: [0, 0, 0],
  PosOffset: [0, 0, 0],
  Direction: 0,
  OffsetBase: 0,
  LookingControllerName: "",
  LookIKParameterVariationName: "",
  IsReleaseThreaten: false,
  EnableAutomaticallyPlayWaitASAfterTurn: true,
} as const;
/** Longshot's feature that lets a flow patch give a vector param (`TURN_BODY`'s). */
export const BODY_TURN = "content.patch.vector";

/** The EventSetting a dialog's talk is (what an actor's schedule names in its OnPlayerTalk). */
export const eventName = (row: string): string =>
  `Work/Event/EventSetting/${row}.engine__event__EventSettingParam.gyml`;

/** A quest's step in the game's quest log: the challenge and the step's value its talk moves it to (the game's own
 *  challenge action, its banner shown). */
export type LogStep = { readonly challenge: string; readonly step: string };

/** The talks of the NPCs with a dialog: the message file, the flags, each dialog's flow and its EventSetting row.
 *  `fees`: the rupees a round of its minigame costs, by NPC (a question's yes checks Link has them). `logged`: a
 *  step's (`<quest>/<step>`) place in the game's quest log, when its quest is in it: its trigger's talk moves the
 *  challenge on after its lines. Gives the EventSetting row each NPC talks through, by NPC. */
export function declareDialogs(
  dialogs: readonly Dialog[],
  fees: { readonly [npc: string]: number } = {},
  logged: (step: string) => LogStep | undefined = () => undefined,
  sales: { readonly [npc: string]: Sale } = {},
  gameItem: (item: string) => string = (item) => item,
  prizes: { readonly [minigame: string]: readonly Prize[] } = {},
  turning: ReadonlySet<string> = new Set(),
  body = false,
): { [npc: string]: string } {
  if (!dialogs.length) return {};
  const all = numbered(dialogs);
  const labels: { [label: string]: string | { readonly [l: string]: string } } = {};
  // (each question's answers, numbered through the file in a row: the dialogs' by trigger, then the sales')
  let answered = 0;
  const answer = (texts: readonly Localized[]): number => {
    texts.forEach((x, i) => (labels[names.answer(answered + 1 + i)] = x));
    answered += texts.length;
    return answered - texts.length + 1;
  };
  const answers = new Map<number, number>();
  for (const { dialog, triggers } of all) {
    for (const { k, t } of triggers) {
      spoken(t).forEach((q, i) => (labels[names.label(dialog, t, i)] = q.text));
      if (t.ask) answers.set(k, answer([t.ask.yes, t.ask.no]));
    }
  }
  // (the keepers' sales, their labels in the file too: their lines name the file once it is made)
  const FILE = "\u0000file";
  const built = new Map(
    all
      .filter(({ dialog }) => sales[dialog.npc])
      .map(({ dialog }) => [dialog.npc, saleOps(sales[dialog.npc], FILE, labels, answer)]),
  );
  // ("EventFlowMsg/<word>_Talk.msbt": a line is "<file without .msbt>:<label>")
  const file = messages({ file: "EventFlowMsg/Talk.msbt", labels }).replace(/\.msbt$/, "");
  // ("EventFlowMsg/<word>_Talk": the campaign's word names its flows and rows as its other game names: the NPCs
  // submod names its copies' talk by it, `talkRow`)
  const word = file.slice("EventFlowMsg/".length, -"_Talk".length);
  flag({ id: names.quiet, kind: "bool" });
  const rows: { [npc: string]: string } = {};
  // (each dialog's talk, the triggers said when Link talks; and where some trigger is said only when Link shows the NPC
  // an item (`when.shown`), its show: a flow and row of its own, the event the NPC's copy plays when shown it (the
  // NPCs submod: its ShowItemReplaceEventParam), its own done flag)
  for (const { d, dialog, triggers: every } of all) {
    const shown = every.filter(({ t }) => t.when.shown !== undefined);
    flow(
      d,
      dialog,
      every.filter(({ t }) => t.when.shown === undefined),
      names.done(d),
      talkRow(dialog.npc),
      true,
    );
    if (shown.length) flow(d, dialog, shown, names.shownDone(d), showRow(dialog.npc), false);
    rows[dialog.npc] = talkRow(dialog.npc);
  }
  return rows;

  function flow(
    d: number,
    dialog: Dialog,
    triggers: { k: number; t: Trigger }[],
    done: string,
    name: string,
    talk: boolean,
  ): void {
    flag({ id: done, kind: "bool" });
    // (each op names only events of the flow or ops before it: the end of a talk with nothing to say, the done, each
    // trigger's lines from the last, its check before the next trigger's, the entry point last)
    // (a keeper's shop: its sale after whatever the talk said, or at once when it had nothing to say)
    const sale = talk ? built.get(dialog.npc) : undefined;
    for (const op of sale?.ops ?? []) {
      const p = op.op === "action" ? (op.params as { MessageId?: unknown } | undefined) : undefined;
      if (p && typeof p.MessageId === "string") p.MessageId = p.MessageId.replace(FILE, file);
    }
    const ops: ContentPatchFlowOp[] = [
      ...(sale?.ops ?? []),
      setFlag("Quiet", names.quiet, sale?.start),
      setFlag(`E${d}`, done, sale?.start),
    ];
    const asks = triggers.filter(({ t }) => t.ask);
    const fee = fees[dialog.npc] ?? 0;
    if (asks.length) {
      flag({ id: names.off(d), kind: "bool" });
      ops.push(setFlag(`O${d}`, names.off(d)));
      ops.push({ op: "actor", id: "Ask", actor: "GameSystemActor", queries: ["EventQueryTalkChoice2"] });
      if (fee > 0) ops.push({ op: "actor", id: "Purse", actor: "PouchSystemActor", queries: ["EventQueryHasRuppe"] });
    }
    if (triggers.some(({ t }) => t.when.step !== undefined && logged(t.when.step))) {
      ops.push({
        op: "actor",
        id: "Log",
        actor: "ChallengeSystemActor",
        actions: ["EventExecuteProgressChallengeStep"],
      });
    }
    // (lines `from`..`to` of a trigger said in turn, the last going on to `end`, each its flag then its words: the
    // first one's flag's id, `end` when there are none)
    const say = (
      k: number,
      t: (typeof triggers)[number]["t"],
      lines: readonly Inquiry[],
      from: number,
      end: string,
      extra: (i: number) => object = () => ({}),
    ): string => {
      const last = from + lines.length - 1;
      for (let i = last; i >= from; i--) {
        const q = lines[i - from];
        flag({ id: names.line(k, i), kind: "bool" });
        ops.push({
          op: "action",
          id: `T${k}n${i}`,
          actor: "Npc_EventStarter",
          action: "EventTalk",
          params: {
            ...TALK,
            IsCloseDialog: i === last,
            ASName: q.animation ?? "",
            MessageId: `${file}:${names.label(dialog, t, i)}`,
            ...extra(i),
          },
          next: i === last ? end : `L${k}n${i + 1}`,
        });
        ops.push(setFlag(`L${k}n${i}`, names.line(k, i), `T${k}n${i}`));
      }
      return lines.length ? `L${k}n${from}` : end;
    };
    let next = "Quiet";
    for (const { k, t } of triggers) {
      flag({ id: names.say(k), kind: "bool" });
      let end = `E${d}`;
      // (a quest's step: the game's quest log moved on after the lines, its banner shown, then the done flag)
      const log = t.when.step !== undefined ? logged(t.when.step) : undefined;
      if (log) {
        ops.push({
          op: "action",
          id: `C${k}`,
          actor: "ChallengeSystemActor",
          action: "EventExecuteProgressChallengeStep",
          params: {
            ChallengeName: log.challenge,
            StepName: log.step,
            IsIgnoreChallengeProgressUI: false,
            IsIgnoreCompletedChallenge: true,
            IsWaitEnd: true,
          },
          next: end,
        });
        end = `C${k}`;
      }
      // (its rupees, given in the talk on the way to what follows the lines (`end`, or yes's): each rupee in the game's
      // item-get scene, Dm_SY_GetInEvent's GetInEvent_NotTurn, as the game's talks call it, the NPC facing Link)
      const paid = (to: string): string => {
        // (the items first, then the rupees: each a game name in the item-get scene)
        // (a minigame's prize its win owes (`when.won`): given after the trigger's own gifts, in the same scene)
        const prize = prizeOf(t, prizes);
        const pieces = [
          ...t.does.gives.flatMap((g) => (g.item ? [gameItem(g.item)] : [])),
          ...(prize?.item ? [gameItem(prize.item)] : []),
          ...rupeePieces(rupeesOf(t) + (prize?.rupees ?? 0)),
        ];
        let next = to;
        for (let j = pieces.length - 1; j >= 0; j--) {
          ops.push({
            op: "subflow",
            id: `G${k}r${j}`,
            flowchart: "Dm_SY_GetInEvent",
            entry: "GetInEvent_NotTurn",
            params: {
              Target: 3,
              NpcInstanceName: "",
              ASName: "Wait",
              Npc_EventStarter: { actor: "Npc_EventStarter" },
              ActorName: pieces[j],
              NpcActorName: "Npc_EventStarter",
            },
            next,
          });
          next = `G${k}r${j}`;
        }
        return next;
      };
      let question = (_: number): object => ({});
      if (t.ask) {
        // (from the end: the lines for no and for a light purse, the fee's check, the answer's, then the question)
        const n = t.inquiries.length;
        const declined = say(k, t, t.ask.declined, n, `O${d}`);
        const short = say(k, t, t.ask.short, n + t.ask.declined.length, `O${d}`);
        // (yes goes on as a talk with no question does: its gifts, then its step in the game's quest log, then done)
        let yes = paid(end);
        // (a question on a quest step is the step's: what it needs is its price, all there or the trigger is not said;
        // the fee is a round's, and a round follows no step's yes)
        if (fee > 0 && t.when.step === undefined) {
          ops.push({
            op: "switch",
            id: `P${k}`,
            actor: "PouchSystemActor",
            query: "EventQueryHasRuppe",
            params: { Value: fee },
            cases: [yes, short],
          });
          yes = `P${k}`;
        }
        ops.push({
          op: "switch",
          id: `A${k}`,
          actor: "GameSystemActor",
          query: "EventQueryTalkChoice2",
          cases: [yes, declined],
        });
        end = `A${k}`;
        const label = answers.get(k)!;
        question = (i) =>
          i === n - 1 ? { IsCloseDialog: true, ChoiceNumber: 2, ChoiceLabel1: label, ChoiceLabel2: label + 1 } : {};
      } else end = paid(end);
      say(k, t, t.inquiries, 0, end, question);
      ops.push({ op: "branch", id: `S${k}`, before: next, flag: `:${names.say(k)}`, then: `L${k}n0` });
      next = `S${k}`;
    }
    // (a character of the game's taken (`turning`): its talk starts with it turning to Link, as the game's own talks
    // do: its whole body (`body`: Npc_EventStarter's EventNPCTurnToTarget, Target 2, the player), else its head and
    // shoulders (EventTriggerLookAtObject) on a Longshot without vector params; its copy's talk not being there to)
    if (talk && turning.has(dialog.npc)) {
      const action = body ? "EventNPCTurnToTarget" : "EventTriggerLookAtObject";
      ops.push({ op: "actor", id: "Turner", actor: "Npc_EventStarter", actions: [action] });
      ops.push({
        op: "action",
        id: "Turn",
        actor: "Npc_EventStarter",
        action,
        params: body ? TURN_BODY : TURN,
        next,
      } as ContentPatchFlowOp);
      next = "Turn";
    }
    ops.push({ op: "entry", id: "Start", entry: "Talk", to: next });
    if (!name.startsWith(`${word}_`))
      throw new Error(`${name}: the NPCs' copies name a talk of another mod than the one making it (${word})`);
    patch({
      target: `Event/EventFlow/${name}.bfevfl.zs`,
      from: `Event/EventFlow/${BASE}.bfevfl.zs`,
      description: `${dialog.npc}'s ${talk ? "talk" : "show"}`,
      flow: ops,
    });
    patch({
      target: EVENT_SETTINGS,
      description: `${dialog.npc}'s ${talk ? "talk" : "show"}`,
      rows: [{ op: "add", key: name, from: BASE_ROW, set: { FlowchartFileName: `Work/Event/EventFlow/${name}.evfc` } }],
    });
    patch({
      target: EVENT_INFO,
      description: `${dialog.npc}'s ${talk ? "talk" : "show"}`,
      rows: [{ op: "add", key: name, from: BASE_ROW }],
    });
  }
}
