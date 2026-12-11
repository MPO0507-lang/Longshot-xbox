// The quests' challenges: each quest whose steps have their `log` is a challenge of the game's, listed in its
// quest log (game/campaign-lib/src/quests/challenge.ts): a row of the game's Challenge table copied from one of its side events that
// is listed (`SubEvent_GetMelodySun`) with the quest's kind and steps, the progress flag's values, and the texts in every
// language's archive, and its entry in the log's own list. A step's talk moves it on through the game's challenge action
// (the dialogs submod's content.ts); the runtime keeps the flag after a load (src/log.ts).

import { patch } from "longshot/content";
import * as log from "longshot/log";

import type { Localized } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { hash } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/names.js";
import {
  COMPLETE,
  NOT_READY,
  READY,
  challengeFlag,
  challengeName,
  challengeValues,
  logged,
  stepValue,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/challenge.js";
import type { Quest } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";

const CHALLENGES = "RSDB/Challenge.Product.111.rstbl.byml.zs";
const FLAGS = "GameData/GameDataList.Product.110.byml.zs";
/** The quest log's own list (a member of the game's Bootup pack): the challenges it shows, each with its place on the
 *  tapestry and the camera that looks at it. A challenge not in it is never shown. */
const MENU = "Game/UI/ChallengeMenu/ChallengeMenuTable/ChallengeMenuTable.game__ui__ChallengeMenuTable.bgyml";
/** The challenges the game's log lists (its table's 20 entries). It holds no more: one added past them crashed the game
 *  as it started (2026-12-03, with a third added), so a quest takes the place of one of the game's own. */
const MENU_SLOTS = 20;
/** A listed side event of one step, no safety setting and no character: the row copied. */
const BASE = "SubEvent_GetMelodySun";
const row = (name: string): string => `Work/Challenge/${name}.game__challenge__Challenge.gyml`;

/** Each language archive of the game, and the language codes its text is read in, in order: the archive's own region
 *  where the data writes one (`pt-BR`, `fr-CA`, `zh-TW`), then the language alone. */
export const ARCHIVES: readonly (readonly [string, readonly string[]])[] = [
  ["USen", ["en-US", "en"]],
  ["EUen", ["en-GB", "en"]],
  ["USfr", ["fr-CA", "fr"]],
  ["EUfr", ["fr-FR", "fr"]],
  ["USes", ["es-MX", "es"]],
  ["EUes", ["es-ES", "es"]],
  ["EUde", ["de-DE", "de"]],
  ["EUit", ["it-IT", "it"]],
  ["EUnl", ["nl-NL", "nl"]],
  ["EUpl", ["pl-PL", "pl"]],
  ["EUru", ["ru-RU", "ru"]],
  ["USpt", ["pt-BR", "pt"]],
  ["JPja", ["ja-JP", "ja"]],
  ["KRko", ["ko-KR", "ko"]],
  ["CNzh", ["zh-CN", "zh"]],
  ["TWzh", ["zh-TW", "zh"]],
];

/** A text in an archive's languages: the first of them it has, else English, else its first. */
export function inLanguage(t: Localized, languages: readonly string[]): string {
  if (typeof t === "string") return t;
  for (const l of languages) if (t[l] !== undefined) return t[l];
  return t.en ?? Object.values(t)[0] ?? "";
}

/** A text as a message file holds it: a brace written twice. */
const msbt = (s: string): string => s.replace(/\{/g, "{{").replace(/\}/g, "}}");

const step = (name: string) => ({
  Name: name,
  DestinationPoint: [],
  ForceProgressGameData: "",
  IsBossBattle: false,
  IsMiniGame: false,
  IsNotChangeAdventureLog: false,
  IsStopEggHatchTimer: false,
  Participants: [],
  ReplaceGameSafetySetting: "",
  SheikahCameraTarget: [],
});

/** Declares each logged quest's challenge; gives their names by quest id. */
export function declareChallenges(quests: readonly Quest[]): { [quest: string]: string } {
  const made: { [quest: string]: string } = {};
  let slot = 0;
  for (const q of quests) {
    if (!logged(q)) {
      log.info(`quests: ${q.id} has steps without a log: not in the game's quest log`);
      continue;
    }
    if (slot >= MENU_SLOTS) {
      log.warn(`quests: ${q.id}: the game's quest log lists ${MENU_SLOTS} challenges at most: not in it`);
      continue;
    }
    const entry = MENU_SLOTS - 1 - slot++;
    const name = challengeName(q);
    const description = `${q.id} in the quest log`;
    patch({
      target: CHALLENGES,
      description,
      rows: [
        {
          op: "add",
          key: row(name),
          from: row(BASE),
          set: {
            Category: hash(q.kind === "main" ? "Main" : "Sub"),
            Steps: [READY, ...q.steps.map(stepValue)].map(step),
          },
        },
      ],
    });
    patch({
      target: FLAGS,
      description,
      flags: [{ op: "add", name: challengeFlag(q), kind: "enum", values: challengeValues(q), default: NOT_READY }],
    });
    // (its entry in the log's list, in the place of one of the game's own from the last (the game's challenges are
    // never in a campaign's playthrough): the base's place and camera (a main quest's entry names no category, a side
    // event's the Sub one); the values that are 0 left out, as the game's entries leave them)
    patch({
      target: MENU,
      description,
      // (the game's entry taken out and the quest's put in at its place: a `set` over it kept the game's own keys, its
      // category among them, and the main quest was in none of the log's lists)
      ops: [
        { op: "remove", path: `ChallengeMenuParamArray/${entry}` },
        {
          op: "add",
          path: `ChallengeMenuParamArray/${entry}`,
          value: {
            ActorPos: { X: 0.21928, Y: -0.30801 },
            CameraFovy: 22.5,
            CameraPosOffset: { X: -0.262, Y: 0.105 },
            ...(q.kind === "main" ? {} : { Category: hash("Sub") }),
            ChallengeShort: name,
            IsSingleChallenge: true,
          },
        },
      ],
    });
    const last = q.steps[q.steps.length - 1];
    for (const [archive, language] of ARCHIVES) {
      const texts = [
        { op: "set" as const, label: "Name", text: msbt(inLanguage(q.name, language)) },
        ...q.steps.flatMap((s) => [
          { op: "set" as const, label: stepValue(s), text: msbt(inLanguage(s.log!.text, language)) },
          ...(s.log!.next
            ? [
                {
                  op: "set" as const,
                  label: `${stepValue(s)}_NextAction`,
                  text: msbt(inLanguage(s.log!.next, language)),
                },
              ]
            : []),
        ]),
        { op: "set" as const, label: COMPLETE, text: msbt(inLanguage(last.log!.text, language)) },
      ];
      patch({
        target: `Mals/${archive}.Product.110.sarc.zs`,
        file: `ChallengeMsg/Info_${name}.msbt`,
        create: true,
        description,
        texts,
      });
    }
    made[q.id] = name;
  }
  return made;
}
