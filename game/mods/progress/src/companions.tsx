// The Progress window's two companions while the player plays, each switched by its setting:
// - the corner panel (HUD, at the right, under the game's own, never takes input): on entering an area, for CORNER_SECONDS, what is feasible
//   there and the story's next step; or always shown, kept up to date;
// - the marks in the world: over the chests, Pieces of Heart and Gold Skulltulas feasible now in the map Link is in,
//   the nearest MARKS_MAX to the camera within the progress_marks_distance setting of it, dimmed behind walls (not hidden: a Gold Skulltula
//   is in a wall, a tree or a pipe, so its own place is behind the scene's depth). Their places are the map's
//   placements (content.read), read once a map.
// Both look at the game every COMPANION_EVERY seconds, and follow the lines' changes (longshot/progress's) while they
// show something: nothing is read otherwise.

import { Box, Icon, Text, World, mount, styles } from "longshot/ui";
import type { Mounted, UiNode } from "longshot/ui";
import { mapLoaded, state } from "longshot/game";
import { state as playerState } from "longshot/player";
import { state as cameraState } from "longshot/camera";
import settings from "longshot/settings";
import { after, every, now } from "longshot/time";
import { lang, t } from "longshot/i18n";
import { catalogueNow, follow, gameName, hereNow, load, namesSeen, onChange, positionsNow, statesNow, textsNow } from "./shared";
import { KIND_ICONS, STORY, conditions, marks, nextStep } from "./view";
import type { Catalogue, State } from "./view";

const CORNER_SECONDS = 8;
const CORNER_LINES = 3;
const MARKS_MAX = 24;
const COMPANION_EVERY = 1;
/** The corner setting's choices: off, on entering an area, always */
const CORNER_OFF = 0, CORNER_ALWAYS = 2;

const s = styles({
  // (no exit: an exit is drawn for its time from the panel's last picture, under the Progress window opening over it)
  corner: { flexDirection: "column", gap: 6, padding: { left: 16, right: 16, top: 12, bottom: 12 }, size: { width: 420 },
    background: "#120f0bec", borderRadius: "$radius", enter: { opacity: 0, translate: { x: 24 }, duration: 0.25 } },
  head: { flexDirection: "row", alignItems: "baseline", gap: 10 },
  area: { fontSize: 24, fontWeight: "bold", flexGrow: 1, flexShrink: 1, minSize: { width: 0 } },
  count: { fontSize: 18, fontWeight: "bold", color: "$warn", flexShrink: 0 },
  line: { flexDirection: "row", alignItems: "center", gap: 10 },
  // every line's text starts at the same x: the icon has a column of its own, the story's line too
  mark: { size: { width: 22 }, flexShrink: 0, flexDirection: "row", justifyContent: "center", alignItems: "center" },
  markIcon: { fontSize: 17, color: "$warn" },
  storyIcon: { fontSize: 17, color: "$muted" },
  name: { fontSize: 19, flexGrow: 1, flexShrink: 1, minSize: { width: 0 } },
  need: { fontSize: 16, color: "$muted", flexShrink: 0, maxSize: { width: 150 } },
  rule: { size: { height: 1 }, background: "$border", margin: { top: 2 } },
  next: { fontSize: 17, color: "$muted", flexGrow: 1, flexShrink: 1, minSize: { width: 0 } },
  nextName: { color: "$accent" },
  pin: { flexDirection: "column", alignItems: "center", gap: 2 },
  pinDot: { size: { width: 44, height: 44 }, borderRadius: 22, background: "#120f0bd0", border: 3, borderColor: "$warn",
    justifyContent: "center", alignItems: "center" },
  pinIcon: { fontSize: 24, color: "$ink" },
  pinName: { fontSize: 16, color: "#ffffff", maxSize: { width: 280 } },
});

const place = (c: Catalogue, key: string): string => (key === STORY ? null : gameName(c, key)) ?? textsNow().place(key);

// ---- the corner panel ----

function Corner({ c, states, area }: { c: Catalogue; states: State[]; area: string }): UiNode {
  const tx = textsNow();
  const here = c.lines.map((x, i) => i).filter((i) => c.lines[i].area === area && c.lines[i].place !== STORY
    && states[i].feasible && !states[i].done);
  const next = nextStep(c, states);
  return (
    <Box style={s.corner}>
      <Box style={s.head}>
        <Text style={s.area} maxLines={1}>{place(c, area)}</Text>
        <Text style={s.count}>{t("{n} feasible", { n: here.length })}</Text>
      </Box>
      {here.slice(0, CORNER_LINES).map((i) => (
        <Box key={i} style={s.line}>
          <Box style={s.mark}><Icon name={KIND_ICONS[c.lines[i].kind] ?? "dot"} style={s.markIcon} /></Box>
          <Text style={s.name} maxLines={1}>{tx.name(c.lines[i])}</Text>
          <Text style={s.need} maxLines={1}>{conditions(tx.parts(c.lines[i])[1], tx.words)}</Text>
        </Box>
      ))}
      {next >= 0 ? <Box style={s.rule} /> : null}
      {next >= 0 ? (
        <Box style={s.line}>
          <Box style={s.mark}><Icon name={KIND_ICONS.story} style={s.storyIcon} /></Box>
          <Text style={s.next} maxLines={1}>{t("Story: {step}", { step: tx.name(c.lines[next]) })}</Text>
        </Box>
      ) : null}
    </Box>
  );
}

let corner: Mounted | null = null;
let cornerArea = "";
/** The Progress window is open: HUD roots are drawn under the windows and its card is the menu's, 90% opaque, so the
 *  panel would show through it; it says the same as the window, so it stays off until the window closes */
let underWindow = false;
/** Whether the window is still mounted (main.tsx's): one the game let go of by itself, or whose mount threw, closes
 *  through no onClose, and the panel would stay off for good */
let windowUp: () => boolean = () => false;

/** The window opened or closed (main.tsx): open, the panel goes at once; closed, the next tick shows it again if it
 *  is always shown (on entering an area, the next area's). `up` says whether it is still there. */
export function cornerUnderWindow(open: boolean, up?: () => boolean): void {
  underWindow = open;
  if (up)
    windowUp = up;
  if (open && corner?.isMounted) {
    corner.unmount();
    corner = null;
  }
}

/** `inPlace`: the panel shown is drawn again with `states`, its seconds left as they are (always shown, or on entering an
 *  area while it still shows that area) */
function showCorner(c: Catalogue, states: State[], area: string, always: boolean, inPlace: boolean): void {
  const el = <Corner c={c} states={states} area={area} />;
  if (corner?.isMounted && inPlace) {
    corner.update(el);
    return;
  }
  corner?.unmount();
  corner = mount(el, { surface: "hud", id: "corner", title: t("Progress: the area's corner"), region: "right",
    margin: 24, ...(always ? {} : { for: CORNER_SECONDS }) });
}

// ---- the marks in the world ----

const pins = new Map<number, Mounted>();
/** The distance the pins mounted show within (metres): another one mounts them again */
let pinsReach = 0;

function Pin({ c, line }: { c: Catalogue; line: number }): UiNode {
  const l = c.lines[line];
  return (
    <Box style={s.pin}>
      <Box style={s.pinDot}><Icon name={KIND_ICONS[l.kind] ?? "map-pin"} style={s.pinIcon} /></Box>
      <Text style={s.pinName} maxLines={1}>{textsNow().name(l)}</Text>
    </Box>
  );
}

function showMarks(c: Catalogue, states: State[], reach: number): void {
  if (reach !== pinsReach) {
    clearMarks();
    pinsReach = reach;
  }
  // (from the camera, as the labels are drawn within reach of it: the nearest MARKS_MAX of those, none past it)
  const eye = viewFrom();
  const want = marks(c, states, positionsNow(c), eye, MARKS_MAX, reach);
  const keep = new Set(want.map((m) => m.line));
  for (const [line, h] of pins)
    if (!keep.has(line)) {
      h.unmount();
      pins.delete(line);
    }
  for (const m of want)
    if (!pins.has(m.line))
      pins.set(m.line, mount(
        <World at={{ x: m.at[0], y: m.at[1], z: m.at[2] }} offset={{ x: 0, y: 1.2, z: 0 }} maxDistance={reach} occlude="fade">
          <Pin c={c} line={m.line} />
        </World>));
}

/** Where the labels are seen from: the camera's eye, or Link where the game build has no camera to read */
function viewFrom(): [number, number, number] | null {
  let p: { x: number; y: number; z: number } | null | undefined;
  try {
    p = cameraState()?.position;
  } catch {
    // (NotAvailableError on a build without camera.state: Link's place then)
  }
  p ??= playerState()?.position;
  return p ? [p.x, p.y, p.z] : null;
}

function clearMarks(): void {
  for (const h of pins.values())
    h.unmount();
  pins.clear();
}

// ---- the loop ----

/** Ticks in play since the last load or cutscene: the corner waits CORNER_AFTER of them, so it shows once the player
 *  plays, not under a load's or an entrance cutscene's hidden HUD (where its seconds would run out unseen) */
let inPlay = 0;
let cornerWasAlways = false;
const CORNER_AFTER = 3;
/** The states the corner panel shows, and how many of the areas' names it had ([`namesSeen`]) */
let cornerStates: State[] | null = null;
let cornerNames = 0;
/** The language the panel and the marks are in */
let shownLang = "";

/** `changed`: a read of the game moved a line's state (onChange): shown now, with no tick counted in play */
function tick(changed = false): void {
  // (the language changed in the menu: the panel shown again and the marks mounted again, in it)
  if (lang() !== shownLang) {
    shownLang = lang();
    clearMarks();
    if (corner?.isMounted) {
      corner.unmount();
      corner = null;
      cornerArea = "";
    }
  }
  const cornerMode = Number(settings.get("progress_corner"));
  const marksOn = settings.get("progress_marks") === true;
  const g = state();
  if (!changed)
    inPlay = g.mode === "play" ? inPlay + 1 : 0;
  const always = cornerMode === CORNER_ALWAYS;
  if (corner?.isMounted && (g.mode === "title" || cornerMode === CORNER_OFF || (!always && cornerWasAlways))) {
    corner.unmount();
    corner = null;
  }
  // (the title: the next save's first area is an entry, the same area as the last save's included)
  if (g.mode === "title")
    cornerArea = "";
  cornerWasAlways = always;
  // (the labels off, or the title: gone before any return below, whatever the panel does)
  if (!marksOn || g.mode === "title")
    clearMarks();
  if (g.mode !== "play" || (cornerMode === CORNER_OFF && !marksOn)) {
    follow("companions", false);
    return;
  }
  // (the catalogue asked of the game at the first tick in play that needs it; shown from the tick after it came)
  const c = catalogueNow();
  if (!c) {
    void load();
    return;
  }
  const area = hereNow(c);
  const shown = corner?.isMounted === true;
  // (the panel needs the game's values on entering an area, while it shows, or always shown; the labels always. On
  //  entering an area, once its seconds are over and the labels off, nothing is read until the next area)
  if (underWindow && !windowUp())
    underWindow = false;
  const cornerReads = cornerMode !== CORNER_OFF && inPlay >= CORNER_AFTER && !underWindow
    && (area !== cornerArea || shown || always);
  follow("companions", cornerReads || marksOn);
  if (!cornerReads && !marksOn)
    return;
  const now = statesNow();
  if (!now)
    return;
  // (shown, it is drawn again only when a line's state changed, its seconds left as they are)
  // (an area's name the game had not given yet when the panel was drawn: drawn again with it)
  if (cornerReads && (area !== cornerArea || (shown ? now !== cornerStates || namesSeen() !== cornerNames : always))) {
    showCorner(c, now, area, always, always || area === cornerArea);
    cornerArea = area;
    cornerStates = now;
    cornerNames = namesSeen();
  }
  // (on the next frame, with a callback's time of its own; the labels turned off meanwhile mount nothing)
  if (marksOn)
    after(0, () => {
      if (settings.get("progress_marks") === true && state().mode === "play")
        showMarks(c, now, Number(settings.get("progress_marks_distance")) || 40);
    });
}

/** The loop, and when it last ran: a callback that runs out of its time ends its every() for good, so a map loaded
 *  with the loop silent for LOOP_LOST_MS starts it again (a slow moment of the PC's no longer ends the panel and the
 *  marks for the session) */
let loop: { off(): void } | null = null;
let lastTick = 0;
const LOOP_LOST_MS = 5000;

function startLoop(): void {
  loop?.off();
  lastTick = now();
  loop = every(COMPANION_EVERY, () => {
    lastTick = now();
    tick();
  });
}

mapLoaded.on(() => {
  clearMarks();
  if (now() - lastTick > LOOP_LOST_MS)
    startLoop();
});
// (a read of the game moved a line's state: the panel and the marks show it, on the frame after the event's)
onChange(() => tick(true));
startLoop();
