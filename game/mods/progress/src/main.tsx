// The Progress and Collectibles pages, a system mod (system/progress), drawn with longshot/ui in two slots of the Insert
// menu (system/menu's "progress" and "collectibles": the Cheats page's links open them, while the Debug tools are on).
//
// Progress: the story's parts and the side quests, each a section shut by default whose title says whether it is done,
// part done or not done; in it, the whole part's switch (Not done, Part done, Done), then each of its chapters' step
// (the quest log's words), its switches and its chests one by one, and its other flags (where Link is in its maps, a
// room's switches, a fight) to set by hand. Collectibles: how many Gold Skulltulas, pieces of heart and chests are done,
// then each area with them, a row each.
//
// What the pages list is made by the game from the player's own files, once per game version and language, and kept
// in its cache (longshot/progress-host's catalog: made the first time the menu is open with the Debug tools on, so a
// player who never turns them on never pays for it). The pages never poll: they read the state, the catalog and the
// values again when the game says they moved (progressHost's `changed`), and at once after a change of their own.
// TSX, compiled by the game as it loads it.

import { mount, useSyncExternalStore } from "longshot/ui";
import type { UiNode } from "longshot/ui";
import { Checklist, Column, Fact, Link, Note, Section } from "longshot/ui/kit";
import { event } from "longshot/mods";
import * as progress from "longshot/progress-host";
import type { ProgressHostArea, ProgressHostCatalog, ProgressHostValues } from "longshot/progress-host";
import { t } from "longshot/i18n";
import log from "longshot/log";
import {
  SLOTS, areaCount, areaRows, families, familySections, groupTitle, keyOf, partSections, sectionCount, sectionRows,
  stateText, storyRows, totals, wholePick,
} from "./view.ts";
import type { Family, PageSection } from "./view.ts";

/** The menu whose slots the pages fill. */
const MENU = "system/menu";

type State = ReturnType<typeof progress.state>;
interface Now {
  readonly state: State;
  readonly catalog: ProgressHostCatalog | null;
  readonly values: ProgressHostValues | null;
}

let now: Now = { state: progress.state(), catalog: null, values: null };
const heard = new Set<() => void>();
const subscribe = (f: () => void) => {
  heard.add(f);
  return () => {
    heard.delete(f);
  };
};
const snapshot = () => now;

function sameList<T>(a: readonly T[] | undefined, b: readonly T[] | undefined): boolean {
  return a === b || (a !== undefined && b !== undefined && a.length === b.length && a.every((x, i) => x === b[i]));
}

function sameState(a: State, b: State): boolean {
  return a.ready === b.ready && a.reading === b.reading && a.why === b.why && a.play === b.play && a.tools === b.tools;
}

/** The state, the catalog (once it is ready) and the values read; the pages told when any moved. */
function read() {
  let { catalog, values } = now;
  const state = progress.state();
  if (!catalog && state.ready)
    catalog = progress.catalog();
  if (catalog)
    values = progress.values();
  const moved = !sameState(state, now.state) || catalog !== now.catalog
    || !sameList(values?.flags, now.values?.flags) || !sameList(values?.groups, now.values?.groups);
  if (!moved)
    return;
  now = { state, catalog, values };
  for (const f of heard)
    f();
}

/** A row changed by the player: a whole part done or not done, or one flag. */
function change(key: string, value: number) {
  const k = keyOf(key);
  if (!k || !now.catalog)
    return;
  try {
    if ("group" in k) {
      const done = wholePick(now.values?.groups[k.group] ?? -1, value);
      const made = progress.group(k.group, done);
      log.info(`progress: ${now.catalog.groups[k.group]?.key} ${done ? "done" : "not done"}: ${made < 0 ? "no save is played" : `${made} changes`}`);
    } else if (!progress.set(k.flag, value)) {
      log.info(`progress: flag ${now.catalog.flags[k.flag]?.name || k.flag} not set now`);
    }
  } catch (e) {
    log.warn(`progress: ${String(e)}`);
  }
  read();
}

// (read again whenever the game says something moved: the catalog made, a save loaded or left, the Debug tools turned
//  on or off, a value changed while the menu is open)
progress.changed.on(() => read());
// (and once now: a script started again (a reload, a restart after faults) is not told what the game told the one
//  before it, so it reads what is there already: a catalog made, a save played)
read();

/** What a page says while it has nothing to list, or no save to change. */
function Lines({ n }: { n: Now }): UiNode {
  const lines: string[] = [];
  if (!n.catalog) {
    if (n.state.why)
      lines.push(n.state.why);
    else if (!n.state.tools)
      lines.push(t("Turn on the Debug tools to use this page."));
    else
      lines.push(t("Reading the game's files for this page (once per game version)."));
  } else if (!n.state.play) {
    lines.push(t("Load a save to see and change its progress."));
  }
  return <>{lines.map((l) => <Note key={l} tone="muted">{l}</Note>)}</>;
}

type Of = { cat: ProgressHostCatalog; values: ProgressHostValues | null };

// (no `page` on these boxes: one with no Scroll of its own takes the menu's, whose page keeps its own place there, and
//  the two turned the Scroll to each other's place every frame: the scroll jumped, and the focus was not kept in view)
// (which page of Progress shows: its list, a part of the story or a side quest, or a family of the other flags. The
//  menu's header shows its title and its Back asks to go up (system/menu's slotBack), so Back leaves Progress only from
//  its list)
type At = { readonly part: number } | { readonly family: string } | null;
let at: At = null;
const atHeard = new Set<() => void>();
const slotPage = event<{ slot: string; title: string | null }>("slotPage");

function titleOf(to: At): string | null {
  const cat = now.catalog;
  if (!to || !cat)
    return null;
  if ("part" in to)
    return cat.groups[to.part] ? groupTitle(cat.groups[to.part]!, t) : null;
  const fam = families(cat).find((f) => f.key === to.family);
  return fam ? t(fam.title) : null;
}

function go(to: At) {
  at = to;
  slotPage.emit({ slot: SLOTS.progress, title: titleOf(at) });
  for (const f of atHeard)
    f();
}

event<{ slot: string }>("system/menu:slotBack").on((e) => {
  if (e.slot === SLOTS.progress)
    go(null);
});
// (a script started again is at its list: the menu's header told so)
slotPage.emit({ slot: SLOTS.progress, title: null });

const atSubscribe = (f: () => void) => {
  atHeard.add(f);
  return () => {
    atHeard.delete(f);
  };
};

// (a section's rows are made in a component of their own: a shut Section does not draw its children, so its rows cost
//  nothing until the player opens it. Made for every part at once, the first flush ran past the script's 5 ms)
function SectionRows({ cat, values, sec }: Of & { sec: PageSection }): UiNode {
  return <Checklist sections={[{ items: sectionRows(cat, values, sec, t) }]} onChange={change} />;
}

function StoryRows({ cat, values, g }: Of & { g: number }): UiNode {
  return <Checklist sections={[{ items: storyRows(cat, values, g, t) }]} onChange={change} />;
}

function AreaRows({ cat, values, a }: Of & { a: ProgressHostArea }): UiNode {
  return <Checklist sections={[{ items: areaRows(cat, values, a, t).items }]} onChange={change} />;
}

/** A section of a part's or a family's page, shut until the player opens it, how many are on as its value. */
function PageSectionOf({ cat, values, sec }: Of & { sec: PageSection }): UiNode {
  const [on, of] = sectionCount(cat, values, sec);
  return (
    <Section id={sec.key} title={t(sec.title)} value={`${on} / ${of}`} shut>
      <SectionRows cat={cat} values={values} sec={sec} />
    </Section>
  );
}

/** A part's page: its story (the whole part, its chapters' steps), then its flags by kind, the boss's last. */
function PartPage({ cat, values, g }: Of & { g: number }): UiNode {
  const group = cat.groups[g]!;
  const secs = partSections(cat, g);
  return (
    <Column>
      <Section id={`progress:${group.key}:story`} title={t("Story")} value={stateText(values?.groups[g], t)}>
        <StoryRows cat={cat} values={values} g={g} />
      </Section>
      {secs.map((sec) => <PageSectionOf key={sec.key} cat={cat} values={values} sec={sec} />)}
    </Column>
  );
}

function FamilyPage({ cat, values, fam }: Of & { fam: Family }): UiNode {
  const secs = familySections(cat, fam);
  return (
    <Column>
      {secs.map((sec) => <PageSectionOf key={sec.key} cat={cat} values={values} sec={sec} />)}
    </Column>
  );
}

/** Progress's list: a link to each part of the story and each side quest (its state as its value), then to each
 *  family of the other flags (how many are on). */
function PartsList({ cat, values }: Of): UiNode {
  const of = (side: boolean) => cat.groups.map((g, i) => (g.side === side ? i : -1)).filter((i) => i >= 0);
  const link = (g: number) => (
    <Link key={cat.groups[g]!.key} label={groupTitle(cat.groups[g]!, t)} value={stateText(values?.groups[g], t)}
      focusKey={`@part:${cat.groups[g]!.key}`} onPress={() => go({ part: g })} />
  );
  const fams = families(cat);
  return (
    <Column>
      <Section title={t("Story")} collapsible={false}>{of(false).map(link)}</Section>
      <Section title={t("Side quests")} collapsible={false}>{of(true).map(link)}</Section>
      {fams.length ? (
        <Section title={t("Everything else")} collapsible={false}>
          {fams.map((fam) => {
            const on = fam.flags.filter((f) => (values?.flags[f] ?? 0) > 0).length;
            return (
              <Link key={fam.key} label={t(fam.title)} value={`${on} / ${fam.flags.length}`}
                focusKey={`@family:${fam.key}`} onPress={() => go({ family: fam.key })} />
            );
          })}
        </Section>
      ) : null}
    </Column>
  );
}

function ProgressPage(): UiNode {
  const n = useSyncExternalStore(subscribe, snapshot);
  const to = useSyncExternalStore(atSubscribe, () => at);
  const cat = n.catalog;
  if (!cat)
    return <Column><Lines n={n} /></Column>;
  const fam = to && "family" in to ? families(cat).find((f) => f.key === to.family) : undefined;
  return (
    <Column>
      <Lines n={n} />
      {to && "part" in to && cat.groups[to.part] ? <PartPage cat={cat} values={n.values} g={to.part} />
        : fam ? <FamilyPage cat={cat} values={n.values} fam={fam} />
        : <PartsList cat={cat} values={n.values} />}
    </Column>
  );
}

function CollectiblesPage(): UiNode {
  const n = useSyncExternalStore(subscribe, snapshot);
  const cat = n.catalog;
  if (!cat)
    return <Column><Lines n={n} /></Column>;
  const sum = totals(cat, n.values);
  const count = ([done, of]: number[]) => `${done} / ${of}`;
  return (
    <Column>
      <Lines n={n} />
      <Section title={t("Found")} collapsible={false}>
        <Fact label={t("Gold Skulltulas")} value={count(sum.skulltula)} />
        <Fact label={t("Pieces of heart in the world")} value={count(sum.heart)} />
        <Fact label={t("Chests")} value={count(sum.chest)} />
      </Section>
      <Section title={t("Areas")} collapsible={false}>
        {cat.areas.map((a) => (
          <Section key={a.folder} id={`collectibles:${a.folder}`} title={a.name} value={count(areaCount(cat, n.values, a))}
            shut>
            <AreaRows cat={cat} values={n.values} a={a} />
          </Section>
        ))}
      </Section>
    </Column>
  );
}

mount(<ProgressPage />, { surface: "slot", mod: MENU, name: SLOTS.progress });
mount(<CollectiblesPage />, { surface: "slot", mod: MENU, name: SLOTS.collectibles });
