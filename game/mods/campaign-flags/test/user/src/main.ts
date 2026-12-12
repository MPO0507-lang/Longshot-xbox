// What the test asks (the event "local/driver:do"), done through the shared client or the flags mod's own exports,
// and answered (this mod's event "said"): each write's answer (what it returned, or the error it threw), then the
// flags read, as this mod's copy has them now.
import { event, load } from "longshot/mods";

import {
  flagsKept,
  flagsReady,
  getFlag,
  setFlag,
  setGameFlag,
  watchFlag,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";

type Ask = {
  /** Flags set through the client, in order. */
  readonly set?: readonly (readonly [name: string, value: number])[];
  /** Flags set through the flags mod's export, as a mod without the client calls it. */
  readonly call?: readonly (readonly [name: string, value: number])[];
  /** The game's flags set through the client (setGameFlag), in order. */
  readonly setGame?: readonly (readonly [name: string, value: number])[];
  /** Flags watched from now (watchFlag): each change said as this mod's event "watched". */
  readonly watch?: readonly string[];
  /** Flags read through the client after the writes. */
  readonly read?: readonly string[];
};

const FLAGS = "system/campaign-flags";
const said = event<{ ready: boolean; kept: (boolean | string)[]; values: number[]; flags: boolean }>("said");
const watched = event<{ name: string; value: number }>("watched");

event<Ask>("local/driver:do").on(async (ask) => {
  const kept: (boolean | string)[] = [];
  for (const [name, value] of ask.set ?? []) {
    try {
      kept.push(setFlag(name, value));
    } catch (e: unknown) {
      kept.push(String(e));
    }
  }
  for (const [name, value] of ask.setGame ?? []) {
    try {
      kept.push(setGameFlag(name, value));
    } catch (e: unknown) {
      kept.push(String(e));
    }
  }
  for (const name of ask.watch ?? []) watchFlag(name, (value) => watched.emit({ name, value }));
  const lib = (await load(FLAGS)) as { set(name: string, value: number): Promise<boolean> } | null;
  for (const [name, value] of ask.call ?? [])
    kept.push(lib ? await lib.set(name, value).catch((e: unknown) => String(e)) : "not running");
  said.emit({ ready: flagsReady(), kept, values: (ask.read ?? []).map(getFlag), flags: flagsKept() });
});
