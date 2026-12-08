import { PermissionError, UnknownNameError } from "longshot";
import { t } from "longshot/i18n";
import settings from "longshot/settings";
import { after } from "longshot/time";
import { Box, Canvas, mount, screen, styles, Text, useCanvas, useFrame, useRef, useSetting } from "longshot/ui";
import { Button } from "longshot/ui/kit";
import type { Subscription } from "longshot";
import type { Draw, DrawColor, Mounted } from "longshot/ui";

export const rupeeTiers = ["green", "blue", "red", "gold"] as const;
export type ToastTier = (typeof rupeeTiers)[number];

type RupeePalette = {
  jewel: DrawColor;
  light: DrawColor;
  shadow: DrawColor;
  panel: DrawColor;
  side?: DrawColor;
  rim?: DrawColor;
};

export const palette: Readonly<Record<ToastTier, RupeePalette>> = {
  green: { jewel: "#73FF00", light: "#d8ffad", side: "#51b300", shadow: "#2c6300", panel: "#192d0c" },
  blue: { jewel: "#0000FF", light: "#b1bcff", side: "#383ee0", shadow: "#111181", panel: "#15183c" },
  red: { jewel: "#FF0000", light: "#ffb0b3", side: "#c51919", shadow: "#680817", panel: "#351822" },
  gold: { jewel: "#c68e27", light: "#fff8d0", rim: "#ffe08a", shadow: "#88520f", panel: "#3d3021" },
};

const lockedRupeePalette: RupeePalette = { jewel: "#797771", light: "#c5c3be", rim: "#a7a5a0", shadow: "#484641", panel: "#383632" };

const s = styles({
  shell: {
    flexDirection: "row",
    alignItems: "center",
    background: "#151a21f5",
  },
  icon: { flexShrink: 0 },
  text: { flexGrow: 1, flexDirection: "column", minSize: { width: 0 } },
  title: { fontWeight: 700, color: "#fffaf2" },
  detail: { color: "#ced6e2" },
  previewGroup: { flexDirection: "column", gap: "$space.1" },
  previewButtons: { flexDirection: "row", flexWrap: "wrap", gap: "$space.1" },
  previewButton: {
    hover: { background: "$surfaceRaised", borderColor: "#adc7ff" },
    focus: { background: "$surfaceRaised", borderColor: "#eff4ff" },
    press: { background: "$surfaceRaised", borderColor: "#eff4ff" },
  },
});

type AwardToast = { tier: ToastTier; title: string; detail: string; preview?: false };
type Toast = AwardToast | { tier: ToastTier; preview: true };
type Point = readonly [number, number];
const corners = ["top-right", "top-left", "bottom-right", "bottom-left"] as const;
const durations = [2.4, 3.4, 5.6] as const;
const sizes = [1, 1.25, 1.5] as const;

function facet(draw: Draw, points: readonly Point[], fill: DrawColor): void {
  draw.path({ points, fill, closed: true });
}

function star(draw: Draw, x: number, y: number, radius: number, fill: DrawColor): void {
  const short = radius / 3;
  facet(
    draw,
    [
      [x, y - radius],
      [x + short, y - short],
      [x + radius, y],
      [x + short, y + short],
      [x, y + radius],
      [x - short, y + short],
      [x - radius, y],
      [x - short, y - short],
    ],
    fill,
  );
}

const glintColors: Readonly<Record<ToastTier | "locked", { rim: DrawColor; core: DrawColor; glow: DrawColor }>> = {
  green: { rim: palette.green.light, core: "#f6ffec", glow: "#73ff0043" },
  blue: { rim: palette.blue.light, core: "#f0f3ff", glow: "#6377ff43" },
  red: { rim: palette.red.light, core: "#fff1f2", glow: "#ff000043" },
  gold: { rim: "#ffd570", core: "#fffbd8", glow: "#ffc54843" },
  locked: { rim: "#d8d6cf", core: "#eae8e2", glow: "#eae8e21c" },
};

const rupeeGlints = [
  [49, 14, 6, 0],
  [16, 20, 3.8, 1.7],
  [12, 45, 4.3, 3.6],
  [51, 42, 3.3, 4.7],
  [40, 54, 2.8, 2.5],
  [22, 14, 1.7, 5.3],
  [27, 24, 3.5, 0.9],
] as const;

type RupeeBadgeProps = {
  tier: ToastTier;
  size: number;
  locked?: boolean;
  strokeScale?: number;
  sparkleScale?: number;
};

type RupeeDrawing = Required<RupeeBadgeProps>;

function drawRupeeGlints(draw: Draw, unit: number, badge: RupeeDrawing, phase: number): void {
  const { tier, locked, sparkleScale } = badge;
  const { rim, core, glow } = glintColors[locked ? "locked" : tier];
  for (const [x, y, radius, offset] of rupeeGlints) {
    const pulse = 0.7 + 0.3 * Math.cos(phase + offset);
    const r = radius * unit * pulse * sparkleScale;
    draw.circle({ x: x * unit, y: y * unit, r: r * 1.45, fill: glow });
    star(draw, x * unit, y * unit, r, rim);
    star(draw, x * unit, y * unit, r * 0.68, core);
  }
  for (const [x, y] of [[43, 9], [55, 24], [56, 35], [48, 52], [23, 54], [9, 33], [18, 12], [13, 51]]) {
    draw.circle({ x: x * unit, y: y * unit, r: unit * 0.72 * sparkleScale, fill: rim });
  }
}

function drawRupee(draw: Draw, badge: RupeeDrawing, phase = 0): void {
  const { tier, size, strokeScale, locked } = badge;
  const p = locked ? lockedRupeePalette : palette[tier];
  const rim = p.rim ?? p.jewel;
  const px = (value: number) => value * size / 65;
  const center = px(32);
  const face = (points: readonly Point[], fill: DrawColor) => facet(draw, points.map(([x, y]) => [px(x), px(y)]), fill);
  const strokeWidth = 0.8 * strokeScale;
  draw.circle({ x: center, y: center, r: px(29), fill: p.panel, stroke: rim, lineWidth: tier === "gold" ? 1.8 * strokeScale : strokeWidth });
  if (tier === "gold") {
    draw.circle({ x: center, y: center, r: px(24), fill: null, stroke: p.shadow, lineWidth: strokeWidth });
    draw.circle({ x: center, y: center, r: px(27), fill: null, stroke: p.light, lineWidth: 0.45 * strokeScale });
  }
  // The center and each facet mirror around the rupee's vertical axis.
  face([[32, 7], [47, 21], [47, 43], [32, 57], [17, 43], [17, 21]], p.side ?? rim);
  face([[32, 7], [47, 21], [40, 25], [32, 17], [24, 25], [17, 21]], p.light);
  face([[17, 43], [24, 39], [32, 47], [40, 39], [47, 43], [32, 57]], p.shadow);
  const centerFacet = [[32, 17], [40, 25], [40, 39], [32, 47], [24, 39], [24, 25]] as const;
  if (tier === "gold") {
    draw.path({
      points: centerFacet.map(([x, y]) => [px(x), px(y)] as const),
      closed: true,
      fill: locked ? "#b9b7b0" : "#ffeab0",
      fillTo: p.jewel,
    });
  } else {
    face(centerFacet, p.jewel);
  }
  draw.line({ x1: center, y1: px(7), x2: center, y2: px(17), color: rim, lineWidth: strokeWidth });
  draw.line({ x1: center, y1: px(47), x2: center, y2: px(57), color: p.jewel, lineWidth: strokeWidth });
  drawRupeeGlints(draw, px(1), badge, phase);
}

function AnimatedRupeeBadge(badge: RupeeDrawing) {
  const { size } = badge;
  const [animate] = useSetting("toast_animation");
  const canvas = useCanvas();
  const clock = useRef({ phase: 0, pending: 0 });
  const paint = (draw: Draw) => drawRupee(draw, badge, clock.current.phase);
  useFrame(({ dt }) => {
    if (!animate) return;
    clock.current.pending += dt;
    if (clock.current.pending < 1 / 30) return;
    clock.current.phase = (clock.current.phase + clock.current.pending * 3) % (2 * Math.PI);
    clock.current.pending = 0;
    canvas.redraw(paint);
  });
  return <Canvas canvas={canvas} style={[s.icon, { size: { width: size, height: size } }]} onDraw={paint} />;
}

export function RupeeBadge({ tier, size, locked = false, strokeScale = size / 65, sparkleScale = 1 }: RupeeBadgeProps) {
  const badge = { tier, size, locked, strokeScale, sparkleScale };
  if (!locked) return <AnimatedRupeeBadge {...badge} />;
  return (
    <Canvas
      style={[s.icon, { size: { width: size, height: size } }]}
      onDraw={(draw) => drawRupee(draw, badge)}
    />
  );
}

function toastCard(toast: Toast, corner: typeof corners[number]) {
  const { tier } = toast;
  const p = palette[tier];
  const showDetail = settings.get("toast_details");
  const scale = sizes[settings.get("toast_size")] ?? sizes[0];
  const iconSize = (showDetail ? 46 : 36) * scale;
  const x = corner.endsWith("left") ? -1 : 1;
  const y = corner.startsWith("top") ? -1 : 1;
  const animation = settings.get("toast_animation") ? {
    enter: { opacity: 0, translate: { x: 26 * x * scale, y: 7 * y * scale }, scale: 0.97, duration: 0.24, easing: "ease-out" },
    exit: { opacity: 0, translate: { x: 13 * x * scale, y: 5 * y * scale }, duration: 0.22, easing: "ease-in" },
  } as const : {};
  return (
    <Box style={[s.shell, {
      size: { width: 402 * scale },
      gap: 10 * scale,
      padding: { left: 10 * scale, right: 14 * scale, top: 8 * scale, bottom: 8 * scale },
      borderRadius: 12 * scale,
      boxShadow: { x: 0, y: 8 * scale, blur: 20 * scale, spread: 0, color: "#00000085" },
      border: (tier === "gold" ? 2 : 1) * scale,
      borderColor: p.rim ?? p.jewel,
      background: tier === "red" ? "#1a2637f5" : "#151a21f5",
      ...animation,
    }]}>
      <RupeeBadge tier={tier} size={iconSize} strokeScale={scale} sparkleScale={1.4} />
      {!toast.preview && (
        <Box style={[s.text, { gap: 2 * scale }]}>
          <Text style={[s.title, { fontSize: 19 * scale }]} maxLines={2}>
            {toast.title}
          </Text>
          {showDetail && <Text style={[s.detail, { fontSize: 13 * scale }]} maxLines={2}>
            {toast.detail}
          </Text>}
        </Box>
      )}
    </Box>
  );
}

let queue: Toast[] = [];
let visible: Mounted | undefined;
let next: Subscription | undefined;

export function clearToasts(): void {
  queue = [];
  next?.off();
  next = undefined;
  visible?.unmount();
  visible = undefined;
}

function showNext(): void {
  if (!settings.get("notifications")) queue = queue.filter((toast) => toast.preview);
  next = undefined;
  visible?.unmount();
  visible = undefined;
  const toast = queue.shift();
  if (!toast) return;
  const corner = corners[settings.get("toast_corner")] ?? corners[0];
  const duration = (durations[settings.get("toast_duration")] ?? durations[1]) + (toast.tier === "gold" ? 1.4 : 0);
  const display = screen();
  // Match the FPS counter's menu inset. A live reload keeps the old manifest, which may lack this read.
  let largeMenu = false;
  try {
    largeMenu = settings.get("system/interface:menu_size" as never) === 2;
  } catch (error) {
    if (!(error instanceof UnknownNameError || error instanceof PermissionError)) throw error;
  }
  const inset = (display?.height ?? 1080) * (largeMenu ? 0.05 : 0.025);
  const margin = Math.round(inset / (display?.scale || 1));
  visible = mount(toastCard(toast, corner), {
    surface: "hud",
    id: "award",
    title: t("toast.hudTitle"),
    region: corner,
    margin,
    gameBounds: true,
    for: duration,
    hideWithGame: !toast.preview,
  });
  next = after(duration + 0.25, showNext);
}

export function showAwards(toasts: readonly AwardToast[]): void {
  queue = queue.filter((toast) => !toast.preview).concat(toasts);
  if (!next) showNext();
}

function previewToast(tier: ToastTier): void {
  queue = queue.filter((toast) => !toast.preview);
  queue.push({ tier, preview: true });
  if (!next) showNext();
}

export function ToastPreviewButtons() {
  return (
    <Box style={s.previewGroup}>
      <Text>{t("toast.previewTitle")}</Text>
      <Box style={s.previewButtons}>
        {rupeeTiers.map((tier) => {
          const label = t("tier." + tier);
          return (
            <Button key={tier} focusKey={"preview-" + tier} label={label}
              variant="secondary" style={s.previewButton} onPress={() => previewToast(tier)}>
              {label}
            </Button>
          );
        })}
      </Box>
    </Box>
  );
}
