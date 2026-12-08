import { update } from "longshot/game";
import { t } from "longshot/i18n";
import { action } from "longshot/input";
import { Box, Icon, Image, List, mount, Pressable, screen, Scroll, settingSpec, styles, Text, useEffect, useSetting, useState, Window } from "longshot/ui";
import type { StyleRef } from "longshot/ui";
import { Checkbox, Choice, Tabs } from "longshot/ui/kit";
import { countsTowardGold, goldId } from "./catalog.ts";
import type { Achievement, RupeeTier } from "./catalog.ts";
import { bossActorName, bossMedalId, bossStoryId, bossTime, formattedBossTime, medalTargetFrames } from "./boss-challenges.ts";
import type { BossNames, BossTimes } from "./boss-challenges.ts";
import { palette, RupeeBadge, rupeeTiers, ToastPreviewButtons } from "./toast.tsx";

const regularTiers = rupeeTiers.filter((tier) => tier !== "gold");
const tierIcons: Record<RupeeTier, string> = {
  green: "Obj_Rupee_Green",
  blue: "Obj_Rupee_Blue",
  red: "Obj_Rupee_Red",
};
const rowHeight = 60;
const guideCalloutUnits = 44;
const guideLineHeight = 1.2;
const backAction = "browser_back";
const toastOptions = ["notifications", "toast_corner", "toast_size", "toast_duration", "toast_animation", "toast_details"] as const;
const pauseTabWidths = [20, 20, 19, 22, 19] as const;
const sidebarFocusKeys = ["filter-all", "filter-unlocked", "filter-locked", "pause-toast-settings"] as const;

export function sidebarHighlight(focused: number, activeKey: string | undefined): number {
  // Before the renderer reports an active control, honor the first controller focus.
  // An empty key is an explicit pointer exit, even if a controller focus is still remembered.
  return activeKey === undefined ? focused : sidebarFocusKeys.findIndex((key) => key === activeKey);
}
const dividerInk = "#40301c";
const guideInk = "#fffcc6";
// The scrollbar has a 12-unit track. Leave a small gap before that track.
const catalogScrollbarGutter = 16;
const lockedGuideInk = "#c3ac75";

export function allProgressLabel(earned: ReadonlySet<string>, entries: readonly Achievement[]): string {
  const unlocked = entries.filter(({ id }) => earned.has(id)).length + Number(earned.has(goldId));
  return t("pause.allProgress", { name: t("all"), unlocked, total: entries.length + 1 });
}

const pauseTitles = () => ["collection", "equipment", "items", "achievements", "system"].map((id) => t("pause." + id));

const s = styles({
  window: { background: "$surfaceSunken" },
  pauseWindow: { background: "#00000000" },
  pauseClip: { position: "absolute", inset: { left: 0, right: 0 }, flexDirection: "column", alignItems: "center" },
  pauseBody: {
    flexDirection: "column", size: { width: "100%", height: "100%" },
    font: "gameDisplay", color: "#2e1d10",
  },
  pauseHeaderFrame: { position: "absolute", inset: { left: 0, right: 0 }, flexDirection: "row", justifyContent: "center" },
  pauseHeader: { size: { height: 52 }, flexShrink: 0 },
  primaryTabs: {
    position: "absolute", inset: { left: 0, top: 0 },
    size: { width: "100%", height: 52 }, background: "#00000000",
  },
  sidebar: { position: "relative", flexShrink: 0, flexDirection: "column", alignItems: "center" },
  sidebarControls: { flexDirection: "column", size: { width: "75%" } },
  sidebarGold: { flexDirection: "column", alignItems: "center", size: { width: "100%" } },
  // Keep the hit target available while the native button draws underneath it.
  nativeFilter: { opacity: 0.001 },
  filterFrame: { position: "relative", flexDirection: "column", flexShrink: 0 },
  filter: {
    position: "relative", flexShrink: 0, alignItems: "center", justifyContent: "center",
    borderRadius: 2,
    focus: { boxShadow: { blur: 12, spread: 2, color: "#adc7ff8c" } },
    transition: { opacity: 0.09 },
  },
  // The System button's 728 × 200 artwork is centered on its 720 × 180 control.
  buttonArt: { position: "absolute", size: { width: "101.111%", height: "111.111%" } },
  buttonGrain: { opacity: 0.12, press: { opacity: 0.26 } },
  buttonSelected: { opacity: 0, selected: { opacity: 0.13 }, hover: { opacity: 0.19 } },
  buttonFocus: { opacity: 0, transition: { opacity: 0.09 } },
  buttonFocusHalo: { scale: 1.12 },
  buttonFocusVisible: { opacity: 1 },
  filterText: {
    size: { width: "84.167%" }, color: "#fffde3", font: "gameDisplay", fontWeight: 400,
    lineHeight: 1, textWrapMode: "noWrap", textAlign: "center",
  },
  sidebarDivider: { flexDirection: "row", alignItems: "center", justifyContent: "center", gap: 2, flexShrink: 0 },
  dividerRail: { flexGrow: 1, size: { height: 1 }, background: dividerInk },
  catalogColumn: { flexDirection: "column" },
  settingsRows: { flexDirection: "column", gap: 17 },
  toastChoiceRow: { flexDirection: "column", gap: 4 },
  toastLabel: { color: "#efd4a9", fontSize: 22 },
  catalogFallback: { background: "#a78146", border: 1, borderColor: "#795831" },
  catalogOutline: { background: "#00000000", border: 2, borderColor: guideInk, borderRadius: 3 },
  catalogCard: {
    flexDirection: "row", alignItems: "center",
    padding: { left: "$space.3", right: "$space.3", top: 6, bottom: 6 }, gap: "$space.3",
  },
  catalogCardText: { flexDirection: "column", flexGrow: 1, flexBasis: 0, minSize: { width: 0 }, gap: 2 },
  catalogSelected: { background: "#3321129c", borderColor: "#c5a066" },
  catalogText: { color: guideInk },
  catalogChoice: { background: "#00000000", color: guideInk },
  guideCallout: { color: guideInk, fontWeight: 400, lineHeight: guideLineHeight },
  guideHeading: { color: guideInk, fontWeight: 500, lineHeight: guideLineHeight },
  guideTierLabel: { fontWeight: 700 },
  lockedGuideText: { color: lockedGuideInk },
  catalogFooting: { padding: { left: 12, right: catalogScrollbarGutter, top: 12, bottom: 12 } },
  browser: {
    position: "relative", flexDirection: "column", flexGrow: 1,
    minSize: { height: 0 }, gap: "$space.3", padding: "$space.4",
  },
  fill: { flexGrow: 1, flexBasis: 0, minSize: { width: 0, height: 0 } },
  panel: { flexDirection: "column", gap: "$space.3" },
  details: { flexDirection: "column", size: { height: 146 }, flexShrink: 0 },
  catalogDetails: { flexDirection: "column", flexShrink: 0 },
  detailCard: { flexGrow: 1, minSize: { height: 0 } },
  columns: { flexDirection: "row", gap: "$space.3" },
  column: { flexDirection: "column", gap: "$space.2" },
  list: { size: { height: 0 }, background: "$surfaceRaised", borderRadius: "$radius" },
  name: { fontWeight: 700, flexShrink: 0 },
  tierIcon: { alignSelf: "center", flexShrink: 0 },
  row: {
    flexDirection: "row", alignItems: "center", size: { height: rowHeight }, gap: "$space.2",
    padding: { left: "$space.3", right: "$space.3" }, borderRadius: "$radius",
    border: { left: 3 }, borderColor: "#00000000",
  },
  rowTitle: { flexGrow: 1, flexBasis: 0, minSize: { width: 0 } },
  lockedText: { color: "#a5a5a5" },
  rowCount: {
    minSize: { width: 118 }, flexShrink: 0, color: "$muted", fontVariantNumeric: "tabular",
    textAlign: "end", textWrapMode: "noWrap",
  },
  selected: { background: "$surface", borderColor: "$selected" },
  card: {
    flexDirection: "column",
    gap: "$space.1",
    padding: "$space.3",
    background: "$surfaceRaised",
    borderRadius: "$radius",
  },
});

// The controller guide uses 72 layout units for its title and 44 for its callouts.
const guideHeading = (nativeUnitScale: number) => [s.guideHeading, { fontSize: 72 * nativeUnitScale }];

export function title(id: string, displayText?: string): string {
  return displayText ?? t("achievement." + id + ".title");
}

export function description(id: string, target?: number, displayText?: string): string {
  return displayText ?? t("achievement." + id + ".description", target === undefined ? undefined : { target });
}

export function selectedAchievementTitle(entry: Achievement, name: string): string {
  return countsTowardGold(entry) ? name : t("{name} (Mod Achievement)", { name });
}

function hiddenHint(entry: Achievement): string {
  if (entry.bossTiming?.challenge.storyClear) return t("bossTime.reveal");
  if (entry.text) return entry.text.hint ?? t("hidden.description");
  const key = entry.bossStory ? "bossStory.hint." + entry.bossStory.id : "achievement." + entry.id + ".hint";
  const hint = t(key);
  return hint !== key && hint.trim() ? hint : t("hidden.description");
}

export function isHidden(entry: Achievement, earned: ReadonlySet<string>): boolean {
  const boss = entry.bossTiming?.challenge;
  if (boss?.storyClear) return !earned.has(bossStoryId(boss));
  return entry.hidden === true && !earned.has(entry.id);
}

function tierColor(tier: RupeeTier, primary: boolean) {
  return primary ? palette[tier].jewel : palette[tier].light;
}

export function achievementTitle(entry: Achievement, actorName?: string): string {
  const timing = entry.bossTiming;
  const challenge = entry.bossStory ?? timing?.challenge;
  if (!challenge) return title(entry.id, entry.text?.title);
  let name = challenge.name;
  if (challenge.actor) name = actorName ?? name;
  else name = t("bossTime.trial." + challenge.id);
  if (challenge.variant) name = t("bossTime.variantName", { name, variant: t("bossTime.variant." + challenge.variant) });
  return t(timing ? "bossTime.title." + timing.medal : "bossStory.title", { name });
}

export function achievementDescription(entry: Achievement): string {
  if (entry.bossStory) return t("bossStory.description");
  return entry.bossTiming
    ? t("bossTime.goal." + entry.bossTiming.medal)
    : description(entry.id, entry.target, entry.text?.description);
}

function entryTitle(entry: Achievement, earned: ReadonlySet<string>, time?: number, actorName?: string): string {
  if (isHidden(entry, earned)) return t("hidden.title");
  const timing = entry.bossTiming;
  if (timing && !timing.challenge.storyClear && time === undefined
    && !earned.has(entry.id) && !earned.has(bossMedalId(timing.challenge, "gold"))) {
    const name = t("bossTime.hiddenTrial");
    return t("bossTime.title." + timing.medal, { name });
  }
  return achievementTitle(entry, actorName);
}

export function achievementCard(
  entry: Achievement,
  earned: ReadonlySet<string>,
  progress?: ReadonlyMap<string, number>,
  guideScale?: number,
  selected = false,
  time?: number,
  actorName?: string,
) {
  const primary = guideScale !== undefined;
  const scale = primary ? guideScale * (108 / 62) : 1;
  const locked = !earned.has(entry.id);
  const statusStyle = primary && locked && s.lockedGuideText;
  const hidden = isHidden(entry, earned);
  const name = entryTitle(entry, earned, time, actorName);
  const heading = selected ? selectedAchievementTitle(entry, name) : name;
  const count = progress?.get(entry.id);
  const tracked = !hidden && "track" in entry && entry.track && count !== undefined;
  const target = "target" in entry ? entry.target ?? 1 : 1;
  const content = (
    <>
      <Text outlineColor={primary ? "#000000" : undefined} style={[primary && s.guideTierLabel, { color: tierColor(entry.tier, primary) }]}>{t("tier." + entry.tier)}</Text>
      <Text style={primary ? [guideHeading(guideScale), statusStyle] : s.name}>{heading}</Text>
      <Text style={statusStyle}>{hidden ? hiddenHint(entry) : achievementDescription(entry)}</Text>
      {!hidden && entry.bossTiming && (
        <Text style={statusStyle}>{t("bossTime.comparison", {
          time: formattedBossTime(time),
          target: formattedBossTime(medalTargetFrames(entry.bossTiming)),
        })}</Text>
      )}
      {tracked && <Text style={statusStyle}>{t("count", { current: Math.min(count, target), target })}</Text>}
    </>
  );
  return (
    <Box key={entry.id} style={primary
      ? [s.card, s.catalogOutline, s.catalogCard, { padding: { left: 12 * scale, right: 12 * scale, top: 6 * scale, bottom: 6 * scale }, gap: 12 * scale }]
      : progress ? s.card : [s.card, s.detailCard]}>
      {primary ? (
        <>
          <Box style={s.catalogCardText}>{content}</Box>
          <RupeeBadge tier={entry.tier} size={180 * guideScale} locked={locked} />
        </>
      ) : content}
    </Box>
  );
}

type AchievementProgress = {
  earned: ReadonlySet<string>;
  progress: ReadonlyMap<string, number>;
  bossTimes?: BossTimes;
  bossNames?: BossNames;
};

type AchievementSelection = {
  selected: Achievement | undefined;
  selectEntry: (entry: Achievement | undefined | ((previous: Achievement | undefined) => Achievement | undefined)) => void;
};

type TierColumnProps = AchievementProgress & AchievementSelection & {
  tier: RupeeTier;
  rows: readonly Achievement[];
  dimLocked: boolean;
  guideScale?: number;
};

export function rowCounter(entry: Achievement, { earned, progress }: AchievementProgress) {
  if (!entry.track || isHidden(entry, earned)) return null;
  const target = entry.target ?? 1;
  const count = progress.get(entry.id);
  return { current: count === undefined ? "—" : Math.min(count, target), target };
}

function TierColumn({ tier, rows, earned, progress, bossTimes, bossNames, selected, selectEntry, dimLocked, guideScale }: TierColumnProps) {
  const index = rows.findIndex(({ id }) => id === selected?.id);
  const primary = guideScale !== undefined;
  const scale = primary ? guideScale * (108 / 62) : 1;
  const itemHeight = primary ? Math.ceil(2 * guideCalloutUnits * guideScale * guideLineHeight + 4 * scale) : rowHeight;
  const iconSize = primary ? 108 * guideLineHeight * guideScale : 48;
  return (
    <Box style={[s.column, s.fill, primary && { gap: 8 * scale }]}>
      <Icon item={tierIcons[tier]} style={[s.tierIcon, { fontSize: iconSize }]} />
      {rows.length ? (
        <List
          items={rows}
          itemSize={itemHeight}
          keyOf={({ id }) => id}
          selected={index < 0 ? undefined : index}
          style={primary ? [s.list, s.fill, s.catalogOutline] : [s.list, s.fill]}
          scrollbarColor={primary ? guideInk : undefined}
          label={t("browser.tier." + tier)}
          focusKey={"achievements-" + tier}
          verticalFocusGroup={primary ? tier : undefined}
          alignSelectionOnFocus={primary}
          onFocus={primary ? undefined : () => selectEntry(rows[0])}
          onBlur={() => selectEntry((previous) => previous?.tier === tier ? undefined : previous)}
          onChange={(_, entry) => selectEntry(entry)}
          onPress={(entry) => selectEntry(entry)}
          render={(entry) => {
            const counter = rowCounter(entry, { earned, progress });
            const isEarned = earned.has(entry.id);
            const statusColor = primary
              ? !isEarned && s.lockedGuideText
              : dimLocked && !isEarned && s.lockedText;
            const rowStyle = [s.row, primary && {
              size: { height: itemHeight },
              margin: { right: catalogScrollbarGutter },
              padding: { left: 12 * scale, right: 12 * scale },
              gap: 8 * scale,
            }];
            if (entry.id === selected?.id) rowStyle.push(primary ? s.catalogSelected : s.selected);
            const counterStyle: StyleRef[] = [s.rowCount];
            if (primary) counterStyle.push({ minSize: { width: 100 * scale }, color: guideInk });
            if (statusColor) counterStyle.push(statusColor);
            return (
              <Box style={rowStyle}>
                <Text maxLines={2} style={[s.rowTitle, statusColor]}>
                  {entryTitle(entry, earned, bossTime(entry.bossTiming, bossTimes), bossActorName(entry.bossStory ?? entry.bossTiming?.challenge, bossNames))}
                </Text>
                {counter !== null && <Text style={counterStyle}>{t("count", counter)}</Text>}
              </Box>
            );
          }}
        />
      ) : <Box style={primary ? [s.list, s.fill, s.catalogOutline] : [s.list, s.fill]} />}
    </Box>
  );
}

function AchievementLists(
  { rows, empty, earned, progress, bossTimes, bossNames, selected, selectEntry, dimLocked, guideScale }: AchievementProgress & AchievementSelection & {
    rows: readonly Achievement[];
    empty?: string;
    dimLocked: boolean;
    guideScale?: number;
  },
) {
  const primary = guideScale !== undefined;
  const spacing = primary && { gap: 12 * guideScale * (108 / 62) };
  const groups = regularTiers.map((tier) => ({
    tier,
    rows: rows.filter((entry): entry is Achievement => entry.tier === tier),
  }));
  const selection = rows.find(({ id }) => id === selected?.id);
  const detail = selection ?? groups.find((group) => group.rows.length > 0)?.rows[0] ?? rows[0];
  const detailCard = detail && achievementCard(
    detail, earned, undefined, guideScale, true,
    bossTime(detail.bossTiming, bossTimes), bossActorName(detail.bossStory ?? detail.bossTiming?.challenge, bossNames),
  );
  return (
    <Box style={[s.panel, s.fill, spacing, primary && [s.guideCallout, { fontSize: guideCalloutUnits * guideScale }]]}>
      <Box style={primary ? s.catalogDetails : s.details}>
        {detailCard ?? (empty && <Text>{t(empty)}</Text>)}
      </Box>
      <Box style={[s.columns, s.fill, spacing]}>
        {groups.map(({ tier, rows: tierRows }) => (
          <TierColumn key={tier} tier={tier} rows={tierRows} earned={earned} progress={progress} bossTimes={bossTimes} bossNames={bossNames}
            selected={selection} selectEntry={selectEntry} dimLocked={dimLocked} guideScale={guideScale} />
        ))}
      </Box>
    </Box>
  );
}

export type PausePaneRect = { left: number; top: number; width: number; height: number };

export type PauseTabState = {
  index: number; top: number; width: number; pageWidth: number; pageOffset: number;
  leftExtension?: number; rightExtension?: number;
  headerOpacity?: number; headerOffset?: number; bodyOpacity?: number; bodyOffset?: number;
  parchmentVisible?: boolean; contentOpacity?: number;
  nativePaper: boolean; nativeButtons: boolean; nativeButtonFocus: boolean; nativeBoard: boolean;
  sidebarRects?: { all: PausePaneRect; unlocked: PausePaneRect; locked: PausePaneRect; toastSettings: PausePaneRect } | null;
  boardRect?: PausePaneRect | null;
};

type PrimaryPage = {
  geometry: () => PauseTabState;
  onNavigate: (tab: number) => void;
  onButtonFocus?: (index: number) => void;
};

function PauseButton({
  label, focusKey, autoFocus, selected, highlighted, height, fontSize, native, nativeFocus, hasStockHalo, onFocus, onBlur, onPress,
}: {
  label: string;
  focusKey: string;
  autoFocus: boolean;
  selected: boolean;
  height: number;
  fontSize: number;
  native: boolean;
  nativeFocus: boolean;
  hasStockHalo: boolean;
  highlighted: boolean;
  onFocus: () => void;
  onBlur: () => void;
  onPress: () => void;
}) {
  const scale = height / 180;
  const art = [s.buttonArt, { inset: { left: -4 * scale, top: -10 * scale } }];
  return (
    <Box style={s.filterFrame}>
      <Pressable focusRow focusKey={focusKey} autoFocus={autoFocus} label={label} selected={selected}
        verticalFocusGroup="achievement-sidebar"
        style={[s.filter, native && s.nativeFilter, { size: { height } }]} onFocus={onFocus} onBlur={onBlur} onPress={onPress}>
        {!native && (
          <>
            <Image src="pause-art:button-face" tint="#5f4624" fit="fill" style={art} />
            <Image src="pause-art:button-grain" tint="#d4ae69" fit="fill" style={[...art, s.buttonGrain]} />
            <Image src="pause-art:button-face" tint="#ac8038" fit="fill" style={[...art, s.buttonSelected]} />
            <Image src="pause-art:button-border" tint="#c0a36e9a" fit="fill" style={art} />
            <Image src="pause-art:button-corners" tint="#b89050bb" fit="fill" style={art} />
            <Text maxLines={1} style={[s.filterText, { fontSize, translate: { y: 6 * scale } }]}>{label}</Text>
          </>
        )}
      </Pressable>
      {!nativeFocus && (
        <>
          {hasStockHalo && (
            <Image src="pause-art:button-focus-halo" tint="#fffde3" fit="fill"
              style={[...art, s.buttonFocus, s.buttonFocusHalo, highlighted && s.buttonFocusVisible]} />
          )}
          <Image src="pause-art:button-focus" tint="#fffde3" fit="fill"
            style={[...art, s.buttonFocus, highlighted && s.buttonFocusVisible]} />
        </>
      )}
    </Box>
  );
}

function ToastOption({ id }: { id: (typeof toastOptions)[number] }) {
  const [value, setValue] = useSetting(id);
  const spec = settingSpec(id);
  if (!spec) return null;
  if (typeof value === "boolean") {
    return <Checkbox label={t("pause.toast." + id)} labelStyle={s.catalogText} value={value} onChange={(on) => setValue(on)} />;
  }
  if (typeof value !== "number" || !spec.options) return null;
  const label = t("pause.toast." + id);
  return (
    <Box style={s.toastChoiceRow}>
      <Text style={s.toastLabel}>{label}</Text>
      <Choice label={label} style={s.catalogChoice} options={spec.options.map((option) => t(option))} value={value} onChange={(next) => setValue(next as typeof value)} />
    </Box>
  );
}

export function pausePanelGeometry(position: PauseTabState, screenWidth: number, screenHeight: number) {
  const scale = position.pageWidth / 1920;
  const canvasHeight = position.pageWidth * 9 / 16;
  const canvasTop = (screenHeight - canvasHeight) / 2;
  const canvasLeft = (screenWidth - position.pageWidth) / 2;
  const bodyOffset = position.bodyOffset ?? 0;
  const bodyTop = Math.max(position.top + 98 * scale, canvasTop + canvasHeight * 0.19) + bodyOffset;
  const bodyBottom = screenHeight - canvasTop + bodyOffset;
  const sidebar = {
    left: canvasLeft + position.pageWidth * 0.028 - (position.leftExtension ?? 0),
    top: canvasTop + bodyOffset,
    width: position.pageWidth * 0.25,
    height: canvasHeight,
  };
  const boardLeft = sidebar.left + sidebar.width + position.pageWidth * 0.031;
  const boardRight = canvasLeft + position.pageWidth * 0.969 + (position.rightExtension ?? 0);
  const board: PausePaneRect = {
    left: boardLeft,
    top: bodyTop + 12 * scale,
    width: Math.max(0, boardRight - boardLeft),
    height: Math.max(0, bodyBottom - bodyTop - 76 * scale),
  };
  return { canvasHeight, canvasTop, scale, bodyOffset, bodyTop, sidebar, board };
}

function pauseGeometry(position: PauseTabState) {
  const picture = screen();
  return pausePanelGeometry(position, picture ? picture.width / picture.scale : 1920,
    picture ? picture.height / picture.scale : 1080);
}

function PauseParchment({ position }: { position: PauseTabState }) {
  if (!(position.parchmentVisible ?? position.index === 3) || (position.nativePaper && position.nativeBoard)) return null;
  const { canvasTop, bodyOffset, bodyTop, sidebar, board } = pauseGeometry(position);
  const place = ({ left, top, width, height }: PausePaneRect): StyleRef => ({
    position: "absolute",
    inset: { left: left + position.pageOffset, top: top - bodyTop },
    size: { width, height },
  });
  return (
    <Box inert style={[s.pauseClip, { inset: { top: bodyTop, bottom: canvasTop - bodyOffset }, opacity: position.bodyOpacity ?? 1 }]}>
      {!position.nativePaper && <Image src="pause-art:parchment" fit="fill" style={place(sidebar)} />}
      {!position.nativeBoard && (
        <Box style={[s.catalogFallback, place(board)]}>
          {position.leftExtension !== undefined && (
            <Image src="pause-art:board" fit="fill"
              style={{ position: "absolute", inset: { left: 0, top: 0 }, size: { width: "100%", height: "100%" } }} />
          )}
        </Box>
      )}
    </Box>
  );
}

export function openParchment(geometry: PrimaryPage["geometry"]) {
  function MovingParchment() {
    const [position, setPosition] = useState(geometry);
    useEffect(() => {
      const subscription = update.on(() => setPosition(geometry()));
      return () => subscription.off();
    }, []);
    const picture = screen();
    const width = picture ? picture.width / picture.scale : 1920;
    const height = picture ? picture.height / picture.scale : 1080;
    return (
      <Box style={{ position: "relative", size: { width, height } }}>
        <PauseParchment position={position} />
      </Box>
    );
  }
  return mount(<MovingParchment />, { surface: "hud", region: "center", anchor: "center", margin: 0, hideWithGame: false });
}

type AchievementView = AchievementProgress & { entries: readonly Achievement[] };

function AchievementBrowser(
  { earned, progress, entries, bossTimes, bossNames, onClose, primary }: AchievementView & { onClose: () => void; primary?: PrimaryPage },
) {
  const [tab, selectTab] = useState(0);
  const [selected, selectEntry] = useState<Achievement | undefined>(undefined);
  const [position, setPosition] = useState(primary?.geometry());
  useEffect(() => {
    if (!primary) return;
    const subscription = update.on(() => setPosition(primary.geometry()));
    return () => subscription.off();
  }, [primary]);
  const [showToastSettings, setShowToastSettings] = useState(false);
  const selectFilter = (next: number) => {
    selectEntry(undefined);
    selectTab(next);
    setShowToastSettings(false);
  };
  const [sidebarFocus, setSidebarFocus] = useState(0);
  const [sidebarActiveKey, setSidebarActiveKey] = useState<string | undefined>(undefined);
  const highlightedSidebarButton = sidebarHighlight(sidebarFocus, sidebarActiveKey);
  const activeButton = showToastSettings ? 3 : tab;
  const bodyOpacity = position?.bodyOpacity ?? 1;
  const headerOpacity = position?.headerOpacity ?? 1;
  const tabSelected = position?.index === 3;
  const contentOpacity = tabSelected ? (position.contentOpacity ?? 1) : 0;
  const canInteract = !primary || (tabSelected && (bodyOpacity > 0 || headerOpacity > 0));
  const canUseBody = canInteract && bodyOpacity > 0 && contentOpacity > 0;
  const nativeFocus = position?.nativeButtonFocus === true;
  useEffect(() => {
    if (canUseBody && nativeFocus) primary?.onButtonFocus?.(highlightedSidebarButton);
  }, [primary, canUseBody, nativeFocus, highlightedSidebarButton]);
  useEffect(() => {
    if (!canInteract) return;
    const back = action(backAction);
    return () => back.release();
  }, [canInteract]);
  const unlocked = entries.filter(({ id }) => earned.has(id));
  const allLabel = allProgressLabel(earned, entries);
  const goldLocked = !earned.has(goldId);
  const sidebarLabels = [allLabel, t("unlocked"), t("locked"), t("pause.toastSettings")];
  const lists = [
    { name: "all", rows: entries },
    { name: "unlocked", empty: "browser.noneUnlocked", rows: unlocked },
    { name: "locked", empty: "browser.noneLocked", rows: entries.filter(({ id }) => !earned.has(id)) },
  ];
  if (primary && position) {
    const { canvasHeight, canvasTop, scale, bodyOffset, bodyTop, sidebar: sidebarRect, board } = pauseGeometry(position);
    const boardRect = position.boardRect ?? board;
    const buttonTop = Math.max(12, canvasHeight * 0.302 + canvasTop + bodyOffset - bodyTop);
    const nativeUnitScale = canvasHeight / 2160;
    const buttonHeight = 180 * nativeUnitScale;
    // A native 54-unit Normal label has the same width as a 62-unit em in the mod UI.
    const nativeTextScale = nativeUnitScale * (62 / 54);
    const buttonFont = 54 * nativeTextScale;
    const sidebar = position.sidebarRects;
    const nativeRects = sidebar && [sidebar.all, sidebar.unlocked, sidebar.locked, sidebar.toastSettings];
    const button = (index: number, height: number) => (
      <PauseButton label={sidebarLabels[index]} focusKey={sidebarFocusKeys[index]} autoFocus={index === 0}
        selected={index === activeButton} highlighted={canUseBody && index === highlightedSidebarButton}
        height={height} fontSize={buttonFont} native={position.nativeButtons && !!nativeRects}
        nativeFocus={nativeFocus && !!nativeRects} hasStockHalo={position.leftExtension !== undefined}
        onFocus={() => setSidebarFocus(index)}
        onBlur={() => setSidebarFocus((current) => current === index ? -1 : current)}
        onPress={index === 3 ? () => setShowToastSettings(true) : () => selectFilter(index)} />
    );
    const gold = <RupeeBadge tier="gold" size={352.5 * nativeUnitScale} locked={goldLocked} />;
    const catalogBody = (
      <Box style={[s.browser, {
        gap: 12 * scale,
        padding: { left: 26 * scale, right: 26 * scale, top: 16 * scale, bottom: 16 * scale },
      }]}>
        {showToastSettings ? (
          <Scroll style={s.fill} scrollbarColor={guideInk} verticalFocusGroup="achievement-toast-settings">
            <Box style={[s.settingsRows, s.catalogFooting]}>
              <ToastPreviewButtons />
              {toastOptions.map((id) => <ToastOption key={id} id={id} />)}
            </Box>
          </Scroll>
        ) : (
          <AchievementLists rows={lists[tab].rows} empty={lists[tab].empty} earned={earned} progress={progress} bossTimes={bossTimes} bossNames={bossNames}
            selected={selected} selectEntry={selectEntry} dimLocked={tab === 0} guideScale={nativeTextScale} />
        )}
      </Box>
    );
    const body = contentOpacity > 0 && (
      <Box inert={!canUseBody}
        style={[s.pauseClip, { inset: { top: bodyTop, bottom: canvasTop - bodyOffset }, opacity: bodyOpacity * contentOpacity }]}
        onHelp={canUseBody ? ({ activeKey }) => setSidebarActiveKey(activeKey ?? "") : undefined}>
        {nativeRects?.map(({ left, top, width, height }, index) => (
          <Box key={index} style={{ flexDirection: "column", position: "absolute", inset: { left, top: top - bodyTop }, size: { width, height } }}>
            {button(index, height)}
          </Box>
        ))}
        {nativeRects && (
          <Box style={[s.sidebarGold, {
            position: "absolute", inset: { left: nativeRects[3].left, top: nativeRects[3].top + nativeRects[3].height - bodyTop },
            size: { width: nativeRects[3].width }, padding: { top: 62 * nativeUnitScale },
          }]}>
            {gold}
          </Box>
        )}
        {!nativeRects && (
          <Box style={[s.sidebar, {
            position: "absolute",
            inset: { left: sidebarRect.left, top: buttonTop },
            size: { width: sidebarRect.width },
          }]}>
            <Box style={[s.sidebarControls, { gap: 4 * scale }]}>
              {lists.map(({ name }, index) => <Box key={name} style={s.filterFrame}>{button(index, buttonHeight)}</Box>)}
              <Box style={[s.sidebarDivider, { size: { height: 47 * scale } }]}>
                <Box style={s.dividerRail} />
                <Image src="pause-art:divider" fit="fill" tint={dividerInk}
                  style={{ flexShrink: 0, size: { width: 171 * scale, height: 60 * scale } }} />
                <Box style={s.dividerRail} />
              </Box>
              {button(3, buttonHeight)}
              <Box style={[s.sidebarGold, { padding: { top: 62 * nativeUnitScale } }]}>{gold}</Box>
            </Box>
          </Box>
        )}
        <Box style={[s.catalogColumn, s.pauseBody, {
          position: "absolute", inset: { left: boardRect.left, top: boardRect.top - bodyTop },
          size: { width: boardRect.width, height: boardRect.height },
        }]}>
          {catalogBody}
        </Box>
      </Box>
    );
    return (
      <Window fullscreen titleBar={false} passInput={!canInteract} style={s.pauseWindow}
        closeOn={canInteract ? backAction : undefined} onClose={onClose}>
        <PauseParchment position={position} />
        {body}
        {canInteract && headerOpacity > 0 && (
          <Box style={[s.pauseHeaderFrame, {
            inset: { top: position.top + (position.headerOffset ?? 0) }, opacity: headerOpacity,
          }]}>
            <Box style={[s.pauseHeader, { size: { width: position.width } }]}>
              <Tabs externalTitles={pauseTabWidths} titles={pauseTitles()} selected={3} style={s.primaryTabs} onChange={(next) => {
                if (next !== 3) primary.onNavigate(next);
              }}>
                <Box /><Box /><Box /><Box /><Box />
              </Tabs>
            </Box>
          </Box>
        )}
      </Window>
    );
  }
  return (
    <Window style={s.window} fullscreen closeOn={backAction} onClose={onClose}>
      <Box style={s.browser}>
        <Tabs
          titles={lists.map(({ name, rows }) => name === "all" ? allLabel : t("browser.tab", { name: t(name), count: rows.length }))}
          selected={tab}
          style={s.fill}
          onChange={selectFilter}
        >
          {lists.map(({ name, empty, rows }, index) => (
            <Box key={name} style={s.fill}>
              {index === tab && (
                <AchievementLists rows={rows} empty={empty} earned={earned} progress={progress} bossTimes={bossTimes} bossNames={bossNames}
                  selected={selected} selectEntry={selectEntry} dimLocked={name === "all"} />
              )}
            </Box>
          ))}
        </Tabs>
      </Box>
    </Window>
  );
}

export function openBrowser(view: AchievementView, primary?: PrimaryPage) {
  const render = (next: AchievementView) => (
    <AchievementBrowser {...next} primary={primary} onClose={() => {
      if (primary?.onNavigate) {
        primary.onNavigate(-2);
        // Keep drawing while the native pause menu closes.
        if (window.isMounted) window.open();
      } else {
        window.unmount();
      }
    }} />
  );
  const window = mount(render(view), { open: true, focus: true });
  return {
    get isMounted() { return window.isMounted; },
    unmount() { window.unmount(); },
    update(next: AchievementView) { window.update(render(next)); },
  };
}
