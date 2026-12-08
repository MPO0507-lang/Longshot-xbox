//! The Achievements page's own native parts, instantiated from the System layout's visual template.
//! The parent belongs to the primary pause scene independently of the real System page.

use std::sync::{Mutex, PoisonError};

use crate::layout::menus as l;
use crate::mem::{self, Field};
use crate::menus::header::PaneTable;

use super::layout::{ACHIEVEMENT_PAGE, PARKED_X};
use super::{Caller, SLOT_BYTES, SLOTS, call1, cut, draw_pane, memory, set_layout_label};
use guest::GameFn;

pub(super) const BUTTONS: usize = 4;
const BUTTON_PANES: [(u64, &str); BUTTONS] =
    [(8, "Pa_Button_00"), (9, "Pa_Button_01"), (10, "Pa_Button_02"), (11, "Pa_Button_03")];
// The pane data prefixes the game's component by 16 bytes. The two have separate vtables.
const COMPONENT_OFFSET: u64 = 0x10;
const COMPONENT_SCENE: Field<u64> = Field::new(0x28);
const COMPONENT_LAYOUT: Field<u64> = Field::new(0x80);
// The stock thin-button initializer looks up CursorLoop on its own component.
const PART_ANIMATION: GameFn = GameFn(0x8045_c7a0);
const CURSOR_LOOP_NAME: u64 = 0x83f3_4156;
const ANIMATION_COMPONENT: Field<u64> = Field::new(0x18);
// The stock switch only reads the animation at this offset in a widget.
const CURSOR_LOOP: GameFn = GameFn(0x833d_90f0);
const WIDGET_CURSOR_LOOP: Field<u64> = Field::new(0x48);
// The native visibility setter also refreshes the cursor group's drawable descendants.
const SET_PANE_VISIBLE: GameFn = GameFn(0x8022_aea0);

const PANE_SCALE_X: Field<f32> = Field::new(0x60);
const PANE_HEIGHT: Field<f32> = Field::new(0x5c);
const PANE_SCALE_Y: Field<f32> = Field::new(0x64);
const PANE_LOCAL_ALPHA: Field<f32> = Field::new(0x74);
const PANE_USES_LOCAL_ALPHA: u32 = 1 << 3;
const PANE_DIRTY_ALPHA: u32 = 1 << 5;
const PICTURE_DATA: Field<u64> = Field::new(0x08);
const PICTURE_MATERIAL: Field<u64> = Field::new(0x30);
const MATERIAL_PARAMS: Field<u64> = Field::new(0x40);
const CURSOR_HALO_STRENGTH: Field<f32> = Field::new(0x1c);
const CURSOR_LINE_PARAMS: [Field<f32>; 2] = [Field::new(0x20), Field::new(0x2c)];

#[derive(Clone, Copy)]
struct Panel {
    root: u64,
    button_panes: [u64; BUTTONS],
    button_roots: [Option<u64>; BUTTONS],
    divider: Option<u64>,
    buttons: [u64; BUTTONS],
    memory: u64,
    paper: Option<Board>,
}

#[derive(Clone, Copy)]
struct Cursor {
    animation: u64,
    group: u64,
    halo: u64,
    line: u64,
}

impl Cursor {
    fn bind(c: &mut impl Caller, tree: u64, screen: u64) -> Option<Self> {
        let part = tree - l::OVERLAY_PART_SUBLAYOUT + COMPONENT_OFFSET;
        if COMPONENT_LAYOUT.read_ptr(part) != Some(tree) || COMPONENT_SCENE.read_ptr(part) != Some(screen) {
            return None;
        }
        let table = PaneTable::read(tree, "PaCommonBtnThin_00")?;
        let animation = call1(c, PART_ANIMATION, "a button's CursorLoop", &[part, CURSOR_LOOP_NAME]).ok()?;
        if ANIMATION_COMPONENT.read_ptr(animation) != Some(part) {
            return None;
        }
        let params = |index, name| {
            let picture = PICTURE_DATA.read_ptr(table.pane(index, name)?)?;
            MATERIAL_PARAMS.read_ptr(PICTURE_MATERIAL.read_ptr(picture)?)
        };
        Some(Self {
            animation,
            group: table.pane(16, "N_Cursor_00")?,
            halo: params(20, "P_CursorEff_00")?,
            line: params(21, "P_CursorLine_00")?,
        })
    }

    fn set_focused_material(self) {
        // Match the native focused button's white line and halo. CursorLoop continues to
        // animate the other parameters in these Achievements-owned materials.
        let _ = CURSOR_HALO_STRENGTH.write(self.halo, 1.0);
        for param in CURSOR_LINE_PARAMS {
            let _ = param.write(self.line, 0.0);
        }
    }
}

#[derive(Clone, Copy)]
struct Board {
    part: u64,
    image: u64,
    x: f32,
    scale_x: f32,
    width: f32,
    height: f32,
    ornaments: [u64; 8],
}

type PanelBounds = ([Option<crate::menus::Rect>; BUTTONS], Option<crate::menus::Rect>);

struct State {
    screen: u64,
    panel: Option<Panel>,
    bounds: Option<PanelBounds>,
    cursors: Option<[Cursor; BUTTONS]>,
    tried_controls: bool,
    requested_focus: Option<usize>,
    applied_focus: Option<usize>,
    labels: Option<[String; BUTTONS]>,
    labelled: bool,
    visible: bool,
}

static STATE: Mutex<State> = Mutex::new(State {
    screen: 0,
    panel: None,
    bounds: None,
    cursors: None,
    tried_controls: false,
    requested_focus: None,
    applied_focus: None,
    labels: None,
    labelled: false,
    visible: false,
});

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn reset(screen: u64) {
    let mut s = state();
    s.screen = screen;
    s.panel = None;
    s.bounds = None;
    s.cursors = None;
    s.tried_controls = false;
    s.requested_focus = None;
    s.applied_focus = None;
    s.labelled = false;
    s.visible = false;
}

/// The Achievements mod's localized labels, in order from All to Toast Settings.
pub fn set_achievement_labels(labels: [String; BUTTONS]) {
    let labels = labels.map(|label| cut(&label));
    let mut s = state();
    if s.labels.as_ref() != Some(&labels) {
        s.labels = Some(labels);
        s.labelled = false;
    }
}

/// The Achievements overlay's currently highlighted sidebar button.
pub fn set_achievement_button_focus(button: Option<usize>) {
    state().requested_focus = button;
}

/// Whether the native buttons, focus animations and parchment are drawing in the current pause page.
#[must_use]
pub fn achievement_panel_ready() -> (bool, bool, bool) {
    let s = state();
    let buttons = s.visible && s.labelled;
    (buttons, buttons && s.cursors.is_some(), s.visible && s.panel.is_some_and(|p| p.paper.is_some()))
}

/// The last native update's thin-button and parchment bounds, copied without any guest pointers.
pub(crate) fn achievement_panel_bounds() -> Option<PanelBounds> {
    state().bounds
}

/// Strip the guide art before the new page's parchment capture is drawn.
pub(super) fn prepare() {
    if crate::menus::achievement_tab_enabled(host_sys::time::now_ns()) {
        let screen = state().screen;
        initialize(screen);
    }
}

fn initialize_cursors(c: &mut impl Caller, screen: u64) {
    let buttons = {
        let mut s = state();
        if s.screen != screen || s.tried_controls {
            return;
        }
        let Some(panel) = s.panel else { return };
        s.tried_controls = true;
        panel.buttons
    };
    let [Some(first), Some(second), Some(third), Some(fourth)] = buttons.map(|tree| Cursor::bind(c, tree, screen))
    else {
        return;
    };
    let mut s = state();
    if s.screen == screen {
        s.cursors = Some([first, second, third, fourth]);
    }
}

fn update_focus(c: &mut impl Caller, screen: u64, active: bool) {
    let (cursors, previous, current) = {
        let s = state();
        if s.screen != screen {
            return;
        }
        let Some(cursors) = s.cursors else { return };
        let current = if active { s.requested_focus } else { None };
        (cursors, s.applied_focus, current)
    };
    let Some(sp) = c.stack_pointer().and_then(|sp| sp.checked_sub(0x50)).map(|sp| sp & !15) else { return };
    let Ok(switch_cursor) = crate::call::fixed(CURSOR_LOOP, "a thin button's cursor animation") else { return };

    let result = (|| {
        if previous != current {
            for (index, focused) in
                previous.into_iter().map(|index| (index, false)).chain(current.into_iter().map(|index| (index, true)))
            {
                // Supply the one field the switch reads. The animation belongs to our existing layout.
                WIDGET_CURSOR_LOOP.write(sp, cursors[index].animation).then_some(())?;
                c.call_at(switch_cursor, sp, &[sp, u64::from(focused)]).ok()?;
                if focused {
                    cursors[index].set_focused_material();
                }
            }
        }
        for (index, cursor) in cursors.into_iter().enumerate() {
            let focused = current == Some(index);
            let visible = mem::read::<u32>(cursor.group, l::GUIDE_PANE_FLAGS).is_some_and(|flags| flags & 1 != 0);
            if focused != visible {
                if focused {
                    // The newly instantiated cursor group starts transparent.
                    let _ = PANE_LOCAL_ALPHA.write(cursor.group, 1.0);
                }
                call1(c, SET_PANE_VISIBLE, "pane visibility", &[cursor.group, u64::from(focused)]).ok()?;
            }
        }
        Some(())
    })();
    let mut s = state();
    if s.screen != screen {
        return;
    }
    if result.is_none() {
        s.cursors = None;
        for cursor in cursors {
            draw_pane(cursor.group, false);
        }
        host_sys::log::warn("pause menu: could not update Achievements button focus");
        return;
    }
    s.applied_focus = current;
}

fn initialize(screen: u64) {
    {
        let s = state();
        if s.screen != screen || s.panel.is_some() {
            return;
        }
    }
    let Some(panel) = bind(screen) else { return };
    let mut s = state();
    if s.screen == screen {
        s.panel = Some(panel);
    }
}

fn part_layout(pane: u64) -> Option<u64> {
    l::OVERLAY_PANE_PART.read_ptr(pane)?.checked_add(l::OVERLAY_PART_SUBLAYOUT)
}

fn bind(screen: u64) -> Option<Panel> {
    let scene = l::SCREEN_LAYOUT.read_ptr(screen).and_then(|lay| l::OVERLAY_TABLE.read_ptr(lay))?;
    let root = PaneTable::read(scene, "PlusMenu_00")?.pane(ACHIEVEMENT_PAGE.0, ACHIEVEMENT_PAGE.1)?;
    let table = PaneTable::read(part_layout(root)?, "PaSystemMenu_00")?;
    let [Some(all), Some(unlocked), Some(locked), Some(toast)] = BUTTON_PANES.map(|(i, name)| table.pane(i, name))
    else {
        return None;
    };
    let [Some(first), Some(second), Some(third), Some(fourth)] = [all, unlocked, locked, toast].map(part_layout) else {
        return None;
    };
    let buttons = [first, second, third, fourth];
    let button_roots =
        buttons.map(|tree| PaneTable::read(tree, "PaCommonBtnThin_00").and_then(|table| table.pane(0, "RootPane")));
    let memory = memory()?;

    // Keep the stock Normal labels and frame sizes. Move the divider under Locked and remove the spare row.
    let third = l::OVERLAY_PANE_OWN_Y.read(unlocked)? + l::OVERLAY_PANE_OWN_Y.read(unlocked)?
        - l::OVERLAY_PANE_OWN_Y.read(all)?;
    move_y(locked, third);
    let divider = table.pane(4, "N_Element_00");
    if let Some(pane) = divider {
        move_y(pane, (third + l::OVERLAY_PANE_OWN_Y.read(toast)?) * 0.5 + 5.0);
    }
    let button_panes = [all, unlocked, locked, toast];
    if let Some(spare) = table.pane(12, "Pa_Button_04") {
        draw_pane(spare, false);
    }
    let paper = table.pane(3, "Pa_SystemController_00").and_then(parchment);
    Some(Panel { root, button_panes, button_roots, divider, buttons, memory, paper })
}

fn parchment(pane: u64) -> Option<Board> {
    let table = PaneTable::read(part_layout(pane)?, "PaSystemController_00")?;
    let image = table.named("P_Base_00")?;
    let width = l::OVERLAY_PANE_WIDTH.read(image)?;
    let height = PANE_HEIGHT.read(image)?;
    let x = l::OVERLAY_PANE_OWN_X.read(pane)?;
    let scale_x = PANE_SCALE_X.read(pane)?;
    if !(width > 0.0 && height > 0.0 && scale_x > 0.0) {
        return None;
    }

    // P_BG_00 draws into C_Base_00, then P_Base_00 composites it. Keep the two panes and their capture,
    // leaving the game's mask, grain and torn edges in the original material.
    let ornaments = [
        (2, "N_CapGuide_00"),
        (4, "N_CapGuideSh_00"),
        (8, "A_Title_00"),
        (12, "Pa_Controller_00"),
        (13, "N_Guide_00"),
        (26, "P_ReCapGuide_00"),
        (27, "P_Guide_00"),
        (28, "N_Basic_00"),
    ];
    let ornaments: [u64; 8] =
        ornaments.into_iter().map(|(i, name)| table.pane(i, name)).collect::<Option<Vec<_>>>()?.try_into().ok()?;
    let board = Board { part: pane, image, x, scale_x, width, height, ornaments };
    hide_guide_art(board);
    Some(board)
}

fn hide_guide_art(board: Board) {
    for pane in board.ornaments {
        draw_pane(pane, false);
        if PANE_LOCAL_ALPHA.read(pane) != Some(0.0) {
            let _ = PANE_LOCAL_ALPHA.write(pane, 0.0);
        }
        if mem::read::<f32>(pane, l::GUIDE_PANE_ALPHA) != Some(0.0) {
            let _ = mem::write(pane, l::GUIDE_PANE_ALPHA, 0.0_f32);
        }
        place(pane, PARKED_X);
    }
}

fn size_board(board: Board) {
    hide_guide_art(board);
    let (right_extra, fit) = crate::menus::projection::pause_layout_fit();
    // Use the gap beside the sidebar and keep a small inset from the right edge of the active menu.
    let left = board.x - board.width * board.scale_x * 0.5 - 72.0 - crate::menus::projection::pause_extension();
    let right = 1920.0 + right_extra - 42.0;
    place(board.part, (left + right) * 0.5);

    // Keep the bottom clear of the native button guides, and take a little more height at the top.
    let extra_y = 1.15 * 0.05;
    let y = -240.0 + board.height * extra_y * 0.5;
    if l::OVERLAY_PANE_OWN_Y.read(board.part) != Some(y) {
        move_y(board.part, y);
    }
    let scales = [(PANE_SCALE_X, (right - left) / (board.width * fit)), (PANE_SCALE_Y, (1.15 + extra_y) / fit)];
    for (field, scale) in scales {
        if field.read(board.part) != Some(scale) && field.write(board.part, scale) {
            mark(board.part);
        }
    }
}

fn mark(pane: u64) {
    if let Some(flags) = mem::read::<u32>(pane, 0) {
        let _ = mem::write(pane, 0, flags | l::OVERLAY_DIRTY_TRANSFORM);
    }
}

fn move_y(pane: u64, y: f32) {
    if l::OVERLAY_PANE_OWN_Y.write(pane, y) {
        mark(pane);
    }
}

fn place(pane: u64, x: f32) {
    if l::OVERLAY_PANE_OWN_X.read(pane) != Some(x) && l::OVERLAY_PANE_OWN_X.write(pane, x) {
        mark(pane);
    }
}

fn fade_control(pane: u64, opacity: f32) {
    draw_pane(pane, opacity > 0.0);
    if opacity == 0.0 {
        return;
    }
    let Some(flags) = mem::read::<u32>(pane, l::GUIDE_PANE_FLAGS) else { return };
    let uses_local_alpha = flags & PANE_USES_LOCAL_ALPHA != 0;
    if !uses_local_alpha {
        let _ = mem::write(pane, l::GUIDE_PANE_FLAGS, flags | PANE_USES_LOCAL_ALPHA);
    }
    if (!uses_local_alpha || PANE_LOCAL_ALPHA.read(pane) != Some(opacity))
        && PANE_LOCAL_ALPHA.write(pane, opacity)
        && let Some(dirty) = mem::read::<u32>(pane, 0)
    {
        // The layout's alpha pass propagates the changed opacity to the attached button layout.
        let _ = mem::write(pane, 0, dirty | PANE_DIRTY_ALPHA);
    }
}

/// Place our page along the visible tab strip, and update its labels on the game's own thread.
pub(crate) fn update_achievement_panel(
    c: &mut impl Caller,
    screen: u64,
    x: Option<f32>,
    content_opacity: f32,
    enabled: bool,
    active: bool,
) {
    if enabled {
        // Also prepare an existing scene after the player enables Achievements in Gameplay.
        initialize(screen);
    }
    let Some(x) = x else {
        {
            let mut s = state();
            if s.screen != screen || !s.visible {
                return;
            }
            s.visible = false;
            s.bounds = None;
            if let Some(panel) = s.panel {
                draw_pane(panel.root, false);
                place(panel.root, PARKED_X);
            }
        }
        update_focus(c, screen, false);
        return;
    };
    let interactive = active && content_opacity > 0.0;
    if interactive {
        initialize_cursors(c, screen);
    }
    update_focus(c, screen, interactive);
    let (panel, labels) = {
        let mut s = state();
        if s.screen != screen {
            return;
        }
        let Some(panel) = s.panel else { return };
        s.visible = true;
        let labels = if s.labelled { None } else { s.labels.clone() };
        (panel, labels)
    };
    if let Some(labels) = labels {
        let result =
            panel.buttons.into_iter().zip(&labels).enumerate().try_fold(true, |ready, (slot, (tree, label))| {
                set_layout_label(c, tree, panel.memory + SLOT_BYTES * (SLOTS + slot) as u64, label)
                    .map(|updated| ready && updated)
            });
        let mut s = state();
        if s.screen == screen && s.labels.as_ref() == Some(&labels) {
            match result {
                Ok(true) => s.labelled = true,
                Ok(false) => {
                    host_sys::log::warn("pause menu: the Achievements layout did not contain four text buttons");
                    s.labels = None;
                }
                Err(err) => {
                    host_sys::log::warn(&format!("pause menu: could not label the Achievements buttons: {err}"));
                    s.labels = None;
                }
            }
        }
    }

    let mut s = state();
    if s.screen == screen {
        if let Some(board) = panel.paper {
            size_board(board);
        }
        let opacity = if active && x == 0.0 && s.labelled { content_opacity } else { 0.0 };
        for (pane, root) in panel.button_panes.into_iter().zip(panel.button_roots) {
            if let Some(root) = root {
                // A part is a layout boundary. Fade its own root so its artwork and label inherit the opacity.
                draw_pane(pane, opacity > 0.0);
                fade_control(root, opacity);
            } else {
                fade_control(pane, opacity);
            }
        }
        if let Some(divider) = panel.divider {
            fade_control(divider, opacity);
        }
        draw_pane(panel.root, true);
        place(panel.root, x);
        s.bounds = s.labelled.then(|| {
            use crate::menus::pane_rect;
            (panel.button_panes.map(pane_rect), panel.paper.and_then(|board| pane_rect(board.image)))
        });
    }
}
