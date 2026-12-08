// The achievements' pop-up (a HUD root, as one or more are earned) and their page in the Mods tab (the game lists the
// alerts' switch above it, as it does every mod's settings): how many are unlocked, and every achievement, each with
// its icon (images/<id>.png once unlocked, images/<id>_locked.png before), its title, its description and the day it
// was earned. Only the rows on screen are made (the kit's List), so the page shows at most a screenful of icons.

import { Box, Image, List, Text, styles } from "longshot/ui";
import { Note, Page as KitPage, PageBody, Section } from "longshot/ui/kit";
import { ACHIEVEMENTS } from "./list.ts";
import type { Achievement } from "./list.ts";

const ROW = 72;   // (a row's height, virtual px: the List places rows by it)

const s = styles({
  toast: {
    flexDirection: "column", gap: 8, padding: 16, borderRadius: 14, background: "#101010d0",
    minSize: { width: 360 }, maxSize: { width: 520 },
    enter: { opacity: 0, translate: { x: 40 }, duration: 0.25 }, exit: { opacity: 0, duration: 0.5 },
  },
  toastRow: { flexDirection: "row", alignItems: "center", gap: 12 },
  toastIcon: { size: { width: 48, height: 48 } },
  toastHead: { fontSize: 16, color: "#c8c8c8" },
  toastTitle: { fontSize: 24, fontWeight: "bold", color: "#ffffff" },
  row: { flexDirection: "row", alignItems: "center", gap: 16, size: { height: ROW } },
  icon: { size: { width: 56, height: 56 } },
  text: { flexDirection: "column", flexGrow: 1, flexShrink: 1, minSize: { width: 0 } },
  title: { fontSize: "$text.large", fontWeight: "bold" },
  locked: { fontSize: "$text.large", color: "$muted" },
  description: { color: "$muted" },
  when: { color: "$muted", textWrapMode: "noWrap" },
  list: { size: { height: 640 } },
});

/** An icon's file: unlocked or not. */
export const iconOf = (id: string, on: boolean) => `images/${id}${on ? "" : "_locked"}.png`;

/** The pop-up: each achievement just earned with its icon, or one line for more than `rows` at once. */
export function Toast({ earned, rows }: { earned: Achievement[]; rows: number }) {
  if (earned.length > rows) {
    return (
      <Box style={s.toast}>
        <Text style={s.toastTitle}>{`${earned.length} achievements unlocked`}</Text>
      </Box>
    );
  }
  return (
    <Box style={s.toast}>
      {earned.map((a) => (
        <Box key={a.id} style={s.toastRow}>
          <Image src={iconOf(a.id, true)} style={s.toastIcon} />
          <Box style={s.text}>
            <Text style={s.toastHead}>Achievement unlocked</Text>
            <Text style={s.toastTitle} maxLines={1}>{a.title}</Text>
          </Box>
        </Box>
      ))}
    </Box>
  );
}

function Row({ a, at }: { a: Achievement; at: string | undefined }) {
  const on = at !== undefined;
  return (
    <Box style={s.row}>
      <Image src={iconOf(a.id, on)} style={s.icon} />
      <Box style={s.text}>
        <Text style={on ? s.title : s.locked} maxLines={1}>{a.title}</Text>
        <Text style={s.description} maxLines={1}>{a.description}</Text>
      </Box>
      {on ? <Text style={s.when}>{at.slice(0, 10)}</Text> : null}
    </Box>
  );
}

/** The mod's page in the Mods tab. */
export function Page({ unlocked, paused }: { unlocked: Record<string, string>; paused: boolean }) {
  const count = ACHIEVEMENTS.filter((a) => unlocked[a.id] !== undefined).length;
  return (
    <KitPage>
      <PageBody>
        <Section title={`${count} of ${ACHIEVEMENTS.length} unlocked`}>
          {paused
            ? <Note tone="danger">Enable cheats was on in this run: none unlock until the game starts again.</Note>
            : null}
          <List items={ACHIEVEMENTS as Achievement[]} itemSize={ROW} keyOf={(a) => a.id} style={s.list}
            render={(a) => <Row a={a} at={unlocked[a.id]} />} />
        </Section>
      </PageBody>
    </KitPage>
  );
}
