// The debug page's Talks: each NPC, where its day has it now, and Talk (what talking to it does: its quests' steps, a
// round of its minigame, what it says; a keeper's shop sells in the game's talk only), as the game's talk would; and for
// an item it answers shown (its dialog's `when.shown`), Show (what the game's show of it before the NPC does). (Its
// look and its spot against the ground: the NPCs submod's own debug page.) Its texts are the mod's strings
// (strings/<lang>.json, in the menu's language); the NPCs' names and words are the campaign's data.

import { t } from "longshot/i18n";
import { Text, useGame, useState } from "longshot/ui";
import { Button, Grid, Section } from "longshot/ui/kit";

import type { Npc } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/npc.js";
import { whereNow } from "../vendor/@longshot/campaign-lib@0.1.0/dist/npcs/present.js";

const en = (t: string | { readonly [l: string]: string }): string => (typeof t === "string" ? t : t.en);

type Talks = {
  talk: (npc: Npc) => string;
  show: (npc: Npc, item: string) => string;
  shown: (npc: Npc) => readonly string[];
};

function TalkRow({ npc, talk, show, shown }: { npc: Npc } & Talks) {
  const where = useGame(() => whereNow(npc));
  const [said, setSaid] = useState("");
  return (
    <>
      <Text>{en(npc.name)}</Text>
      <Text>{where ? t("where", { map: where.map ?? t("nowhere"), doing: where.doing }) : t("noClock")}</Text>
      <Button label={t("talk", { npc: npc.id })} onPress={() => setSaid(talk(npc))}>
        {t("talk", { npc: npc.id })}
      </Button>
      <Text>{said}</Text>
      {shown(npc).flatMap((item) => [
        <Text key={`${item}-a`}>{""}</Text>,
        <Text key={`${item}-b`}>{""}</Text>,
        <Button key={item} label={t("show", { item, npc: npc.id })} onPress={() => setSaid(show(npc, item))}>
          {t("show", { item, npc: npc.id })}
        </Button>,
        <Text key={`${item}-c`}>{""}</Text>,
      ])}
    </>
  );
}

export function TalksPage({ npcs, talk, show, shown }: { npcs: readonly Npc[] } & Talks) {
  return (
    <Section title={t("talks")}>
      {npcs.length ? (
        <Grid columns={4} gap={8}>
          {npcs.map((n) => (
            <TalkRow key={n.id} npc={n} talk={talk} show={show} shown={shown} />
          ))}
        </Grid>
      ) : (
        <Text>{t("noNpcs")}</Text>
      )}
    </Section>
  );
}
