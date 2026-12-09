// The items' models (a tier's mesh, its flames), read once each and one at a time: gfx reads at most 4 of a mod's
// models at once (other systems read theirs too), so a read the limit refuses waits a frame and asks again.

import gfx from "longshot/gfx";
import { nextFrame } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/frames.js";

export type Model = Awaited<ReturnType<typeof gfx.model>>;

const read = new Map<string, Promise<Model>>();
let queue: Promise<unknown> = Promise.resolve();

async function readOne(path: string): Promise<Model> {
  for (let tries = 0; ; tries++) {
    try {
      return await gfx.model(path);
    } catch (e) {
      // (the mod's other reads in flight: wait for a frame, up to some seconds)
      if (!/LimitError|being read already/.test(String(e)) || tries > 600) throw e;
      await nextFrame();
    }
  }
}

/** The model of `path`, read once: every caller gets the same read. */
export function modelOf(path: string): Promise<Model> {
  let p = read.get(path);
  if (!p) {
    p = queue.then(() => readOne(path));
    queue = p.catch(() => undefined);
    read.set(path, p);
  }
  return p;
}
