// The debug page "Quests": each quest's progress, its next step (who, what it still needs) and Reset. Its texts are the
// mod's strings (strings/<lang>.json, in the menu's language); what a step still needs is the shared runtime's own line
// (stillNeeds), as the log says it.

import { t } from "longshot/i18n";
import { Scroll, Text, Window, mount, useGame, useState } from "longshot/ui";
import { Button, Grid, Section } from "longshot/ui/kit";

import type { Item } from "../vendor/@longshot/campaign-lib@0.1.0/dist/items/item.js";
import type { Quest } from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/quest.js";
import {
  nextStep,
  resetQuest,
  stepsDone,
  stillNeeds,
} from "../vendor/@longshot/campaign-lib@0.1.0/dist/quests/runtime.js";

function QuestRow({ campaign, quest }: { campaign: readonly Item[]; quest: Quest }) {
  const [n, line] = useGame(() => {
    const step = nextStep(quest);
    if (!step) return [stepsDone(quest), t("done")] as const;
    const why = stillNeeds(campaign, quest, step);
    const next = t("next", { step: step.id, who: step.npc ?? t("byItself") });
    return [stepsDone(quest), why ? t("waiting", { next, why }) : t("ready", { next })] as const;
  });
  const reset = t("reset", { quest: quest.id });
  return (
    <>
      <Text>{quest.id}</Text>
      <Text>{t("progress", { n, of: quest.steps.length })}</Text>
      <Text>{line}</Text>
      <Button label={reset} onPress={() => resetQuest(quest)}>
        {reset}
      </Button>
    </>
  );
}

export function QuestsPage({ campaign, quests }: { campaign: readonly Item[]; quests: readonly Quest[] }) {
  return (
    <Section title={t("title")}>
      {quests.length ? (
        <Grid columns={4} gap={8}>
          {quests.map((q) => (
            <QuestRow key={q.id} campaign={campaign} quest={q} />
          ))}
        </Grid>
      ) : (
        <Text>{t("noQuests")}</Text>
      )}
    </Section>
  );
}

/** The page mounted on the debug surface (ui.md, "A debug page"): its contents drawn only while it is open. */
export function mountDebug(campaign: readonly Item[], quests: readonly Quest[]): void {
  function Debug() {
    const [open, setOpen] = useState(false);
    return (
      <Window title={t("title")} onOpen={() => setOpen(true)} onClose={() => setOpen(false)}>
        {open ? (
          <Scroll>
            <QuestsPage campaign={campaign} quests={quests} />
          </Scroll>
        ) : null}
      </Window>
    );
  }
  mount(<Debug />, { surface: "debug" });
}
