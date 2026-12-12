// The debug page's flags: the flags of the campaign's own that the data the entry reads names (an upgrade's or an
// offer's `requires`, a quest's, a talk's, a minigame's, an encounter's, a pickup's), each with its value in this
// playthrough and a switch to set or clear it, so each step can be tried at once. A flag only a map, a scene or the
// finale names is not listed: the entry does not read those.

import { Text, useGame } from "longshot/ui";
import { Button, Grid, Section } from "longshot/ui/kit";

import { getFlag, setFlag } from "../../vendor/@longshot/campaign-lib@0.1.0/dist/flags/client.js";

function FlagRow({ name }: { name: string }) {
  const v = useGame(() => getFlag(name));
  return (
    <>
      <Text>{name}</Text>
      <Text>{String(v)}</Text>
      <Button
        label={`${v ? "Clear" : "Set"} ${name}`}
        onPress={() => setFlag(name, v ? 0 : 1)}
      >{`${v ? "Clear" : "Set"} ${name}`}</Button>
    </>
  );
}

export function FlagsPage({ names }: { names: readonly string[] }) {
  return (
    <Section title="Flags">
      {names.length ? (
        <Grid columns={3} gap={8}>
          {names.map((n) => (
            <FlagRow key={n} name={n} />
          ))}
        </Grid>
      ) : (
        <Text>No flags named.</Text>
      )}
    </Section>
  );
}
