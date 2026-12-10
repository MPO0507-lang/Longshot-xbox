// The game's quest log under the campaign's name: each label of the game's that names the Threads of Time (its menu's
// tab, the button guide's title, the banner's "open" guide, Navi's reference) set to the text the played campaign gives
// in its data, `quest-log/quest-log.json` ("flame.quest-log/1": README.md; read and checked by labels.ts). With no
// campaign played, or a campaign that has no such file, nothing is renamed: the game's quest log keeps its own name.

import { text } from "longshot/content";
import files from "longshot/files";

import { anchoredAtData, settingsRead } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";

import { FILE, type Label, readLabels } from "./labels.ts";

anchoredAtData();

/** The campaign's labels: none with no campaign (this mod's anchored folder resolves to nothing) or no file. */
export function labels(): Label[] {
  let raw: string;
  try {
    if (!files.exists(FILE)) return [];
    // (the campaign's own settings first: its formats' prefix, which the file's format may have)
    settingsRead();
    raw = files.textSync(FILE);
  } catch (e) {
    // (Longshot's error for an anchored read with no campaign played)
    if ((e as { name?: string }).name === "ContextError") return [];
    throw e;
  }
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch (e) {
    throw new Error(`${FILE}: not JSON: ${String(e)}`);
  }
  return readLabels(value);
}

for (const r of labels()) text(r);
