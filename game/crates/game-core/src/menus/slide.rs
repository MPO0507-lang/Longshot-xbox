//! The fifth pause page travels with PlusMenu_00's page strip. The stock navigator still owns its four pages.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use game_sites::chain::{self, Handler, HandlerHandle};
use game_sites::{SiteCx, SiteId};

use crate::layout::menus as l;
use crate::mem::{self, Field};

use super::{ACHIEVEMENTS, ITEMS as ITEMS_PAGE, TAB_STEP_NS, header::PaneTable};

const STEP: f32 = super::ACHIEVEMENT_PAGE_STEP;
const SLIDE_NS: i64 = 330_000_000;
// Ten frames at 60 Hz. Keep the same duration at higher refresh rates.
const CONTENT_ENTER_NS: i64 = 10 * 1_000_000_000 / 60;
const ACHIEVEMENTS_X: f32 = -(ACHIEVEMENTS as f32) * STEP;
const PAPER_X: f32 = 11512.0;
const SYSTEM_PAPER: (u64, &str) = (18, "P_SystemBg_00");
const SYSTEM_CONTROLS: (u64, &str) = (25, "Pa_System_00");
const SIDEBAR_CLEAR_OFFSET: f32 = -STEP / 4.0;
const STRIP: [(u64, &str); 2] = [(10, "N_MenuChange_00"), (21, "N_MenuChange_01")];

static STRIPS: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static NATIVE_PAPER: AtomicU64 = AtomicU64::new(0);
static PAPER_CENTER_X: AtomicU32 = AtomicU32::new(f32::NAN.to_bits());
static ACHIEVEMENT_LAYERS: AtomicU64 = AtomicU64::new((f32::NAN.to_bits() as u64) << 32);
static TWEEN_X: AtomicU32 = AtomicU32::new(f32::NAN.to_bits());
static SCREEN_SCALE: AtomicU32 = AtomicU32::new(1.0f32.to_bits());
// The scene lock covers both publishing and applying guest pointers. A destructor clears
// them before the guest can put a different pane at the same address.
static SCENE: Mutex<Scene> = Mutex::new(Scene { screen: 0, placement_hook: None, placement_epoch: 0 });
static SLIDE: Mutex<Slide> = Mutex::new(Slide { seen: 0, x: 0.0, request: None, tween: None });

struct Scene {
    screen: u64,
    placement_hook: Option<HandlerHandle>,
    placement_epoch: u64,
}

impl Scene {
    fn owns(&self, screen: u64) -> bool {
        screen != 0 && self.screen == screen
    }

    fn stop_placement_hook(&mut self) {
        if let Some(handle) = self.placement_hook.take() {
            self.placement_epoch = self.placement_epoch.wrapping_add(1);
            chain::remove(handle);
        }
    }

    fn gone(&mut self, screen: u64) -> bool {
        if !self.owns(screen) {
            return false;
        }
        self.screen = 0;
        true
    }
}

fn clear_panes() {
    for slot in &STRIPS {
        slot.store(0, Relaxed);
    }
    NATIVE_PAPER.store(0, Relaxed);
    PAPER_CENTER_X.store(f32::NAN.to_bits(), Relaxed);
    TWEEN_X.store(f32::NAN.to_bits(), Relaxed);
    ACHIEVEMENT_LAYERS.store((u64::from(f32::NAN.to_bits())) << 32, Relaxed);
    SCREEN_SCALE.store(1.0f32.to_bits(), Relaxed);
    reset();
}

pub(super) fn scene_started(screen: u64) {
    let mut scene = super::lock(&SCENE);
    clear_panes();
    scene.stop_placement_hook();
    scene.screen = screen;
}

pub(super) fn scene_gone(screen: u64) {
    let mut scene = super::lock(&SCENE);
    if scene.gone(screen) {
        clear_panes();
        scene.stop_placement_hook();
    }
}

pub(super) fn suspend_placement() {
    super::lock(&SCENE).stop_placement_hook();
}

pub(super) fn body_animation(screen: u64) -> super::header::Animation {
    let scene = super::lock(&SCENE);
    if scene.owns(screen) { super::header::Animation::body(screen) } else { super::header::Animation::default() }
}

#[derive(Default)]
pub(super) struct AchievementLayers {
    pub(super) parchment_x: Option<f32>,
    pub(super) content_opacity: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Turn {
    target: i32,
    through_achievements: bool,
}

impl Turn {
    fn direct(target: i32) -> Self {
        Self { target, through_achievements: false }
    }
}

struct Tween {
    from: f32,
    stock_from: f32,
    turn: Turn,
    start: i64,
    native_samples: VecDeque<(i64, f32)>,
    replay_start: Option<i64>,
}

impl Tween {
    fn new(from: f32, stock_from: f32, turn: Turn, start: i64) -> Self {
        Self { from, stock_from, turn, start, native_samples: VecDeque::new(), replay_start: None }
    }

    fn destination(&self) -> f32 {
        -(self.turn.target as f32) * STEP
    }

    fn position(&mut self, elapsed: i64, stock_x: f32) -> f32 {
        let destination = self.destination();
        if !self.turn.through_achievements {
            return ease(self.from, destination, elapsed);
        }

        // A single native move spans the two slots. Use its one-page progress to approach
        // Achievements, then replay that motion at the same cadence as the native tab navigator.
        let center = ACHIEVEMENTS_X;
        let progress = if elapsed == 0 {
            0.0
        } else if (stock_x - destination).abs() < 4.0 {
            1.0
        } else {
            ((stock_x - self.stock_from) / (destination - self.stock_from)).clamp(0.0, 1.0)
        };
        if self.native_samples.is_empty() {
            self.native_samples.push_back((0, 0.0));
        }
        if let Some(&(time, previous)) = self.native_samples.back()
            && elapsed > time
        {
            self.native_samples.push_back((elapsed, progress.max(previous)));
        }
        // The native navigator can start the next step near the end of the first slide.
        // On a delayed frame, wait until the page is close enough to make that handoff.
        if self.replay_start.is_none() && (elapsed < TAB_STEP_NS || progress < 0.9) {
            return self.from + (center - self.from) * progress;
        }

        let playback = elapsed - *self.replay_start.get_or_insert(elapsed);
        while self.native_samples.get(1).is_some_and(|&(time, _)| time <= playback) {
            self.native_samples.pop_front();
        }
        let (time, progress) = self.native_samples[0];
        let replayed = self.native_samples.get(1).map_or(progress, |&(next_time, next_progress)| {
            progress + (next_progress - progress) * ((playback - time) as f32 / (next_time - time) as f32)
        });
        center + (destination - center) * replayed
    }
}

fn ease(from: f32, to: f32, elapsed: i64) -> f32 {
    let remaining = 1.0 - (elapsed as f32 / SLIDE_NS as f32).clamp(0.0, 1.0);
    to + (from - to) * remaining * remaining
}

#[derive(Default)]
struct Slide {
    seen: i64,
    x: f32,
    request: Option<Turn>,
    tween: Option<Tween>,
}

/// The native Items-to-System interval spans two pages after inserting Achievements.
fn expanded(x: f32) -> f32 {
    x - (-x - 2.0 * STEP).clamp(0.0, STEP)
}

// Widen the parchment's travel by the same amount as the canvas it has to clear.
fn parchment_offset(x: f32, extension: f32) -> f32 {
    x * ((STEP + 2.0 * extension) / STEP)
}

impl Slide {
    fn highlight_tab(&self) -> Option<i32> {
        if let Some(request) = self.request {
            return Some(if request.through_achievements { ACHIEVEMENTS } else { request.target });
        }
        let tween = self.tween.as_ref()?;
        let at_achievements =
            tween.turn.through_achievements && (tween.replay_start.is_none() || self.x == ACHIEVEMENTS_X);
        Some(if at_achievements { ACHIEVEMENTS } else { tween.turn.target })
    }

    fn layers(&self, now: i64, active: bool, right_extension: f32) -> AchievementLayers {
        let x = self.x - ACHIEVEMENTS_X;
        let parchment_x =
            ((active || self.tween.is_some()) && x.abs() < STEP).then(|| parchment_offset(x, right_extension));
        let content_opacity = if active && x == 0.0 {
            self.tween.as_ref().map_or(1.0, |tween| {
                let time_since_landing = now - tween.start - SLIDE_NS;
                (time_since_landing as f32 / CONTENT_ENTER_NS as f32).clamp(0.0, 1.0)
            })
        } else {
            0.0
        };
        AchievementLayers { parchment_x, content_opacity }
    }

    fn advance(&mut self, now: i64, stock_x: f32, active: bool) -> f32 {
        let stock_x = expanded(stock_x);
        if self.seen == 0 || now - self.seen >= super::MENU_UP_NS {
            // An already selected tab opens with the native pause animation. A new selection slides in.
            self.x = if active && self.request.is_none() { ACHIEVEMENTS_X } else { stock_x };
            self.tween = None;
        }
        self.seen = now;
        let request = self.request.take().or_else(|| {
            (active && self.tween.is_none() && self.x != ACHIEVEMENTS_X).then_some(Turn::direct(ACHIEVEMENTS))
        });
        if let Some(turn) = request
            && !self.tween.as_ref().is_some_and(|t| t.turn == turn)
        {
            self.tween = Some(Tween::new(self.x, stock_x, turn, now));
        }
        if let Some(tween) = &mut self.tween {
            let time = now - tween.start;
            let destination = tween.destination();
            self.x = tween.position(time, stock_x);
            let arrived = if tween.turn.through_achievements { self.x == destination } else { time >= SLIDE_NS };
            if tween.turn.target != ACHIEVEMENTS
                && (arrived && (stock_x - destination).abs() < 4.0 || time > 1_500_000_000)
            {
                self.tween = None;
                self.x = stock_x;
            }
        } else if !active {
            self.x = stock_x;
        }
        if self.tween.is_some() || active { self.x } else { f32::NAN }
    }
}

pub(super) fn reset() {
    *super::lock(&SLIDE) = Slide::default();
}

pub(super) fn select(page: i32) {
    super::lock(&SLIDE).request = (page >= 0).then_some(Turn::direct(page));
}

/// Once the native shoulder press lands, give the visible strip both steps across the inserted slot.
pub(super) fn cross_to(page: i32) {
    let mut slide = super::lock(&SLIDE);
    if slide.request.is_none() && slide.tween.is_none() {
        slide.request = Some(Turn { target: page, through_achievements: true });
    }
}

/// Keep additional native steps queued until the visible strip has caught up.
pub(super) fn crossing() -> bool {
    let slide = super::lock(&SLIDE);
    slide.request.or(slide.tween.as_ref().map(|t| t.turn)).is_some_and(|turn| turn.through_achievements)
}

pub(super) fn owns_motion() -> bool {
    f32::from_bits(TWEEN_X.load(Relaxed)).is_finite()
}

pub(super) fn at_items() -> bool {
    let _scene = super::lock(&SCENE);
    !owns_motion()
        && l::OVERLAY_PANE_OWN_X
            .read(STRIPS[1].load(Relaxed))
            .is_some_and(|x| (x + (ITEMS_PAGE as f32) * STEP).abs() <= 4.0)
}

pub(super) fn update(screen: u64, now: i64, enabled: bool, active: bool) -> AchievementLayers {
    if !enabled && STRIPS[0].load(Relaxed) == 0 {
        return AchievementLayers::default();
    }
    let mut scene = super::lock(&SCENE);
    if !scene.owns(screen) || super::peek64(screen) != l::SPRINT_MENU_VTABLES[0] {
        return AchievementLayers::default();
    }
    let Some(table) = l::SCREEN_LAYOUT
        .read_ptr(screen)
        .and_then(|lay| l::OVERLAY_TABLE.read_ptr(lay))
        .and_then(|table| PaneTable::read(table, "PlusMenu_00"))
    else {
        return AchievementLayers::default();
    };
    let [Some(back), Some(pages)] = STRIP.map(|(i, name)| table.pane(i, name)) else {
        return AchievementLayers::default();
    };
    let Some(stock_x) = l::OVERLAY_PANE_OWN_X.read(pages) else { return AchievementLayers::default() };
    // Disable can revoke the lease before this worker acquires the scene lock.
    let enabled = enabled && super::achievement_tab_enabled(now);
    let body_shown = enabled && super::header::Animation::body(screen).shown;
    if body_shown && scene.placement_hook.is_none() {
        let Some(site) = SiteId::by_name("ui.panePlaced") else { return AchievementLayers::default() };
        let epoch = scene.placement_epoch;
        let hook = Handler::Shared(Arc::new(move |cx| place_achievement_pane(cx, epoch)));
        match chain::add(site, 0, hook) {
            Ok(handle) => scene.placement_hook = Some(handle),
            Err(error) => {
                host_sys::log::warn(&format!("pause menu: could not install Achievements pane placement: {error}"));
                return AchievementLayers::default();
            }
        }
    }
    if let Some(controls) = table.pane(SYSTEM_CONTROLS.0, SYSTEM_CONTROLS.1) {
        set_slot(controls, 12840.0, enabled);
    }

    let extension = super::projection::pause_extension();
    let (right_extension, _) = super::projection::pause_layout_fit();
    let mut slide = super::lock(&SLIDE);
    let (visual, layers) = if body_shown {
        let visual = slide.advance(now, stock_x, active);
        (visual, slide.layers(now, active, right_extension))
    } else {
        *slide = Slide::default();
        (f32::NAN, AchievementLayers::default())
    };
    TWEEN_X.store(visual.to_bits(), Relaxed);
    ACHIEVEMENT_LAYERS.store(
        (u64::from(layers.parchment_x.unwrap_or(f32::NAN).to_bits()) << 32)
            | u64::from(layers.content_opacity.to_bits()),
        Relaxed,
    );
    // Keep the stock parchment on the Achievements side until its left edge has cleared the picture.
    // Both positions use the same pane so there is no overlay left over at the handoff.
    let clear_sidebar = SIDEBAR_CLEAR_OFFSET - (right_extension - extension).max(0.0);
    let achievements_paper = layers.parchment_x.is_some_and(|x| x >= clear_sidebar);
    let native_paper = table
        .pane(SYSTEM_PAPER.0, SYSTEM_PAPER.1)
        .filter(|&paper| set_slot(paper, PAPER_X, enabled && !achievements_paper));
    let paper_center = match (native_paper, layers.parchment_x) {
        (Some(paper), Some(x)) if achievements_paper && right_extension > 0.0 => {
            mark(paper);
            PAPER_X + ACHIEVEMENTS_X + x - extension
        }
        _ => f32::NAN,
    };
    let previous_center = f32::from_bits(PAPER_CENTER_X.swap(paper_center.to_bits(), Relaxed));
    let previous_paper = NATIVE_PAPER.swap(native_paper.unwrap_or(0), Relaxed);
    if native_paper == Some(previous_paper) && previous_center.is_finite() && !paper_center.is_finite() {
        mark(previous_paper);
    }
    for (slot, pane) in STRIPS.iter().zip([back, pages]) {
        slot.store(if enabled { pane } else { 0 }, Relaxed);
        mark(pane);
    }
    if !body_shown {
        scene.stop_placement_hook();
    }
    layers
}

/// Move a stock pane one page over, or return it to its original place.
fn set_slot(pane: u64, stock: f32, extended: bool) -> bool {
    let (from, to) = if extended { (stock, stock + STEP) } else { (stock + STEP, stock) };
    match l::OVERLAY_PANE_OWN_X.read(pane) {
        Some(x) if x == to => true,
        Some(x) if x == from && l::OVERLAY_PANE_OWN_X.write(pane, to) => {
            mark(pane);
            true
        }
        _ => false,
    }
}

fn mark(pane: u64) {
    if let Some(dirty) = mem::read::<u32>(pane, 0) {
        let _ = mem::write(pane, 0, dirty | l::OVERLAY_DIRTY_TRANSFORM);
    }
}

const WORLD_X: Field<f32> = Field::new(0x4c);
const PART_PARENT: Field<u64> = Field::new(0x20);

/// The strip's original animation remains in its local x. Alter only the rendered transform, after Widescreen
/// has applied its projection, so all of the strip's children inherit the same offset.
fn place_achievement_pane(cx: &mut SiteCx<'_, '_>, epoch: u64) -> i32 {
    let pane = cx.guest().x(19);
    let result = cx.next();
    adjust_achievement_pane(pane, epoch);
    result
}

fn adjust_achievement_pane(pane: u64, epoch: u64) {
    if pane == 0 || !tracked_pane(pane) {
        return;
    }
    let scene = super::lock(&SCENE);
    if scene.screen == 0 || scene.placement_hook.is_none() || scene.placement_epoch != epoch {
        return;
    }
    // A worker can pass the fast check before the scene is torn down. Match again under the lock.
    if pane == NATIVE_PAPER.load(Relaxed) {
        let center = f32::from_bits(PAPER_CENTER_X.load(Relaxed));
        if center.is_finite()
            && let (Some(world), Some(rect)) = (WORLD_X.read(pane), super::pane_rect(pane))
        {
            // The shared System background follows the sidebar controls even when the pages are spaced wider.
            let _ = WORLD_X.write(pane, world + center - (rect.x0 + rect.x1) * 0.5);
        }
        return;
    }
    if !STRIPS.iter().any(|slot| slot.load(Relaxed) == pane) {
        return;
    }
    let (Some(local), Some(world)) = (l::OVERLAY_PANE_OWN_X.read(pane), WORLD_X.read(pane)) else { return };
    let parent = PART_PARENT.read_ptr(pane).and_then(|p| WORLD_X.read(p)).unwrap_or(0.0);
    let measured = (world - parent) / local;
    let scale = if local.abs() >= 16.0 && (0.25..=4.0).contains(&measured) {
        SCREEN_SCALE.store(measured.to_bits(), Relaxed);
        measured
    } else {
        f32::from_bits(SCREEN_SCALE.load(Relaxed))
    };
    let offset = strip_offset(local, visual_x(local), scale, super::projection::pause_extension());
    let _ = WORLD_X.write(pane, world + offset);
}

fn tracked_pane(pane: u64) -> bool {
    pane == NATIVE_PAPER.load(Relaxed) || STRIPS.iter().any(|slot| slot.load(Relaxed) == pane)
}

fn strip_offset(local: f32, visual: f32, widened_scale: f32, extension: f32) -> f32 {
    // System's panes are moved by one native pitch. Widescreen still spaces them as native
    // panes, so give back the extra width of that pitch as the strip leaves Achievements.
    let extra = 2.0 * extension;
    let toward_system = (-visual / STEP - ACHIEVEMENTS as f32).clamp(0.0, 1.0);
    (visual - local + toward_system * extra / (1.0 + extra / STEP)) * widened_scale
}

fn visual_x(local: f32) -> f32 {
    let manual = f32::from_bits(TWEEN_X.load(Relaxed));
    if manual.is_finite() { manual } else { expanded(local) }
}

/// During a skipped tab, select each caption when its half of the visual slide starts.
pub(super) fn highlight_tab() -> Option<i32> {
    super::lock(&SLIDE).highlight_tab()
}

pub(super) fn achievement_layers() -> (Option<f32>, f32) {
    let layers = ACHIEVEMENT_LAYERS.load(Relaxed);
    let x = f32::from_bits((layers >> 32) as u32);
    #[allow(clippy::cast_possible_truncation, reason = "the low half holds the content opacity")]
    let opacity = f32::from_bits(layers as u32);
    (x.is_finite().then_some(x), opacity)
}

pub(super) fn native_paper() -> bool {
    NATIVE_PAPER.load(Relaxed) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn teardown_forgets_strips_and_parchment_and_rejects_a_late_update() {
        let screen = 0x100;
        scene_started(screen);
        STRIPS[0].store(0x200, Relaxed);
        NATIVE_PAPER.store(0x300, Relaxed);
        scene_gone(0x999);
        assert!(tracked_pane(0x200) && tracked_pane(0x300));
        scene_gone(screen);
        assert!(!tracked_pane(0x200) && !tracked_pane(0x300));
        assert!(!super::super::lock(&SCENE).owns(screen));
        assert!(update(screen, 1, true, true).parchment_x.is_none());
        scene_started(screen);
        assert!(!tracked_pane(0x200) && !tracked_pane(0x300));
        scene_gone(screen);
    }

    #[test]
    fn only_a_slide_through_achievements_can_show_its_parchment() {
        let mut slide = Slide::default();
        for x in [-STEP, -1.5 * STEP, -2.0 * STEP, -2.01 * STEP] {
            slide.x = x;
            let layers = slide.layers(CONTENT_ENTER_NS, false, 0.0);
            assert_eq!(layers.parchment_x, None);
            assert_eq!(layers.content_opacity, 0.0);
        }

        slide.tween = Some(Tween::new(-2.0 * STEP, -2.0 * STEP, Turn { target: 4, through_achievements: true }, 0));
        slide.x = ACHIEVEMENTS_X;
        let layers = slide.layers(CONTENT_ENTER_NS, false, 0.0);
        assert_eq!(layers.parchment_x, Some(0.0));
        assert_eq!(layers.content_opacity, 0.0);
    }

    #[test]
    fn foreground_hides_at_departure_and_fades_only_after_landing() {
        let start = 10;
        let stock_x = -2.0 * STEP;
        let mut slide =
            Slide { seen: start, x: stock_x, request: Some(Turn::direct(ACHIEVEMENTS)), ..Slide::default() };
        slide.advance(start, stock_x, true);
        let landing = start + SLIDE_NS;
        slide.advance(start + 150_000_000, stock_x, true);
        slide.advance(landing - 50_000_000, stock_x, true);
        assert!(slide.x > ACHIEVEMENTS_X);
        assert_eq!(slide.layers(landing - 50_000_000, true, 0.0).content_opacity, 0.0);
        slide.advance(landing, stock_x, true);
        assert_eq!(slide.layers(landing, true, 0.0).parchment_x, Some(0.0));
        assert_eq!(slide.layers(landing, true, 0.0).content_opacity, 0.0);

        let half_fade = landing + CONTENT_ENTER_NS / 2;
        slide.advance(half_fade, stock_x, true);
        assert_eq!(slide.layers(half_fade, true, 0.0).parchment_x, Some(0.0));
        assert_eq!(slide.layers(half_fade, true, 0.0).content_opacity, 0.5);

        let faded_in = landing + CONTENT_ENTER_NS;
        slide.advance(faded_in, stock_x, true);
        assert_eq!(slide.layers(faded_in, true, 0.0).content_opacity, 1.0);
        assert_eq!(slide.layers(faded_in, false, 0.0).content_opacity, 0.0);

        slide.request = Some(Turn::direct(2));
        slide.advance(faded_in + 1, stock_x, false);
        slide.advance(faded_in + 50_000_000, stock_x, false);
        let departing = slide.layers(faded_in + 50_000_000, false, 0.0);
        assert!(departing.parchment_x.is_some_and(|x| x > 0.0));
        assert_eq!(departing.content_opacity, 0.0);
    }

    #[test]
    fn parchment_travels_far_enough_to_clear_the_widened_canvas() {
        for extension in [0.0, 660.0, 1920.0, 2680.0] {
            let pitch = STEP + 2.0 * extension;
            assert_eq!(parchment_offset(0.0, extension), 0.0);
            assert!((parchment_offset(STEP / 2.0, extension) - pitch / 2.0).abs() < 0.001);
            assert!((parchment_offset(-STEP, extension) + pitch).abs() < 0.001);
            assert!(pitch > 3840.0 + 2.0 * extension);
        }
    }

    #[test]
    fn extended_system_panes_align_after_the_achievements_slide() {
        let extension = 660.0;
        let pitch = STEP + 2.0 * extension;
        let widened_scale = pitch / STEP;
        let into_achievements = strip_offset(-2.0 * STEP, -3.0 * STEP, widened_scale, extension);
        let into_system = strip_offset(-3.0 * STEP, -4.0 * STEP, widened_scale, extension);
        assert!((into_achievements + pitch).abs() < 0.001);
        assert!((into_system + STEP).abs() < 0.001);
        assert_eq!(strip_offset(-3.0 * STEP, -4.0 * STEP, 1.0, 0.0), -STEP);
    }

    #[test]
    fn opening_the_virtual_page_leaves_a_full_native_page_on_either_side() {
        assert_eq!(expanded(-2.0 * STEP), -2.0 * STEP);
        assert_eq!(expanded(-2.5 * STEP), -3.0 * STEP);
        assert_eq!(expanded(-3.0 * STEP), -4.0 * STEP);
    }

    #[test]
    fn both_crossings_repeat_native_motion_at_the_native_tab_interval() {
        for (from, target) in [(2, 4), (4, 2)] {
            let turn = Turn { target, through_achievements: true };
            let origin = -(from as f32) * STEP;
            let center = -3.0 * STEP;
            let destination = -(target as f32) * STEP;
            let stock_from = origin + (destination - origin) / 8.0;
            let mut slide = Slide { request: Some(turn), ..Slide::default() };
            assert_eq!(slide.highlight_tab(), Some(ACHIEVEMENTS));
            slide.request = None;
            slide.tween = Some(Tween::new(origin, stock_from, turn, 0));
            let tween = slide.tween.as_mut().unwrap();
            let stock = |p| stock_from + (destination - stock_from) * p;
            let part = |from, to, p| from + (to - from) * p;
            assert_eq!(tween.position(0, stock(0.0)), origin);
            assert_eq!(tween.position(100_000_000, stock(0.5)), part(origin, center, 0.5));
            assert_eq!(tween.position(TAB_STEP_NS - 1, stock(0.875)), part(origin, center, 0.875));
            assert_eq!(tween.position(TAB_STEP_NS, stock(0.9375)), center);
            assert_eq!(tween.position(TAB_STEP_NS + 50_000_000, stock(1.0)), part(center, destination, 0.25));
            assert_eq!(tween.position(TAB_STEP_NS + 100_000_000, stock(1.0)), part(center, destination, 0.5));
            assert_eq!(tween.position(2 * TAB_STEP_NS + 50_000_000, stock(1.0)), destination);
            slide.x = center;
            assert_eq!(slide.highlight_tab(), Some(ACHIEVEMENTS));
            slide.x = part(center, destination, 0.1);
            assert_eq!(slide.highlight_tab(), Some(target));
        }
    }

    #[test]
    fn a_late_native_step_still_approaches_the_center_before_the_handoff() {
        let origin = -2.0 * STEP;
        let center = -3.0 * STEP;
        let mut tween = Tween::new(origin, origin, Turn { target: 4, through_achievements: true }, 0);
        let halfway = tween.position(TAB_STEP_NS, center);
        assert!(center < halfway && halfway < origin);
        assert_eq!(tween.position(TAB_STEP_NS + 30_000_000, -4.0 * STEP), center);
    }

    #[test]
    fn reopening_on_achievements_starts_at_its_page_without_a_horizontal_slide() {
        for stock_x in [-2.0 * STEP, -3.0 * STEP] {
            let mut slide = Slide::default();
            let now = 1_000_000_000;
            assert_eq!(slide.advance(now, stock_x, true), ACHIEVEMENTS_X);
            let layers = slide.layers(now, true, 0.0);
            assert_eq!(layers.parchment_x, Some(0.0));
            assert_eq!(layers.content_opacity, 1.0);
        }
    }

    #[test]
    fn a_retargeted_slide_continues_from_its_current_position() {
        let mut s = Slide { seen: 1, x: -2.0 * STEP, request: Some(Turn::direct(3)), ..Slide::default() };
        assert_eq!(s.advance(2, -2.0 * STEP, true), -2.0 * STEP);
        let x = s.advance(100_000_000, -2.0 * STEP, true);
        assert!((-3.0 * STEP..-2.0 * STEP).contains(&x));
        s.request = Some(Turn::direct(2));
        assert_eq!(s.advance(100_000_001, -2.0 * STEP, false), x);
        s.advance(270_000_000, -2.0 * STEP, false);
        assert!(s.advance(440_000_000, -2.0 * STEP, false).is_nan());
        assert_eq!(s.x, -2.0 * STEP);
    }
}
