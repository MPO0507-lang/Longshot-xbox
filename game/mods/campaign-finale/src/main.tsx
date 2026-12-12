// The campaign's finale: the credits that roll once the flag the campaign names is set (credits.tsx), read from the
// campaign's finale (data/finale/<id>: the flag, the credits' pages and colours). What sets the flag is the campaign's
// own (a scene's end, a talk, a quest's last step). Its debug page, "Finale": Roll the credits now, to see a change of
// their pages without playing to the end.

import * as log from "longshot/log";
import { Text, Window, mount, useState } from "longshot/ui";
import { Button, Section } from "longshot/ui/kit";

import { loadData } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/load.js";
import { anchoredAtData, dataDir } from "../vendor/@longshot/campaign-lib@0.1.0/dist/data/read.js";
import { rollCredits, startCredits } from "./credits.tsx";
import { FINALES, readFinale } from "../vendor/@longshot/campaign-lib@0.1.0/dist/finale/finale.js";

anchoredAtData();

const read = await loadData([dataDir(FINALES)]);
const finale = readFinale(read);
if (finale) startCredits(finale);
log.info(
  finale ? `finale: ${finale.id} read, ${finale.credits.pages.length} credits pages; started` : "finale: none; started",
);

function Debug() {
  const [open, setOpen] = useState(false);
  const [said, setSaid] = useState("");
  return (
    <Window title="Finale" onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
      {open ? (
        <Section title="Credits">
          <Text>
            {finale
              ? `${finale.id}: ${finale.credits.pages.length} pages, ${finale.credits.page} s each`
              : "No finale in data/finale."}
          </Text>
          <Button
            label="Roll the credits"
            disabled={!finale}
            onPress={() =>
              setSaid(rollCredits() ? "Rolling: close this page." : "Not now: in play only, and not while they roll.")
            }
          >
            Roll the credits
          </Button>
          <Text>{said}</Text>
        </Section>
      ) : null}
    </Window>
  );
}

mount(<Debug />, { surface: "debug" });
