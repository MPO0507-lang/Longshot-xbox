//! The Output resolution's sizes and the Aspect ratio's monitor's shape on this PC, put into the renderer link's
//! capabilities for the settings service and the menu mod: the game's own size (2048x1152), then the sizes the screen
//! offers (its display modes and its own size, each side rounded down to 8, those the game takes, with the common sizes
//! of their shapes), then the Custom entry: the player's own size when it is none of them (the one the run started
//! with, or one typed since), else empty (no size: the menu asks for one). Each with the picture it makes (a size of a
//! shape of its own takes that shape, a 16:9 one the screen's where the Aspect ratio follows it) and whether that is
//! the screen's own size. The shapes are those of the sizes, and of the sizes met while running (another monitor's, a
//! size previewed). The Aspect ratio offers the one the host widened to among them (the saved fullscreen monitor's,
//! when Fullscreen is on, else the main one's), its value 1 (`ultrawide=1`), after the game's 16:9.
//!
//! Each size is the picture it draws: the Aspect ratio and the Output resolution move each other so they stay one
//! picture ([`monitor_size`], [`game_size`]: 1920x1080 is the game's 16:9 and 2584x1080 the 3440x1440 monitor's shape at
//! that height; the game's own 2048x1152 and 2752x1152 likewise), and a file where they part is moved to the picture
//! the pair stands for ([`pair_move`]).
//!
//! `HOS_DISPLAY_MODES=<w>x<h>,...` stands for the screen's modes for a run; `HOS_WIDE_MAX_PX` bounds a widened picture.
//! The size arithmetic mirrors `host/hos_wide_size.h`, which the host starts the picture with.

use std::hash::{Hash as _, Hasher as _};

use host_sys::settings_link::{CAPS_SIZES, LsCapabilities};

/// A size in pixels, `(width, height)`.
pub type Size = (u32, u32);

/// The game's own reduced size: the Output resolution's choice 0.
pub const GAME: Size = (2048, 1152);
/// The most sizes listed after the game's own: with it and Custom, the menu's 64 choices (`CAPS_SIZES` holds them and
/// Custom). A size past them is the player's own (Custom) when it is the one chosen.
const LISTED: usize = CAPS_SIZES - 2;
/// The most pixels an output takes: 7680 x 2160's.
const MOST_PIXELS: u64 = 7680 * 2160;
/// The sizes offered where the screen's modes are not known.
const BEFORE: [Size; 5] = [(2560, 1440), (3840, 2160), (1920, 1080), (5120, 1440), (5120, 2880)];
/// Common sizes of each shape, beyond what a screen lists.
const COMMON: [Size; 28] = [
    (1280, 720),
    (1920, 1080),
    (2560, 1440),
    (3200, 1800),
    (3840, 2160),
    (5120, 2880),
    (1280, 800),
    (1920, 1200),
    (2560, 1600),
    (2880, 1800),
    (3840, 2400),
    (1024, 768),
    (1280, 960),
    (1440, 1080),
    (1600, 1200),
    (1920, 1440),
    (2048, 1536),
    (2880, 2160),
    (1280, 1024),
    (1920, 1280),
    (2160, 1440),
    (3000, 2000),
    (2560, 1080),
    (3440, 1440),
    (3840, 1600),
    (5120, 2160),
    (3840, 1080),
    (5120, 1440),
];
/// 16:9.
const WIDE: f64 = 16.0 / 9.0;

/// Whether the game can draw `size`: at least 640x360, at most 7680x2160's pixels, from 5:4 to 48:9.
#[must_use]
pub fn valid((w, h): Size) -> bool {
    let (w, h) = (u64::from(w), u64::from(h));
    w >= 640 && h >= 360 && w * h <= MOST_PIXELS && w * 4 >= h * 5 && w * 9 <= h * 48
}

fn ratio((w, h): Size) -> f64 {
    if h == 0 { 0.0 } else { f64::from(w) / f64::from(h) }
}

fn pixels((w, h): Size) -> u64 {
    u64::from(w) * u64::from(h)
}

fn rounded((w, h): Size) -> Size {
    (w & !7, h & !7)
}

/// The screen's modes as the game can take them: each side rounded down to 8, the ones it accepts, each size once, by
/// width then height.
fn offered(modes: &[Size]) -> Vec<Size> {
    let mut v: Vec<Size> = modes.iter().map(|&m| rounded(m)).filter(|&s| valid(s)).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// `sizes` and the common sizes of the shapes they have, and the common ultrawide sizes (21:9, 32:9) whatever the
/// screen: a picture wider than the screen draws its shape too, bars above and below (a 16:9 monitor's window or
/// fullscreen), so a player can choose one with no such monitor.
fn with_common(sizes: &[Size]) -> Vec<Size> {
    let have: Vec<String> = sizes.iter().map(|&s| shape(s)).collect();
    let mut all = sizes.to_vec();
    all.extend(COMMON.iter().copied().filter(|&c| have.contains(&shape(c)) || ratio(c) > WIDE * 1.01));
    offered(&all)
}

/// `"1920x1080,2560x1080"` (`HOS_DISPLAY_MODES`): the sizes in it.
fn parse_list(text: &str) -> Vec<Size> {
    text.split([',', ';', ' '])
        .filter_map(|p| {
            let (w, h) = p.split_once(['x', 'X'])?;
            let digits = |s: &str| s.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u32>().ok();
            Some((digits(w)?, digits(h.trim_start_matches(['x', 'X']))?))
        })
        .collect()
}

/// A shape's name, as screens are sold: 5:4, 4:3, 3:2, 16:10, 5:3, 16:9, 21:9, 32:9, 48:9, within 2 %; another by its
/// smallest whole numbers when they are small, else as its ratio to 1.
#[must_use]
pub fn shape(size: Size) -> String {
    let r = ratio(size);
    if (2.30..=2.45).contains(&r) {
        return "21:9".to_owned();
    }
    let named: [(&str, f64); 8] = [
        ("5:4", 5.0 / 4.0),
        ("4:3", 4.0 / 3.0),
        ("3:2", 3.0 / 2.0),
        ("16:10", 16.0 / 10.0),
        ("5:3", 5.0 / 3.0),
        ("16:9", WIDE),
        ("32:9", 32.0 / 9.0),
        ("48:9", 48.0 / 9.0),
    ];
    let mut best = None;
    let mut off = 0.02;
    for (name, n) in named {
        if (r / n - 1.0).abs() <= off {
            off = (r / n - 1.0).abs();
            best = Some(name);
        }
    }
    if let Some(name) = best {
        return name.to_owned();
    }
    let (mut a, mut b) = size;
    while b != 0 {
        (a, b) = (b, a % b);
    }
    if a != 0 && size.0 / a <= 64 && size.1 / a <= 64 {
        format!("{}:{}", size.0 / a, size.1 / a)
    } else {
        format!("{r:.2}:1")
    }
}

/// The shapes of `sizes`, each once, narrowest first (ordered by the first size of it seen).
fn shapes(sizes: &[Size]) -> Vec<String> {
    let mut v: Vec<(String, f64)> = Vec::new();
    for &s in sizes {
        let name = shape(s);
        if !v.iter().any(|(n, _)| *n == name) {
            v.push((name, ratio(s)));
        }
    }
    v.sort_by(|a, b| a.1.total_cmp(&b.1));
    v.into_iter().map(|(n, _)| n).collect()
}

/// An output size of a shape of its own: more than 1 % off 16:9. The picture takes it whatever the Aspect ratio says
/// (`host/hos_wide_size.h`).
#[must_use]
pub fn own_shape(size: Size) -> bool {
    let r = ratio(size);
    size.0 != 0 && size.1 != 0 && !(WIDE * 0.99..=WIDE * 1.01).contains(&r)
}

/// Whether a monitor of ratio `r` has a shape the host widens or narrows the picture to: more than 1 % off 16:9, and
/// wider than tall (0: not known; a portrait screen keeps 16:9, as the widescreen mod's picture does).
fn shaped_monitor(r: f64) -> bool {
    r > WIDE * 1.01 || (r > 1.0 && r < WIDE * 0.99)
}

/// Whether `size` is the shape of a monitor of ratio `r`: the same name ([`shape`]), or within 2 %.
fn same_shape(size: Size, r: f64) -> bool {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a ratio of a screen: small, positive")]
    let monitor = ((r * 10_000.0).round() as u32, 10_000);
    let got = ratio(size);
    shape(size) == shape(monitor) || (got > 0.0 && (got / r - 1.0).abs() <= 0.02)
}

/// The Output resolution of a 16:9 size (the game's own too) at the shape of a monitor of ratio `r`: the same height,
/// the width at that ratio in whole multiples of 8, as the host widens a picture (`host/hos_wide_size.h`). `None` on a
/// 16:9 monitor or for a size of another shape. One past what the game draws (not [`valid`]) is one it cannot be: the
/// Aspect ratio keeps the game's 16:9 for that size.
#[must_use]
pub fn monitor_size(size: Size, r: f64) -> Option<Size> {
    if !shaped_monitor(r) || size.1 == 0 || own_shape(size) {
        return None;
    }
    // (a thousandth of a pixel more: a ratio the host passes as a float, 3440/1440's, makes 1080's 2580 the same 2584
    // as a double does, not 2576)
    Some((eights(f64::from(size.1) * clamp_ratio(r) + 0.001, 0.5), size.1))
}

/// The 16:9 Output resolution of a size of the shape of a monitor of ratio `r`, at its height: the way back from
/// [`monitor_size`] (2584x1080 to 1920x1080, 2752x1152 to the game's own 2048x1152). `None` for a size of another shape.
#[must_use]
pub fn game_size(size: Size, r: f64) -> Option<Size> {
    if !shaped_monitor(r) || !own_shape(size) || !same_shape(size, r) {
        return None;
    }
    Some((eights(f64::from(size.1) * WIDE, 0.5), size.1))
}

/// The Output resolution an options line says (`output_res=`), as the host reads it (host/nn_applet.c
/// hos_output_parse, `sscanf("%u%*[xX]%u")` then `atoi`): a number, `x`s right after it, a number (blanks before each
/// number, anything after the second), each side rounded down to 8; else an older build's number, its size (1
/// 2560x1440, 2 3840x2160, 3 1920x1080, 4 5120x1440, 5 5120x2880); anything else, and a size the game cannot draw, the
/// game's own.
#[must_use]
pub fn line_size(text: &str) -> Size {
    // (a C %u: blanks skipped, a sign, then digits, wrapped to 32 bits as glibc does (-1 is 4294967295); the rest
    // after them. `None` for no digits, or a number past 64 bits)
    fn number(t: &str) -> Option<(u32, &str)> {
        let t = t.trim_start();
        let (minus, t) = match t.as_bytes().first() {
            Some(b'-') => (true, &t[1..]),
            Some(b'+') => (false, &t[1..]),
            _ => (false, t),
        };
        let end = t.find(|c: char| !c.is_ascii_digit()).unwrap_or(t.len());
        let n = t[..end].parse::<u64>().ok()? as u32;
        Some((if minus { n.wrapping_neg() } else { n }, &t[end..]))
    }
    let size = number(text).and_then(|(w, rest)| {
        let after = rest.trim_start_matches(['x', 'X']);
        (after.len() < rest.len()).then_some(())?;
        Some((w, number(after)?.0))
    });
    match size {
        Some(size) if valid(rounded(size)) => rounded(size),
        Some(_) => GAME,
        None => number(text)
            .and_then(|(n, _)| BEFORE.get(usize::try_from(n).ok()?.checked_sub(1)?).copied())
            .unwrap_or(GAME),
    }
}

/// What a file's Aspect ratio or Output resolution becomes so the two draw one picture ([`pair_move`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairMove {
    /// The Output resolution to this size.
    Output(Size),
    /// The Aspect ratio to the monitor's shape (true) or the game's 16:9.
    Aspect(bool),
}

/// The move that makes a file's Aspect ratio (`ultrawide`) and Output resolution (`saved`, its `WxH`; one the game
/// cannot draw is its own 2048x1152) one picture at a monitor of ratio `r`, as the menu keeps them: a 16:9 size with
/// the monitor's shape moves to that shape at its height ([`monitor_size`], the picture the host drew for it), or to
/// the game's 16:9 where that is past what the game draws, and for the game's own 2048x1152, which the host never
/// widens (host/hos_main.c); a size of the monitor's shape takes the monitor's shape. `None`: one picture already, a
/// 16:9 monitor, or a size of a third shape (the Aspect ratio locked to it).
#[must_use]
pub fn pair_move(saved: Size, r: f64, ultrawide: bool) -> Option<PairMove> {
    let size = if valid(rounded(saved)) { rounded(saved) } else { GAME };
    if !shaped_monitor(r) {
        return None;
    }
    if own_shape(size) {
        return (!ultrawide && same_shape(size, r)).then_some(PairMove::Aspect(true));
    }
    if !ultrawide {
        return None;
    }
    Some(match monitor_size(size, r) {
        Some(to) if size != GAME && valid(to) => PairMove::Output(to),
        _ => PairMove::Aspect(false),
    })
}

/// A ratio as the picture takes it: 5:4 to 48:9.
fn clamp_ratio(want: f64) -> f64 {
    let surround = 48.0 / 9.0;
    if want >= surround - 0.0001 { surround } else { want.max(if headset { 0.75 } else { 1.25 }) }
}

/// A side rounded to a whole multiple of 8 pixels, `add` 0.5 for the nearest.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a side of a picture: small, never negative"
)]
fn eights(v: f64, add: f64) -> u32 {
    (v / 8.0 + add) as u32 * 8
}

/// The picture for an output height at ratio `r`, at most `max` pixels with the shape kept.
fn wide_size(out_h: u32, r: f64, max: f64) -> Size {
    let (mut w, mut h) = (eights(f64::from(out_h) * r, 0.5), out_h);
    if f64::from(w) * f64::from(h) > max {
        // (at 48:9, 24 rows keep both sides multiples of 8 without changing the ratio)
        let step = if (r - 48.0 / 9.0).abs() < f64::EPSILON { 24.0 } else { 8.0 };
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a picture's height")]
        {
            h = ((max / r).sqrt() / step) as u32 * step as u32;
        }
        w = eights(f64::from(h) * r, 0.0);
    }
    (w, h)
}

/// The picture for `out` drawn at ratio `r`: an output already that shape and a size the game takes keeps its own pixels
/// when that is more than `max` (a 7680x2160 screen's native mode), unless the run set the budget (`chosen_max`).
fn wide_picture(out: Size, r: f64, max: f64, chosen_max: bool) -> Size {
    let picture = wide_size(out.1, r, max);
    if chosen_max || out.1 == 0 || !valid(out) {
        return picture;
    }
    let got = ratio(out);
    let off = if got > r { got / r - 1.0 } else { r / got - 1.0 };
    if off <= 0.02 && pixels(out) > pixels(picture) { out } else { picture }
}

/// The Output resolution when none is chosen: the game's 2560x1440, or the main screen's own size where that has fewer
/// pixels.
#[must_use]
pub fn default_size(screen: Option<Size>) -> Size {
    let s = rounded(screen.unwrap_or_default());
    if pixels(s) < 2560 * 1440 && valid(s) { s } else { (2560, 1440) }
}

/// What the screens are now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Screens {
    /// The display modes of the monitor the window is on (none where they are not known: Linux).
    pub modes: Vec<Size>,
    /// That monitor's size.
    pub window: Option<Size>,
    /// The main monitor's size.
    pub main: Option<Size>,
}

/// How the run was started.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Start {
    /// The Profile is Handheld: the game's own picture.
    pub handheld: bool,
    /// The VR Headset row is on: the picture may be narrower than 5:4.
    pub headset: bool,
    /// The saved Aspect ratio follows the monitor (`ultrawide=1`).
    pub ultrawide: bool,
    /// The Output resolution it started with (`(0, 0)` the game's own).
    pub size: Size,
    /// `HOS_DISPLAY_MODES`.
    pub forced_modes: Option<String>,
    /// `HOS_WIDE_MAX_PX`, when it is one that counts.
    pub max_pixels: Option<u32>,
    /// `HOS_ASPECT` chose the run's picture: no monitor's shape for a new install's size.
    pub aspect_set: bool,
}

/// The sizes and shapes of this PC.
#[derive(Debug, Default)]
pub struct Output {
    start: Start,
    /// The game's own, then the sizes offered: fixed once read.
    sizes: Vec<Size>,
    /// The player's own size, when it is none of them.
    custom: Option<Size>,
    /// Sizes met while running: their shapes are offered too.
    extras: Vec<Size>,
    screens: Screens,
    /// The sizes were read once the game had a window: its monitor's, not the one guessed before there was one.
    windowed: bool,
    /// The monitor the host widened the picture to at the start: the window's as first read, before there was a window
    /// (the saved fullscreen monitor when Fullscreen is on, else the main one: `hos_monitor_screen_size`,
    /// host/hos_main.c), kept while the window moves.
    widened: Option<Size>,
}

/// A screen's own size among the modes, and its shape at the most pixels a picture takes when the size itself is past
/// what the game accepts.
fn add_screen(modes: &mut Vec<Size>, screen: Size, max: f64) {
    modes.push(screen);
    if screen.1 != 0 && !valid(rounded(screen)) {
        let scaled = wide_size(screen.1, clamp_ratio(ratio(screen), false), max);
        if shape(scaled) == shape(screen) {
            modes.push(scaled);
        }
    }
}

impl Output {
    /// The lists for a run started as `start`, the screens as they are.
    #[must_use]
    pub fn new(start: Start, screens: Screens) -> Self {
        let mut o = Output { start, screens, ..Output::default() };
        o.widened = o.screens.window.or(o.screens.main);
        let forced = o.start.forced_modes.as_deref().map(parse_list);
        let mut modes = forced.clone().unwrap_or_else(|| o.screens.modes.clone());
        if forced.is_none() {
            let (window, main) = (o.screens.window, o.main());
            // (no modes but a screen's size: the sizes offered before, with the screen's)
            if modes.is_empty() && (window.is_some() || main.is_some()) {
                modes.extend(BEFORE);
            }
            let max = o.max_pixels();
            for screen in [window, main].into_iter().flatten() {
                add_screen(&mut modes, screen, max);
            }
        }
        o.sizes.push(GAME);
        o.sizes.extend(with_common(&offered(&modes)).into_iter().filter(|&s| s != GAME));
        if o.sizes.len() == 1 {
            o.sizes.extend(BEFORE);
            o.sizes[1..].sort_unstable();
        }
        // (past LISTED: the largest kept, in their order)
        if o.sizes.len() > 1 + LISTED {
            let mut by_size: Vec<Size> = o.sizes[1..].to_vec();
            by_size.sort_unstable_by_key(|&s| std::cmp::Reverse(pixels(s)));
            let cut = pixels(by_size[LISTED - 1]);
            let mut ties = LISTED - o.sizes[1..].iter().filter(|&&s| pixels(s) > cut).count();
            let mut kept = vec![GAME];
            for &s in &o.sizes[1..] {
                if pixels(s) > cut || (pixels(s) == cut && ties > 0) {
                    ties -= usize::from(pixels(s) == cut);
                    kept.push(s);
                }
            }
            o.sizes = kept;
        }
        let started = rounded(o.start.size);
        if valid(started) && !o.sizes.contains(&started) {
            o.custom = Some(started);
        }
        o
    }

    /// A line for the log: how many sizes, whose they are, and the shapes.
    #[must_use]
    pub fn summary(&self) -> String {
        let from = if self.start.forced_modes.is_some() { "HOS_DISPLAY_MODES" } else { "the screen's modes" };
        let own = if self.custom.is_some() { ", and one of the player's own" } else { "" };
        format!(
            "output: the Output resolution's sizes: {} ({from}, with the common sizes of their shapes, and the game's own){own}; shapes {}",
            self.sizes.len() + usize::from(self.custom.is_some()),
            shapes(&self.all()).join(", ")
        )
    }

    fn main(&self) -> Option<Size> {
        self.screens.main.or(self.screens.window)
    }

    /// The monitor the host widened the picture to ([`Output::widened`]), else the main one.
    fn widened_to(&self) -> Option<Size> {
        self.widened.or_else(|| self.main())
    }

    fn max_pixels(&self) -> f64 {
        f64::from(self.start.max_pixels.unwrap_or(5120 * 2160))
    }

    fn all(&self) -> Vec<Size> {
        self.sizes.iter().copied().chain(self.custom).chain(self.extras.iter().copied()).collect()
    }

    /// A size chosen while running (previewed, or typed): one the list has not is the player's own from now on (the
    /// Custom entry), the one before kept for its shape. Its shape is offered from now on.
    pub fn chose(&mut self, size: Size) {
        let size = rounded(size);
        if !valid(size) || self.sizes.contains(&size) {
            return;
        }
        if let Some(before) = self.custom.replace(size)
            && before != size
        {
            self.keep(before);
        }
        self.extras.retain(|&s| s != size);
    }

    /// A size whose shape is offered from now on.
    fn keep(&mut self, size: Size) {
        if valid(size) && !self.all().contains(&size) {
            self.extras.push(size);
        }
    }

    /// Whether `screens`' sizes are the ones last read.
    #[must_use]
    pub fn same_sizes(&self, window: Option<Size>, main: Option<Size>) -> bool {
        (self.screens.window, self.screens.main) == (window, main)
    }

    /// Whether the sizes were read once the game had a window.
    #[must_use]
    pub fn windowed(&self) -> bool {
        self.windowed
    }

    /// The window is there: the sizes read again, from its monitor. The sizes chosen since stay offered.
    pub fn relist(&mut self, screens: Screens) {
        let mut next = Output::new(std::mem::take(&mut self.start), screens);
        for &size in &self.extras {
            next.keep(size);
        }
        if let Some(size) = self.custom {
            next.chose(size);
        }
        next.windowed = true;
        next.widened = self.widened.or(next.widened);
        *self = next;
    }

    /// The screens as they are now: the window moved to another monitor, or its size changed. Its sizes' shapes are
    /// offered from now on; the sizes listed stay as read.
    pub fn follow(&mut self, screens: Screens) {
        if screens == self.screens {
            return;
        }
        self.screens = screens;
        if self.start.forced_modes.is_some() {
            return;
        }
        let Some(window) = self.screens.window else { return };
        let mut modes = self.screens.modes.clone();
        add_screen(&mut modes, window, self.max_pixels());
        // (its shapes offered; Custom stays the player's own)
        for s in with_common(&offered(&modes)) {
            self.keep(s);
        }
    }

    /// The window's monitor's shape, when it is one offered.
    fn monitor_shape(&self, shapes: &[String]) -> Option<String> {
        let name = shape(self.screens.window.or(self.screens.main)?);
        shapes.contains(&name).then_some(name)
    }

    /// The shape of the monitor the host widened the picture to, when it is one offered.
    fn host_shape(&self, shapes: &[String]) -> Option<String> {
        let name = shape(self.widened_to()?);
        shapes.contains(&name).then_some(name)
    }

    /// The ratio of the monitor the host widened the picture to ([`Output::widened`]), 0 not known.
    #[must_use]
    pub fn widened_ratio(&self) -> f64 {
        self.widened_to().map_or(0.0, ratio)
    }

    /// The Output resolution the Aspect ratio set to `monitor` (its monitor's shape, else the game's 16:9) moves `size`
    /// to, at the widened-to monitor's shape ([`monitor_size`], [`game_size`]): `None` where there is none (a 16:9
    /// monitor, a size of a third shape or already that picture, one the game cannot draw). The way back takes a
    /// listed 16:9 size of that height within 8 pixels (1360x768 from 1832x768, not 1368x768), so a size comes back as
    /// it went.
    #[must_use]
    pub fn aspect_output(&self, size: Size, monitor: bool) -> Option<Size> {
        let r = self.widened_ratio();
        if monitor {
            return monitor_size(size, r).filter(|&s| valid(s));
        }
        let back = game_size(size, r)?;
        let listed = self
            .all()
            .into_iter()
            .filter(|&(w, h)| h == back.1 && !own_shape((w, h)) && w.abs_diff(back.0) <= 8 && valid((w, h)))
            .min_by_key(|&(w, _)| w.abs_diff(back.0));
        Some(listed.unwrap_or(back)).filter(|&s| valid(s))
    }

    /// Whether the host widens a 16:9 Output resolution to `twin` ([`monitor_size`]'s) as it is: one within its widening
    /// budget (`HOS_WIDE_MAX_PX`, 5120x2160's pixels), which it otherwise draws shorter.
    #[must_use]
    pub fn widens_to(&self, twin: Size) -> bool {
        f64::from(twin.0) * f64::from(twin.1) <= self.max_pixels()
    }

    /// The Aspect ratio an Output resolution of `size` draws: `Some(true)` the widened-to monitor's shape, `Some(false)`
    /// the game's 16:9 (a 16:9 size, the game's own); `None` for a third shape, on a 16:9 monitor or one not known.
    #[must_use]
    pub fn output_aspect(&self, size: Size) -> Option<bool> {
        let r = self.widened_ratio();
        if !shaped_monitor(r) {
            return None;
        }
        if !own_shape(size) {
            Some(false)
        } else if same_shape(size, r) {
            Some(true)
        } else {
            None
        }
    }

    /// Whether the Aspect ratio, with the Output resolution `size` and `ultrawide=` saved, is the widened-to monitor's
    /// shape (what the pipeline list's "Ultrawide on" says).
    #[must_use]
    pub fn follows_screen(&self, size: Size, ultrawide: bool) -> bool {
        self.follows(size, ultrawide, &shapes(&self.all()))
    }

    fn follows(&self, size: Size, ultrawide: bool, shapes: &[String]) -> bool {
        let host = self.host_shape(shapes);
        let monitor = self.monitor_shape(shapes);
        let named = |name: &str| {
            if shapes.iter().any(|s| s == name) { Some(name.to_owned()) } else { Some("16:9".to_owned()) }
        };
        let started = rounded(size);
        // (None: Monitor's shape, a value of its own where the monitor's is not known)
        let chosen = if valid(started) && own_shape(started) {
            named(&shape(started))
        } else if !ultrawide {
            named("16:9")
        } else {
            host.clone().or_else(|| monitor.clone())
        };
        let Some(chosen) = chosen else { return true };
        match host {
            Some(h) => chosen == h,
            None => monitor.is_some_and(|m| m == chosen),
        }
    }

    /// The picture a listed size makes, and whether it is the window's monitor's own size: a size of a shape of its own
    /// that shape, a 16:9 one itself (the Aspect ratio's monitor's shape is a size of its own, [`Output::aspect_output`]).
    fn picture(&self, size: Size) -> (Size, bool) {
        let mut out = size;
        if !self.start.handheld && own_shape(out) {
            let want = ratio(out);
            if want > WIDE * 1.01 || (want > 1.0 && want < WIDE * 0.99) {
                let chosen = self.start.max_pixels.is_some();
                out = wide_picture(out, clamp_ratio(want, self.start.headset), self.max_pixels(), chosen);
            }
        }
        let native =
            !self.start.handheld && self.screens.window.or(self.screens.main).is_some_and(|s| out == rounded(s));
        (out, native)
    }

    /// The sizes, the shapes and the default size into the capabilities.
    pub fn capabilities(&self, c: &mut LsCapabilities) {
        let shapes = shapes(&self.all());
        let side = |v: u32| u16::try_from(v).unwrap_or(u16::MAX);
        let mut n = 0;
        // (the last place the Custom entry's)
        let room = c.sizes.len().saturating_sub(1);
        for &size in self.sizes.iter().skip(1) {
            let Some(z) = c.sizes.get_mut(n).filter(|_| n < room) else { break };
            let (picture, native) = self.picture(size);
            *z = Default::default();
            (z.w, z.h) = (side(size.0), side(size.1));
            (z.picture_w, z.picture_h) = (side(picture.0), side(picture.1));
            z.native = u8::from(native);
            n += 1;
        }
        // (Custom: the player's own size, or none yet)
        if let Some(z) = c.sizes.get_mut(n) {
            *z = Default::default();
            if let Some(custom) = self.custom.filter(|s| !self.sizes.contains(s)) {
                (z.w, z.h) = (side(custom.0), side(custom.1));
                (z.picture_w, z.picture_h) = (z.w, z.h);
            }
            z.custom = 1;
            n += 1;
        }
        c.n_sizes = u16::try_from(n).unwrap_or(0);

        // (the Aspect ratio's value past its own Game's 16:9: the shape of the monitor the host widened to,
        // `ultrawide=1`, the one other picture the host draws (the saved fullscreen monitor when Fullscreen is on, else
        // the main one, not the window's now); "" where it is not known or not offered, Monitor's shape)
        let monitor = self.host_shape(&shapes).unwrap_or_default();
        for field in &mut c.aspects {
            field.fill(0);
        }
        let at = monitor.len().min(c.aspects[0].len() - 1);
        c.aspects[0][..at].copy_from_slice(&monitor.as_bytes()[..at]);
        (c.n_aspects, c.aspect_monitors) = (1, 1);
        // (a new install's size, as the host started it: the default at the monitor's shape where the Aspect ratio
        // says so, the picture the host widened it to)
        let boot = default_size(self.main());
        let boot = (self.start.ultrawide && !self.start.handheld && !self.start.aspect_set)
            .then(|| self.aspect_output(boot, true))
            .flatten()
            .unwrap_or(boot);
        (c.boot_output_w, c.boot_output_h) = boot;

        let mut h = std::collections::hash_map::DefaultHasher::new();
        (c.generation, c.aspects, c.aspect_monitors, c.boot_output_w, c.boot_output_h).hash(&mut h);
        for z in &c.sizes[..n] {
            (z.w, z.h, z.picture_w, z.picture_h, z.native, z.custom).hash(&mut h);
        }
        c.generation = h.finish();
    }
}

#[cfg(test)]
mod tests;
