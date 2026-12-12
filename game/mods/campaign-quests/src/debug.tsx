// The debug page's quests: each one's progress, its next step (who, what it still needs) and Reset.

import { Text, useGame } from "longshot/ui";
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
    const why = step ? stillNeeds(campaign, quest, step) : null;
    return [
      stepsDone(quest),
      step ? `next: ${step.id} at ${step.npc ?? "(by itself)"}${why ? `, ${why}` : ", ready"}` : "done",
    ] as const;
  });
  return (
    <>
      <Text>{quest.id}</Text>
      <Text>{`${n} of ${quest.steps.length}`}</Text>
      <Text>{line}</Text>
      <Button label={`Reset ${quest.id}`} onPress={() => resetQuest(quest)}>{`Reset ${quest.id}`}</Button>
    </>
  );
}

export function QuestsPage({ campaign, quests }: { campaign: readonly Item[]; quests: readonly Quest[] }) {
  return (
    <Section title="Quests">
      {quests.length ? (
        <Grid columns={4} gap={8}>
          {quests.map((q) => (
            <QuestRow key={q.id} campaign={campaign} quest={q} />
          ))}
        </Grid>
      ) : (
        <Text>No quests in data/quests.</Text>
      )}
    </Section>
  );
}
