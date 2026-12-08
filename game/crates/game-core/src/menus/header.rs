//! The Achievements prototype's five tabs in the native pause header.

use std::sync::Mutex;
use std::sync::atomic::Ordering;

use crate::layout::menus as layout;
use crate::mem::{self, Field};

const FIRST_CATEGORY: u64 = 8;
pub(super) const LEFT_ICON_OUTSET: f32 = 48.0;
const SELECTION_GROUP: u64 = 3;
const SELECTION_PANE: u64 = 5;
const PANE_LOCAL_ALPHA: Field<f32> = Field::new(0x74);
const PANE_DIRTY_ALPHA: u32 = 1 << 5;
const SELECTION_FADE_NS: i64 = 100_000_000;
const ACHIEVEMENTS_X: f32 = 388.8;
const STOCK_SELECTION_WIDTH: f32 = 540.0;
// The art inside the picture's clear side margins fills one 396-unit tab at this width.
const SELECTION_WIDTH: f32 = 456.0;
// Achievements has a wider slot to leave room around its longer caption.
const ACHIEVEMENTS_WIDTH: f32 = 492.0;

// Vertical offsets and turns, by source category. They bring the masks' lower edges back to the
// parchment outline after moving and narrowing them. The plus-menu masks have different curves.
const NATIVE_FITS: [(f32, f32); 4] = [(-5.7, 0.0025), (-4.1, 0.015), (2.2, 0.0237), (-5.7, 0.0013)];
const ACHIEVEMENTS_FITS: [(f32, f32); 4] = [(13.1, -0.0878), (-3.8, -0.0511), (-3.8, -0.0099), (12.7, 0.0277)];

static HEADER: Mutex<Header> = Mutex::new(Header { body: 0, overlay: 0, moved: false, highlight: Highlight::new() });
const WORLD_Y: Field<f32> = Field::new(0x50);

#[derive(Debug, PartialEq)]
struct Selection {
    x: f32,
    y: f32,
    turn: f32,
    width: f32,
}

fn selection(category: usize, enabled: bool, achievements: bool) -> Selection {
    if !enabled {
        return Selection { x: 0.0, y: 0.0, turn: 0.0, width: STOCK_SELECTION_WIDTH };
    }
    if achievements {
        let (y, turn) = ACHIEVEMENTS_FITS[category];
        return Selection {
            // Widescreen spreads the parent caption and the mask's width. Apply its spread to
            // this child offset too, so both neighbouring masks reach the same caption.
            x: (ACHIEVEMENTS_X - layout::PAUSE_CAPTIONS[category].2) * super::tab_spread(),
            y,
            turn,
            width: ACHIEVEMENTS_WIDTH,
        };
    }
    let (y, turn) = NATIVE_FITS[category];
    Selection { x: 0.0, y, turn, width: SELECTION_WIDTH }
}

struct Header {
    body: u64,
    overlay: u64,
    moved: bool,
    highlight: Highlight,
}

impl Header {
    fn clear_overlay(&mut self) {
        self.overlay = 0;
        self.moved = false;
        self.highlight = Highlight::new();
    }
}

pub(super) fn scene_started(screen: u64) {
    let mut header = super::lock(&HEADER);
    header.body = screen;
    header.clear_overlay();
}

pub(super) fn scene_gone(screen: u64) {
    let mut header = super::lock(&HEADER);
    if screen == header.body {
        header.body = 0;
        header.clear_overlay();
    } else if screen == header.overlay {
        header.clear_overlay();
    }
}

#[derive(Default)]
struct Highlight {
    tab: Option<i32>,
    start: i64,
    stock_alpha: [Option<(u64, f32)>; 4],
}

impl Highlight {
    const fn new() -> Self {
        Self { tab: None, start: 0, stock_alpha: [None; 4] }
    }

    fn sample(&mut self, now: i64, tab: Option<i32>) -> Option<(i32, f32)> {
        if self.tab != tab {
            self.tab = tab;
            self.start = now;
        }
        let tab = tab?;
        let elapsed = now - self.start;
        if tab != super::ACHIEVEMENTS && elapsed >= SELECTION_FADE_NS {
            return None;
        }
        // The native mask fades in quickly on the first frame, then reaches full alpha over six frames.
        let progress = (elapsed as f32 / SELECTION_FADE_NS as f32).clamp(0.0, 1.0);
        Some((tab, (3.0 * progress).min(0.4 + 0.6 * progress)))
    }
}

fn mask_opacity(desired: f32, native: f32) -> f32 {
    if desired == 0.0 {
        0.0
    } else if native > desired {
        desired / native
    } else {
        1.0
    }
}

/// One of the overlay's live layouts, with its names still in resource order.
pub(crate) struct PaneTable {
    panes: u64,
    names: u64,
    count: u64,
}

impl PaneTable {
    pub(crate) fn read(table: u64, name: &str) -> Option<Self> {
        let res = layout::OVERLAY_RESOURCE.read_ptr(table)?;
        let name_ptr = layout::OVERLAY_NAME.read_ptr(res)?;
        (super::text_at(name_ptr, 24) == name).then_some(())?;
        Some(Self {
            panes: layout::OVERLAY_PANES.read_ptr(table)?,
            names: layout::OVERLAY_PANE_NAMES.read_ptr(res)?,
            count: u64::from(layout::OVERLAY_PANE_COUNT.read(table)?),
        })
    }

    pub(super) fn screen(screen: u64, name: &str) -> Option<Self> {
        let table = layout::OVERLAY_TABLE.read_ptr(layout::SCREEN_LAYOUT.read_ptr(screen)?)?;
        Self::read(table, name)
    }

    pub(crate) fn named(&self, name: &str) -> Option<u64> {
        (0..self.count).find_map(|index| self.pane(index, name))
    }

    pub(crate) fn pane(&self, index: u64, name: &str) -> Option<u64> {
        (index < self.count).then_some(())?;
        let name_ptr = mem::read_ptr(self.names, 8 * index)?;
        (super::text_at(name_ptr, 24) == name).then_some(self.panes + layout::OVERLAY_PANE_SIZE * index)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Animation {
    pub shown: bool,
    pub opacity: f32,
    pub y: f32,
}

impl Animation {
    fn read(table: &PaneTable, index: u64) -> Option<Self> {
        let root = table.pane(0, "RootPane")?;
        let layer = table.pane(index, "N_InOut_00")?;
        // Closing the native screen hides its root but leaves the child animation at its last value.
        let shown = [root, layer]
            .into_iter()
            .all(|pane| mem::read::<u32>(pane, layout::GUIDE_PANE_FLAGS).is_some_and(|flags| flags & 1 != 0));
        if !shown {
            return Some(Self::default());
        }
        let opacity = Self::opacity(layer)?;
        let y = WORLD_Y.read(layer)?;
        y.is_finite().then_some(Self { shown, opacity, y })
    }

    fn opacity(pane: u64) -> Option<f32> {
        let opacity = mem::read::<f32>(pane, layout::GUIDE_PANE_ALPHA)?;
        opacity.is_finite().then_some(opacity.clamp(0.0, 1.0))
    }

    pub(super) fn body(screen: u64) -> Self {
        PaneTable::screen(screen, "PlusMenu_00").and_then(|table| Self::read(&table, 9)).unwrap_or_default()
    }

    pub(super) fn header() -> Self {
        let header = super::lock(&HEADER);
        PaneTable::screen(header.overlay, "MenuOverlay_00")
            .and_then(|table| {
                let mut animation = Self::read(&table, 3)?;
                if animation.shown {
                    // The native category lettering fades separately from the moving header parchment.
                    let category = table.pane(FIRST_CATEGORY + 2, "Pa_Category_02")?;
                    let part = layout::OVERLAY_PANE_PART.read_ptr(category)?;
                    let category = PaneTable::read(part + layout::OVERLAY_PART_SUBLAYOUT, "PaMenuCategory_00")?;
                    animation.opacity = Self::opacity(category.pane(7, "N_Text_00")?)?;
                }
                Some(animation)
            })
            .unwrap_or_default()
    }
}

fn set(pane: u64, field: Field<f32>, value: f32) -> bool {
    field.read(pane).is_some_and(|current| current != value && field.write(pane, value))
}

fn dirty(pane: u64, flags: u32) {
    if let Some(bits) = mem::read::<u32>(pane, 0) {
        let _ = mem::write(pane, 0, bits | flags);
    }
}

fn fit_selection(caption: u64, fit: &Selection, opacity: Option<f32>, stock_alpha: &mut Option<(u64, f32)>) {
    let Some(part) = layout::OVERLAY_PANE_PART.read_ptr(caption) else { return };
    let Some(table) = PaneTable::read(part + layout::OVERLAY_PART_SUBLAYOUT, "PaMenuCategory_00") else { return };
    let Some(pane) = table.pane(SELECTION_PANE, "P_PlusMenuBg_00") else { return };

    let moved = set(pane, layout::OVERLAY_PANE_OWN_X, fit.x)
        | set(pane, layout::OVERLAY_PANE_OWN_Y, fit.y)
        | set(pane, layout::OVERLAY_PANE_OWN_TURN, fit.turn);
    let resized = set(pane, layout::OVERLAY_PANE_WIDTH, fit.width);
    if moved || resized {
        dirty(pane, layout::OVERLAY_DIRTY_TRANSFORM | layout::OVERLAY_DIRTY_RECT);
    }
    let local_alpha = if let Some(desired) = opacity {
        let Some(stock) = stock_alpha
            .filter(|(saved_pane, _)| *saved_pane == pane)
            .map(|(_, alpha)| alpha)
            .or_else(|| PANE_LOCAL_ALPHA.read(pane))
        else {
            return;
        };
        *stock_alpha = Some((pane, stock));
        let native =
            table.pane(SELECTION_GROUP, "N_Bg_00").and_then(|group| PANE_LOCAL_ALPHA.read(group)).unwrap_or(1.0);
        // Keep any native fade already in progress. Attenuate the picture only when its highlight would be brighter.
        Some(stock * mask_opacity(desired, native))
    } else {
        stock_alpha.take().filter(|(saved_pane, _)| *saved_pane == pane).map(|(_, alpha)| alpha)
    };
    if let Some(alpha) = local_alpha
        && set(pane, PANE_LOCAL_ALPHA, alpha)
    {
        dirty(pane, PANE_DIRTY_ALPHA);
    }
}

/// Keep the selected mask centred on its caption and fade it when the visible tab changes.
pub(super) fn update(screen: u64, now: i64, enabled: bool, achievements: bool) -> bool {
    if super::peek64(screen) != layout::PAUSE_OVERLAY_VTABLE {
        return false;
    }
    let mut header = super::lock(&HEADER);
    if header.body == 0 || (!enabled && !header.moved) {
        return false;
    }
    let Some(table) = PaneTable::screen(screen, "MenuOverlay_00") else { return false };
    if header.overlay != screen {
        header.clear_overlay();
        header.overlay = screen;
    }

    let shown = enabled && Animation::read(&table, 3).is_some_and(|animation| animation.shown);
    let tab = if !shown {
        None
    } else if achievements {
        Some(super::ACHIEVEMENTS)
    } else {
        super::slide::highlight_tab()
    };
    let target = header.highlight.sample(now, tab);
    let stock_category = super::NATIVE_PAGE.load(Ordering::Relaxed);
    let selected = target.map(|(tab, opacity)| {
        let category = match tab {
            super::ACHIEVEMENTS if stock_category < 0 => super::ITEMS,
            super::ACHIEVEMENTS => stock_category,
            super::PUBLIC_SYSTEM => super::SYSTEM,
            _ => tab,
        };
        (category as usize, tab == super::ACHIEVEMENTS, opacity)
    });
    for (i, &(name, stock, spaced)) in layout::PAUSE_CAPTIONS.iter().enumerate() {
        let Some(pane) = table.pane(FIRST_CATEGORY + i as u64, name) else { continue };
        let (from, to) = if enabled { (stock, spaced) } else { (spaced, stock) };
        if layout::OVERLAY_PANE_OWN_X.read(pane) == Some(from) && layout::OVERLAY_PANE_OWN_X.write(pane, to) {
            dirty(pane, layout::OVERLAY_DIRTY_TRANSFORM);
        }
        let achievements = selected.is_some_and(|(category, achievements, _)| category == i && achievements);
        let opacity = selected.map(|(category, _, opacity)| if category == i { opacity } else { 0.0 });
        fit_selection(pane, &selection(i, enabled, achievements), opacity, &mut header.highlight.stock_alpha[i]);
    }
    if let Some(left) = table.pane(13, "T_BtnL_00") {
        // Collection's lettering reaches farther toward its icon than System's does.
        let stock = -990.0;
        let spaced = stock - LEFT_ICON_OUTSET;
        let (from, to) = if enabled { (stock, spaced) } else { (spaced, stock) };
        if layout::OVERLAY_PANE_OWN_X.read(left) == Some(from) && layout::OVERLAY_PANE_OWN_X.write(left, to) {
            dirty(left, layout::OVERLAY_DIRTY_TRANSFORM);
        }
    }
    header.moved = enabled;
    shown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_native_selection_mask_centres_on_the_active_tab() {
        let _alone = super::super::lock(&super::super::MENU_STATE);
        super::super::set_tab_spread(1.0);
        for (i, &(_, _, caption_x)) in layout::PAUSE_CAPTIONS.iter().enumerate() {
            let native = selection(i, true, false);
            let achievements = selection(i, true, true);
            assert_eq!(native.x, 0.0);
            assert!((caption_x + achievements.x - ACHIEVEMENTS_X).abs() < 0.001);
            assert!(native.width < achievements.width);
            assert!(achievements.width < STOCK_SELECTION_WIDTH);
            assert_eq!(selection(i, false, true), Selection { x: 0.0, y: 0.0, turn: 0.0, width: 540.0 });
        }
    }

    #[test]
    fn the_achievements_mask_has_the_same_center_from_items_and_system_in_extended() {
        let _alone = super::super::lock(&super::super::MENU_STATE);
        let spread = 1.34375;
        super::super::set_tab_spread(spread);
        let centers = [super::super::ITEMS as usize, super::super::SYSTEM as usize]
            .map(|i| layout::PAUSE_CAPTIONS[i].2 * spread + selection(i, true, true).x);
        super::super::set_tab_spread(1.0);
        for center in centers {
            assert!((center - ACHIEVEMENTS_X * spread).abs() < 0.001);
        }
    }

    #[test]
    fn the_highlight_fades_in_at_each_stop_on_either_side_of_achievements() {
        use crate::menus::{ACHIEVEMENTS, ITEMS, PUBLIC_SYSTEM};

        for (start, end) in [(ITEMS, PUBLIC_SYSTEM), (PUBLIC_SYSTEM, ITEMS)] {
            let mut fade = Highlight::default();
            assert_eq!(fade.sample(0, Some(start)), Some((start, 0.0)));
            assert_eq!(fade.sample(SELECTION_FADE_NS, Some(start)), None);

            let arrive = SELECTION_FADE_NS * 2;
            assert_eq!(fade.sample(arrive, Some(ACHIEVEMENTS)), Some((ACHIEVEMENTS, 0.0)));
            let (_, halfway) = fade.sample(arrive + SELECTION_FADE_NS / 2, Some(ACHIEVEMENTS)).unwrap();
            assert!((halfway - 0.7).abs() < f32::EPSILON);
            assert_eq!(fade.sample(arrive + SELECTION_FADE_NS, Some(ACHIEVEMENTS)), Some((ACHIEVEMENTS, 1.0)));

            let leave = SELECTION_FADE_NS * 4;
            assert_eq!(fade.sample(leave, Some(end)), Some((end, 0.0)));
            assert_eq!(fade.sample(leave + SELECTION_FADE_NS, Some(end)), None);
            assert_eq!(fade.sample(leave + SELECTION_FADE_NS, None), None);
        }
    }

    #[test]
    fn the_picture_respects_the_native_groups_fade() {
        assert_eq!(mask_opacity(0.0, 0.0), 0.0);
        assert_eq!(mask_opacity(0.0, 1.0), 0.0);
        assert_eq!(mask_opacity(0.4, 0.2), 1.0);
        assert_eq!(mask_opacity(0.4, 0.8), 0.5);
    }

    #[test]
    fn closing_the_pause_root_hides_its_overlay_even_with_an_opaque_child() {
        use host_sys::fake;

        const ROOT: u64 = 0x8450_0000;
        const LAYER: u64 = ROOT + layout::OVERLAY_PANE_SIZE;
        const NAMES: u64 = ROOT + 0x200;
        const TEXT: u64 = ROOT + 0x300;

        fake::reset();
        fake::map(ROOT, 0x400);
        fake::write_u64(NAMES, TEXT);
        fake::write_u64(NAMES + 8, TEXT + 32);
        fake::write(TEXT, b"RootPane\0");
        fake::write(TEXT + 32, b"N_InOut_00\0");
        let read = || Animation::read(&PaneTable { panes: ROOT, names: NAMES, count: 2 }, 1).unwrap();
        fake::write_u32(ROOT + layout::GUIDE_PANE_FLAGS, 1);
        fake::write_u32(LAYER + layout::GUIDE_PANE_FLAGS, 1);
        fake::write_u32(LAYER + layout::GUIDE_PANE_ALPHA, 0.25f32.to_bits());
        fake::write_u32(LAYER + WORLD_Y.offset(), (-24.0f32).to_bits());
        assert_eq!(read(), Animation { shown: true, opacity: 0.25, y: -24.0 });

        fake::write_u32(LAYER + layout::GUIDE_PANE_ALPHA, 1.0f32.to_bits());
        fake::write_u32(ROOT + layout::GUIDE_PANE_FLAGS, 0);
        assert_eq!(read(), Animation::default());

        fake::write_u32(ROOT + layout::GUIDE_PANE_FLAGS, 1);
        fake::write_u32(LAYER + layout::GUIDE_PANE_FLAGS, 0);
        assert_eq!(read(), Animation::default());
        fake::reset();
    }

    #[test]
    fn the_live_category_picture_is_refit_and_restored() {
        use host_sys::fake;

        let _alone = super::super::lock(&super::super::MENU_STATE);
        super::super::set_tab_spread(1.0);

        const BASE: u64 = 0x8450_0000;
        const PART: u64 = BASE + 0x1000;
        const TABLE: u64 = PART + 0xa8;
        const RESOURCE: u64 = BASE + 0x2000;
        const NAMES: u64 = BASE + 0x3000;
        const TEXT: u64 = BASE + 0x4000;
        const PANES: u64 = BASE + 0x5000;
        const PICTURE: u64 = PANES + 5 * 0xb0;

        fake::reset();
        fake::map(BASE, 0x6000);
        fake::write_u64(BASE + 8, PART);
        fake::write_u64(TABLE + 0xf8, RESOURCE);
        fake::write_u64(TABLE + 0x100, PANES);
        fake::write_u32(TABLE + 0x13c, 10);
        fake::write_u64(RESOURCE + 0x18, TEXT);
        fake::write_u64(RESOURCE + 0x20, NAMES);
        fake::write_u64(NAMES + 5 * 8, TEXT + 32);
        fake::write(TEXT, b"PaMenuCategory_00\0");
        fake::write(TEXT + 32, b"P_PlusMenuBg_00\0");
        fake::write_u32(PICTURE + 0x58, STOCK_SELECTION_WIDTH.to_bits());
        fake::write_u32(PICTURE + PANE_LOCAL_ALPHA.offset(), 0.8_f32.to_bits());

        let mut stock_alpha = None;
        let fit = selection(2, true, true);
        fit_selection(BASE, &fit, None, &mut stock_alpha);
        assert_eq!(mem::read::<f32>(PICTURE, 0x6c), Some(ACHIEVEMENTS_X));
        assert_eq!(mem::read::<f32>(PICTURE, 0x70), Some(fit.y));
        assert_eq!(mem::read::<f32>(PICTURE, 0x68), Some(fit.turn));
        assert_eq!(mem::read::<f32>(PICTURE, 0x58), Some(ACHIEVEMENTS_WIDTH));
        assert_eq!(mem::read::<u32>(PICTURE, 0), Some(0x44));

        fit_selection(BASE, &fit, Some(0.0), &mut stock_alpha);
        assert_eq!(PANE_LOCAL_ALPHA.read(PICTURE), Some(0.0));
        assert_eq!(mem::read::<u32>(PICTURE, 0), Some(0x64));
        fit_selection(BASE, &selection(2, false, false), None, &mut stock_alpha);
        assert_eq!(PANE_LOCAL_ALPHA.read(PICTURE), Some(0.8));
        assert_eq!(mem::read::<f32>(PICTURE, 0x6c), Some(0.0));
        assert_eq!(mem::read::<f32>(PICTURE, 0x70), Some(0.0));
        assert_eq!(mem::read::<f32>(PICTURE, 0x68), Some(0.0));
        assert_eq!(mem::read::<f32>(PICTURE, 0x58), Some(STOCK_SELECTION_WIDTH));
        fake::reset();
    }
}
