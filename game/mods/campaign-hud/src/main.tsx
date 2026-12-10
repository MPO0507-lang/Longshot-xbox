// The campaign's HUD: its lines over the game, in the top-right corner, one under the other in the order they came,
// each on one line in a dark box (a line laid out with no width of its own wrapped at every letter). `show` is the
// other submods' way to it (game/campaign-lib/src/hud/client.ts's hudLine); a line is the mod's that said it
// (lines.ts).

import * as log from "longshot/log";
import { caller, running } from "longshot/mods";
import { Box, Text, mount, styles, useState } from "longshot/ui";
import { Column } from "longshot/ui/kit";

import { MOST_LINES, linesNow, setLine } from "./lines.ts";

let version = 0;
/** The drawn lines told of a change (set once mounted). */
let redraw: ((v: number) => void) | null = null;
let full = false;

const s = styles({
  // (64 px down from the corner: the pause menu keeps the game's HUD up, its rupees in that corner)
  lines: { padding: { top: 64 } },
  line: { background: "#000000a0", padding: { left: 14, right: 14, top: 6, bottom: 6 }, borderRadius: 8 },
  text: { color: "#ffffff", fontSize: "$text.large", textWrapMode: "noWrap" },
});

/** The calling mod's line `id` shown (its text), or taken away (null). */
export async function show(id: string, text: string | null): Promise<void> {
  // (the caller is known only while the export's own call runs: read before anything waits)
  const mod = caller() ?? "";
  const did = setLine(mod, id, text, running);
  if (did === "full" && !full) {
    full = true;
    log.warn(`hud: ${MOST_LINES} lines are shown already: ${mod || "a mod"}'s "${String(id)}" is not`);
  }
  if (did !== "changed") return;
  version++;
  redraw?.(version);
}

function Lines() {
  const [, set] = useState(version);
  redraw = set;
  return (
    <Column gap={6} align="end" style={s.lines}>
      {linesNow().map((line) => (
        <Box key={line.key} style={s.line}>
          <Text style={s.text}>{line.text}</Text>
        </Box>
      ))}
    </Column>
  );
}

// (its name in the Mods tab's HUD layout: no campaign's name, the mod is any campaign's. The played campaign's own
// title is not a mod's to read: Longshot gives it to the system's host alone)
mount(<Lines />, { surface: "hud", region: "top-right", margin: 24, id: "lines", title: "Campaign" });
log.info("hud: started");
