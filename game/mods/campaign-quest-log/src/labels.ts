// The quest log's labels as a campaign writes them, "quest-log/1" (README.md; a prefix before it or not, as every data
// file's format: "flame.quest-log/1", the campaign's own): each label of the game's that names its quest log, and its
// text by language. Pure: the content module (content.ts) reads the campaign's file and hands its JSON here; a file
// that is not as it should be is refused, naming what is wrong.

import { formatRefused } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/format.js";

/** A label of the game's and its texts by language. */
export type Label = {
  readonly file: string;
  readonly label: string;
  readonly text: { readonly [language: string]: string };
};

/** The campaign's file, in its data folder. */
export const FILE = "quest-log/quest-log.json";
/** The format as Flame of Hope and the examples write it (the toolbox's prefix; "quest-log/1" reads the same). */
export const FORMAT = "flame.quest-log/1";

const LANGUAGE = /^[a-z]{2}(-[A-Z]{2})?$/;
/** A message file of the game's (`LayoutMsg/MenuOverlay_00.msbt`) and a label in it. */
const MSBT = /^[A-Za-z0-9_]+(\/[A-Za-z0-9_]+)*\.msbt$/;
const NAME = /^[A-Za-z0-9_]{1,64}$/;
/** A text's length at most: a challenge's step or its hint, as the game's own quest log words them, fits. */
export const TEXT_MAX = 400;

const fail = (what: string): never => {
  throw new Error(`${FILE}: ${what}`);
};

/** The labels a quest-log file says (its JSON, parsed). Its top may hold a note of the maker's (`x-...`) and name its
 *  JSON Schema (`$schema`); any other key, and anything a label is not, is refused. */
export function readLabels(value: unknown): Label[] {
  if (value === null || typeof value !== "object" || Array.isArray(value)) return fail("wants an object");
  const d = value as { readonly [key: string]: unknown };
  const refused = formatRefused(d.format, "quest-log", 1);
  if (refused) fail(`its format is ${JSON.stringify(d.format)}: ${refused}`);
  for (const k of Object.keys(d))
    if (!["format", "labels", "$schema"].includes(k) && !k.startsWith("x-"))
      fail(`has no field "${k}" (it has format, labels)`);
  if (!Array.isArray(d.labels)) return fail("labels wants a list");
  if (d.labels.length > 16) fail("labels wants at most 16");
  return d.labels.map((l: unknown, i: number) => {
    const at = `labels[${i}]`;
    if (l === null || typeof l !== "object" || Array.isArray(l))
      return fail(`${at} wants { file, label, text: { <language>: <text> } }`);
    const o = l as { readonly [key: string]: unknown };
    for (const k of Object.keys(o))
      if (!["file", "label", "text"].includes(k) && !k.startsWith("x-"))
        fail(`${at} has no field "${k}" (it has file, label, text)`);
    if (typeof o.file !== "string" || !MSBT.test(o.file))
      fail(`${at}.file wants one of the game's message files ("LayoutMsg/MenuOverlay_00.msbt")`);
    if (typeof o.label !== "string" || !NAME.test(o.label))
      fail(`${at}.label wants a label of that file ("ChallengeLog")`);
    const t = o.text;
    if (t === null || typeof t !== "object" || Array.isArray(t))
      return fail(`${at}.text wants its text by language: { "en": ..., "fr": ... }`);
    const text: { [language: string]: string } = {};
    for (const [language, said] of Object.entries(t as { readonly [key: string]: unknown })) {
      if (!LANGUAGE.test(language)) fail(`${at}.text: "${language}" is not a language code ("en", "fr", "pt-BR")`);
      if (typeof said !== "string" || !said || said.length > TEXT_MAX)
        fail(`${at}.text.${language} wants a text of at most ${TEXT_MAX} characters`);
      text[language] = said as string;
    }
    if (!text.en) fail(`${at}.text wants its English text ("en"), the one other languages read`);
    return { file: o.file as string, label: o.label as string, text };
  });
}
