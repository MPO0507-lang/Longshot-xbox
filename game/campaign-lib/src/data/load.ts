// The runtime's read of the campaign's data: every JSON file of the folders at once (files.text settles at a later
// frame, so one by one would hold the entry a frame a file), then each system reads them through `read(file)`.
// The campaign's own settings are read with them (read.ts `readSettings`: its formats' prefix).

import files from "./files.ts";
import { readSettings, settingsFile } from "./read.ts";

export async function loadData(dirs: readonly string[]): Promise<(file: string) => string> {
  // (the campaign's own settings first: its formats' prefix, which every file read after is checked against. None
  // with no campaign, or in a campaign that has no settings)
  const settings = settingsFile();
  readSettings(files.exists(settings) ? await files.text(settings) : null);
  const all = dirs.flatMap((d) => files.list(d).filter((f) => f.endsWith(".json")));
  const texts = new Map(await Promise.all(all.map(async (f) => [f, await files.text(f)] as const)));
  return (file) => {
    const t = texts.get(file);
    if (t === undefined) throw new Error(`${file}: not read (its folder is not one of loadData's)`);
    return t;
  };
}
