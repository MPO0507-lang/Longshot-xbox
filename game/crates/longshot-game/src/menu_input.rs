//! The Insert menu's state (`api::services::menu_input`) over the host: the renderer's calls at each present
//! ([`game_ui_begin`], then `game_ui_present`'s input and answer) and the control bridge's status.

use core::ffi::{c_char, c_int};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

use api::services::menu_input::{self as menu, Begin, Input as MenuInput, Present, Shell};
use game_ui::core::Host;
use game_ui::input::{Input, Output, flag, nav, out, vk};
use host_sys::devices as host;
use host_sys::settings_link::{self as link, Preview};

/// Whether the Insert menu is open, 1 or 0. Any thread.
#[unsafe(no_mangle)]
pub extern "C" fn game_insert_menu_open() -> c_int {
    c_int::from(menu::is_open())
}

/// `MKW_UI_BEGIN_*` (`gpu/vk/vk_api.h`).
const BEGIN_FRONT: u32 = 1;
const BEGIN_OFFSCREEN: u32 = 2;
/// `MKW_UI_SHELL_*`.
const SHELL_MODAL: u32 = 1;
const SHELL_DEBUG: u32 = 2;
const SHELL_KEYS: u32 = 4;
const SHELL_PAD: u32 = 8;
/// `HOS_PROMPT_SWITCH`.
const PROMPT_SWITCH: i32 = 0;

// The D-pad positions in HOS_PAD_* (gpu/vk/vk_api.h).
const PAD_UP: u32 = 1 << 11;
const PAD_DOWN: u32 = 1 << 12;
const PAD_LEFT: u32 = 1 << 13;
const PAD_RIGHT: u32 = 1 << 14;
const DPAD: u32 = PAD_UP | PAD_DOWN | PAD_LEFT | PAD_RIGHT;
static STICK_DPAD: AtomicU32 = AtomicU32::new(0);
static PRESENT_PAD: AtomicU32 = AtomicU32::new(0);
static ACHIEVEMENTS_FOCUSED: AtomicBool = AtomicBool::new(false);
static UI_FRONT: AtomicBool = AtomicBool::new(false);

fn achievement_focus(owner: Option<&str>, popout: u64) -> bool {
    owner == Some("system/achievements") && popout == 0
}

pub(crate) fn clear_achievement_focus() {
    ACHIEVEMENTS_FOCUSED.store(false, Ordering::Release);
}

pub(crate) fn achievements_owns_input() -> bool {
    ACHIEVEMENTS_FOCUSED.load(Ordering::Acquire)
}

/// Choose a single direction. Keep it through small changes near a diagonal or the starting threshold.
fn stick_dpad([x, y]: [i16; 2], previous: u32) -> u32 {
    let (x, y) = (i32::from(x), i32::from(y));
    let strength = x.abs().max(y.abs());
    let held = match previous {
        PAD_UP => y,
        PAD_DOWN => -y,
        PAD_LEFT => -x,
        PAD_RIGHT => x,
        _ => 0,
    };
    if held >= 12_288 && strength - held <= 4096 {
        return previous;
    }
    if strength < 16_384 {
        return 0;
    }
    if x.abs() > y.abs() {
        if x > 0 { PAD_RIGHT } else { PAD_LEFT }
    } else if y > 0 {
        PAD_UP
    } else {
        PAD_DOWN
    }
}

/// Give Achievements' stick the same repeat, glyphs and focus rules as the renderer's D-pad.
#[unsafe(no_mangle)]
pub extern "C" fn game_ui_pad_raw() -> u32 {
    let raw = host::pad_raw();
    PRESENT_PAD.store(raw, Ordering::Relaxed);
    if raw & DPAD != 0 { raw } else { raw | STICK_DPAD.load(Ordering::Relaxed) }
}

fn bound() -> (i32, i32) {
    use binds::{Set, control};
    crate::options::early_doc().with_binds(|t| (t.binding(Set::Pad, control::A, 0), t.binding(Set::Pad, control::B, 0)))
}

fn clock_ns() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    u64::try_from(START.get_or_init(std::time::Instant::now).elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn begin(flags: u32) -> Shell {
    let settings = link::now();
    let front = flags & BEGIN_FRONT != 0;
    // (polled, not taken from the window's queue: a mod's window or page reads these presses)
    let list_keys = (0u32..)
        .zip(menu::LIST_KEYS)
        .filter(|&(_, k)| front && host::key_held(i32::from(k)) && host::keyboard_counts(i32::from(k)))
        .fold(0, |all, (bit, _)| all | 1 << bit);
    let at = Begin {
        front,
        list_keys,
        offscreen: flags & BEGIN_OFFSCREEN != 0,
        now_ns: clock_ns(),
        shortcut: settings.as_ref().map_or(0, |s| s.menu_shortcut),
        menu_button: settings.as_ref().map_or(0, |s| s.controller_menu_button),
        prompt: crate::mods_host::prompt_serial(),
        pad: host::pad_raw(),
        bound: bound(),
        // (asked only while a script waits for it: the renderer's lock)
        preview: menu::Script::env().is_some_and(|s| s.starts_with("confirm:")) && link::preview(Preview::Seconds) > 0,
    };
    menu::with(|m| m.begin(&at, &mut host::take_key_press, &crate::mods_host::current_mod_keys))
}

/// A present's start, before the renderer takes the UI's keys: the menu's keys and buttons taken and acted on
/// (`flags`: `MKW_UI_BEGIN_*`). `MKW_UI_SHELL_*`; `reserved`: eight words, a bit a virtual-key code that is the game's
/// this present.
///
/// # Safety
///
/// `reserved` null or writable for eight words. The renderer's presents, one at a time.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_ui_begin(flags: u32, reserved: *mut u32) -> u32 {
    let shell = begin(flags);
    let active = flags & (BEGIN_FRONT | BEGIN_OFFSCREEN) == BEGIN_FRONT && !shell.modal && !shell.debug;
    UI_FRONT.store(active, Ordering::Relaxed);
    if !active {
        clear_achievement_focus();
    }
    let direction = if active && achievements_owns_input() && game_core::menus::achievement_tab_focused() {
        stick_dpad(host::menu_left_stick(), STICK_DPAD.load(Ordering::Relaxed))
    } else {
        0
    };
    STICK_DPAD.store(direction, Ordering::Relaxed);
    if !reserved.is_null() {
        // SAFETY: the caller's: eight words.
        unsafe { core::ptr::copy_nonoverlapping(shell.reserved.as_ptr(), reserved, shell.reserved.len()) };
    }
    [(shell.modal, SHELL_MODAL), (shell.debug, SHELL_DEBUG), (shell.keys_used, SHELL_KEYS), (shell.pad_used, SHELL_PAD)]
        .into_iter()
        .filter(|(set, _)| *set)
        .fold(0, |all, (_, bit)| all | bit)
}

/// The renderer's input made the menu's: its page hosted, its switches, moves and unit. `unit`, `safe` and `share`
/// (the Menu size's) come back for the menu's page, unit 0 without one.
pub(crate) fn input(inp: &mut Input, width: u32, height: u32, focus_owner: Option<&str>) -> (f32, f32, f32) {
    let settings = link::now();
    let read = MenuInput {
        keys: &inp.keys,
        typed: !inp.text.is_empty(),
        pressed: inp.pressed,
        compact_key: settings.as_ref().map_or(0, |s| s.compact_menu_key),
        pad: host::pad_raw(),
        bound: bound(),
        nintendo: host::prompts_face() == PROMPT_SWITCH,
    };
    let p: Present = menu::with(|m| m.present(&read, &host::key_held, &host::keyboard_counts));
    let pad = read.pad;
    let allow = !p.menu_open && !p.hosting && achievements_owns_input() && achievement_focus(focus_owner, inp.focus_in);
    if !allow && pad & DPAD == 0 && STICK_DPAD.swap(0, Ordering::Relaxed) != 0 {
        // The window's focus can change after the renderer sampled its pad at the start of this present.
        inp.nav &= !(nav::UP | nav::DOWN | nav::LEFT | nav::RIGHT);
    }
    // Use the physical sample behind the renderer's navigation for the same present.
    let pause_pad = if allow { PRESENT_PAD.load(Ordering::Relaxed) } else { pad };
    pause_tab_keys(inp, pause_pad, allow);
    apply(inp, &p, width, height, settings.as_ref().map_or(0, |s| s.menu_size))
}

/// Use the native pause menu's bindings while the Achievements overlay owns input.
fn pause_tab_keys(inp: &mut Input, pad: u32, allow: bool) {
    static LAST_PAD: AtomicU32 = AtomicU32::new(0);
    static LAST_HELD: AtomicU64 = AtomicU64::new(u64::MAX);

    let pad_pressed = pad & !LAST_PAD.swap(pad, Ordering::Relaxed);
    let focused = allow && game_core::menus::achievement_tab_focused();
    if !focused && !game_core::menus::achievement_buttons_captured() {
        // Establish a baseline for held modifiers and touchpad clicks when focus next arrives.
        LAST_HELD.store(u64::MAX, Ordering::Relaxed);
        return;
    }
    let Some(bindings) = crate::binds::snapshot() else { return };
    let mut buttons = bound_pause_buttons(inp, &bindings, pad, pad_pressed, focused, |key| {
        let key = i32::from(key);
        host::keyboard_counts(key).then(|| host::key_held(key))
    });
    if host::touchpad_pause_held() {
        buttons.hold_polled(1 << binds::control::PLUS);
    }
    let previous = LAST_HELD.swap(buttons.held, Ordering::Relaxed);
    let pressed = if focused { buttons.presses(previous) } else { 0 };
    let sent = game_core::menus::capture_achievement_ui_buttons(buttons.held, pressed);
    if focused {
        apply_pause_actions(inp, sent);
    }
}

fn apply_pause_actions(inp: &mut Input, sent: u64) {
    // The renderer's generic tab moves use physical shoulders. Use the pause menu's bindings instead.
    inp.nav &= !(nav::TAB_PREV | nav::TAB_NEXT);
    for (control, action) in [
        (PAUSE_L, nav::TAB_PREV),
        (PAUSE_R, nav::TAB_NEXT),
        (binds::control::B, nav::BACK),
        (binds::control::A, nav::CONFIRM),
    ] {
        if sent & (1 << control) != 0 {
            inp.nav |= action;
        }
    }
}

const PAUSE_L: usize = host_sys::input::HID_BITS[4] as usize;
const PAUSE_R: usize = host_sys::input::HID_BITS[5] as usize;

#[derive(Default)]
struct PauseButtons {
    held: u64,
    pressed: u64,
    polled: u64,
}

impl PauseButtons {
    fn hold_polled(&mut self, mask: u64) {
        self.held |= mask;
        self.polled |= mask;
    }

    fn presses(&self, previous: u64) -> u64 {
        // Only synthesize edges for inputs the renderer does not queue. In particular, a held Enter
        // must not become a pause action when the host reserved Alt+Enter to toggle fullscreen.
        self.pressed | (self.polled & !previous)
    }
}

/// Read both binding slots and remove the generic UI action for each claimed physical input.
fn bound_pause_buttons(
    inp: &mut Input,
    bindings: &crate::binds::GameBinds,
    pad: u32,
    pad_pressed: u32,
    consume: bool,
    key_down: impl Fn(u8) -> Option<bool>,
) -> PauseButtons {
    use binds::control::{A, B, PLUS};

    if consume {
        // Keep the keyboard shortcuts. Controller Confirm and Back must use the native bindings.
        if !inp.keys.contains(&vk::RETURN) {
            inp.nav &= !nav::CONFIRM;
        }
        if !inp.keys.contains(&vk::ESCAPE) {
            inp.nav &= !nav::BACK;
        }
    }
    let mut buttons = PauseButtons::default();
    for control in [PAUSE_L, PAUSE_R, PLUS, B, A] {
        let mask = 1u64 << control;
        for (key, pad_button) in bindings.key[control].into_iter().zip(bindings.pad[control]) {
            if let Some(down) = (key != 0).then(|| key_down(key)).flatten() {
                let key = u16::from(key);
                let key_pressed = inp.keys.contains(&key);
                if down || key_pressed {
                    buttons.held |= mask;
                }
                if down && matches!(key, 0x05..=0x06 | 0x10..=0x12 | 0xA0..=0xA5) {
                    // The renderer skips side mouse buttons and modifiers as ordinary key presses (ui_hears).
                    buttons.hold_polled(mask);
                }
                if key_pressed {
                    buttons.pressed |= mask;
                    if consume {
                        inp.keys.retain(|&code| code != key);
                        inp.nav &= !match key {
                            vk::UP => nav::UP,
                            vk::DOWN => nav::DOWN,
                            vk::LEFT => nav::LEFT,
                            vk::RIGHT => nav::RIGHT,
                            vk::RETURN => nav::CONFIRM,
                            vk::ESCAPE => nav::BACK,
                            vk::DELETE => nav::RESET,
                            _ => 0,
                        };
                    }
                }
            }
            let pad_mask = u32::try_from(pad_button).ok().and_then(|bit| 1u32.checked_shl(bit)).unwrap_or(0);
            if pad & pad_mask != 0 {
                buttons.held |= mask;
                if consume {
                    inp.nav &= !match pad_mask {
                        PAD_UP => nav::UP,
                        PAD_DOWN => nav::DOWN,
                        PAD_LEFT => nav::LEFT,
                        PAD_RIGHT => nav::RIGHT,
                        _ => 0,
                    };
                }
            }
            if pad_pressed & pad_mask != 0 {
                buttons.pressed |= mask;
            }
        }
    }
    buttons
}

#[allow(clippy::cast_precision_loss, reason = "a window's size")]
pub(crate) fn apply(inp: &mut Input, p: &Present, width: u32, height: u32, menu_size: i32) -> (f32, f32, f32) {
    if p.menu_open {
        inp.flags |= flag::MENU_OPEN;
    }
    if p.hosting {
        inp.flags |= flag::HOSTED;
    }
    if let Some(key) = p.swallow {
        inp.keys.retain(|&k| k != key);
    }
    inp.nav |= p.nav;
    // (two opposite moves in one present cancel, as pressed one after the other they would)
    for pair in [nav::TAB_PREV | nav::TAB_NEXT, nav::UP | nav::DOWN, nav::LEFT | nav::RIGHT] {
        if inp.nav & pair == pair {
            inp.nav &= !pair;
        }
    }
    // (a right click with no page to hear it was the menu's Back)
    if p.menu_open && !p.hosting && inp.flags & flag::POINTER_IN == 0 {
        inp.pressed = 0;
    }
    let (w, h) = (width as f32, height as f32);
    let (unit, safe, share) = menu::unit(h, menu_size);
    let Some(page) = p.host.as_ref() else {
        inp.host = None;
        return (0.0, 0.0, 1.0);
    };
    let debug = page.surface == 2;
    inp.host = Some(Host {
        // (a debug page in play: in the middle of the picture)
        rect: if debug { [w * 0.15, h * 0.1, w * 0.85, h * 0.9] } else { [0.0; 4] },
        mod_id: page.mod_id.clone(),
        surface: page.surface,
        bar: None,
        fallback: (!debug && crate::menu_fallback::MENU_MODS.contains(&page.mod_id.as_str()))
            .then(|| crate::menu_fallback::ID.to_owned()),
        // (the menu's frame's "The menu is starting.": only in a tick that hosts no page)
        unhosted: (!debug).then(|| crate::screens::menu_frame::LINE_ID.to_owned()),
        action: None,
        hint_bar: 0.0,
        lift: false,
        density: 1.0,
    });
    if debug { (0.0, 0.0, 1.0) } else { (unit, safe, share) }
}

/// The UI's answer to the present: the menu's own Back and close, the mouse let go or taken back.
pub(crate) fn presented(hosted: bool, focus_in: u64, owner: Option<&str>, o: &Output) {
    let own = UI_FRONT.load(Ordering::Relaxed) && !hosted && achievement_focus(owner, focus_in);
    ACHIEVEMENTS_FOCUSED.store(own, Ordering::Release);
    let back = o.flags & (out::BACK | out::CLOSE) != 0;
    let focus = o.focus.as_deref().unwrap_or("");
    if let Some((free, esc_opened)) = menu::with(|m| m.presented(hosted, o.flags, back, focus))
        && host::menu_mouse(free, esc_opened)
    {
        menu::with(|m| m.mouse_told(free));
    }
}

/// What is up, for the control bridge's status: a JSON object into `out` (`cap` bytes; `{}` when it does not fit), its
/// length. Any thread.
///
/// # Safety
///
/// `out` null or writable for `cap` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_menu_control_state(out: *mut c_char, cap: c_int) -> c_int {
    let Ok(cap) = usize::try_from(cap) else { return 0 };
    if out.is_null() || cap == 0 {
        return 0;
    }
    let mut json = menu::with(|m| m.control_state());
    if json.len() >= cap {
        json = if cap > 2 { "{}".to_owned() } else { String::new() };
    }
    // SAFETY: the caller's: cap bytes, and json.len() < cap.
    unsafe {
        core::ptr::copy_nonoverlapping(json.as_ptr(), out.cast::<u8>(), json.len());
        *out.add(json.len()) = 0;
    }
    c_int::try_from(json.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn achievement_controls_require_the_achievement_window_and_no_popout() {
        assert!(achievement_focus(Some("system/achievements"), 0));
        assert!(!achievement_focus(Some("system/achievements"), 1));
        assert!(!achievement_focus(Some("local/another-mod"), 0));
        assert!(!achievement_focus(None, 0));
    }

    fn pause_bindings() -> crate::binds::GameBinds {
        crate::binds::GameBinds { pad: [[-1; 2]; 32], key: [[0; 2]; 32], sprint_resets: 0, sprint: 0, sprint_toggle: 0 }
    }

    #[test]
    fn native_confirm_uses_the_stock_keyboard_binding() {
        let mut bindings = pause_bindings();
        let confirm = binds::control::A;
        bindings.key[confirm] = [b'E', vk::DOWN as u8];
        for (physical, nav) in [(u16::from(b'E'), 0), (vk::DOWN, nav::DOWN)] {
            let mut inp = Input { keys: vec![physical], nav, ..Input::default() };
            let buttons = bound_pause_buttons(&mut inp, &bindings, 0, 0, true, |_| Some(true));
            apply_pause_actions(&mut inp, buttons.presses(0));
            assert_eq!(inp.nav, nav::CONFIRM);
            assert!(inp.keys.is_empty());
        }

        let mut inp = Input { keys: vec![vk::RETURN], nav: nav::CONFIRM, ..Input::default() };
        let buttons = bound_pause_buttons(&mut inp, &bindings, 0, 0, true, |_| Some(true));
        apply_pause_actions(&mut inp, buttons.presses(0));
        assert_eq!(inp.nav, nav::CONFIRM, "Enter remains a UI shortcut");
    }

    #[test]
    fn native_confirm_uses_both_controller_bindings_without_a_face_fallback() {
        let mut bindings = pause_bindings();
        let confirm = binds::control::A;
        bindings.pad[confirm] = [12, 8]; // D-pad Down and right stick click.
        for (physical, nav) in [(PAD_DOWN, nav::DOWN), (1 << 8, 0)] {
            let mut inp = Input { nav, ..Input::default() };
            let buttons = bound_pause_buttons(&mut inp, &bindings, physical, physical, true, |_| None);
            apply_pause_actions(&mut inp, buttons.presses(0));
            assert_eq!(inp.nav, nav::CONFIRM);
        }

        let face = 1; // The renderer's generic Confirm when A uses a non-face binding.
        let mut inp = Input { nav: nav::CONFIRM, ..Input::default() };
        let buttons = bound_pause_buttons(&mut inp, &bindings, face, face, true, |_| None);
        apply_pause_actions(&mut inp, buttons.presses(0));
        assert_eq!(inp.nav, 0);
    }

    #[test]
    fn native_back_reads_the_keyboard_modifier_and_secondary_pad_binding() {
        let mut bindings = pause_bindings();
        let back = binds::control::B;
        bindings.key[back][0] = 0x10; // Shift is polled because the renderer skips modifier presses.
        bindings.pad[back][1] = 3;
        let mut inp = Input::default();

        let shift = bound_pause_buttons(&mut inp, &bindings, 0, 0, true, |_| Some(true));
        assert_eq!(shift.held, 1 << back);
        assert_eq!(shift.presses(0), 1 << back);
        assert_eq!(shift.presses(shift.held), 0);
        let disabled = bound_pause_buttons(&mut inp, &bindings, 0, 0, true, |_| None);
        assert_eq!(disabled.held, 0);
        let pad = bound_pause_buttons(&mut inp, &bindings, 1 << 3, 1 << 3, true, |_| None);
        assert_eq!(pad.presses(0), 1 << back);
    }

    #[test]
    fn a_rebound_controller_back_does_not_leave_the_face_button_active() {
        let mut bindings = pause_bindings();
        bindings.pad[binds::control::B][0] = 4;
        let mut inp = Input { nav: nav::BACK, ..Input::default() };
        let face = 1 << 1;

        let fallback = bound_pause_buttons(&mut inp, &bindings, face, face, true, |_| None);
        assert_eq!(fallback.presses(0), 0);
        assert_eq!(inp.nav, 0);
        inp.nav = nav::BACK;
        bound_pause_buttons(&mut inp, &bindings, face, 0, true, |_| None);
        assert_eq!(inp.nav, 0, "a renderer edge may arrive during a held face press");
        inp.keys.push(vk::ESCAPE);
        inp.nav = nav::BACK;
        bound_pause_buttons(&mut inp, &bindings, face, face, true, |_| None);
        assert_eq!(inp.nav, nav::BACK);
    }

    #[test]
    fn a_side_mouse_button_can_drive_a_bound_shoulder() {
        let mut bindings = pause_bindings();
        bindings.key[PAUSE_R][0] = 0x05; // Mouse 4.
        let mut inp = Input::default();

        let mouse = bound_pause_buttons(&mut inp, &bindings, 0, 0, true, |_| Some(true));
        assert_eq!(mouse.presses(0), 1 << PAUSE_R);
        assert_eq!(mouse.presses(mouse.held), 0);
    }

    #[test]
    fn only_a_queued_enter_can_trigger_the_native_binding() {
        let mut bindings = pause_bindings();
        let pause = binds::control::PLUS;
        bindings.key[pause][0] = vk::RETURN as u8;
        let mut inp = Input::default();

        // Alt+Enter leaves the key physically down but the renderer receives no ordinary Enter.
        let reserved = bound_pause_buttons(&mut inp, &bindings, 0, 0, true, |_| Some(true));
        assert_eq!(reserved.presses(0), 0);
        inp.keys.push(vk::RETURN);
        inp.nav = nav::CONFIRM;
        let enter = bound_pause_buttons(&mut inp, &bindings, 0, 0, true, |_| Some(true));
        assert_eq!(enter.presses(0), 1 << pause);
        assert_eq!(inp.nav, 0);
    }

    #[test]
    fn remapped_shoulders_consume_only_their_own_list_navigation() {
        let mut bindings = pause_bindings();
        bindings.key[PAUSE_R][0] = vk::DOWN as u8;
        bindings.pad[PAUSE_R][0] = 12; // D-pad Down.
        let mut inp = Input { keys: vec![vk::DOWN, vk::LEFT], nav: nav::DOWN | nav::LEFT, ..Input::default() };

        let expected = 1 << PAUSE_R;
        let key = bound_pause_buttons(&mut inp, &bindings, 0, 0, true, |_| Some(true));
        assert_eq!(key.presses(0), expected);
        assert_eq!(inp.keys, [vk::LEFT]);
        assert_eq!(inp.nav, nav::LEFT);

        inp.nav = nav::DOWN | nav::LEFT;
        let pad = bound_pause_buttons(&mut inp, &bindings, PAD_DOWN, PAD_DOWN, true, |_| None);
        assert_eq!(pad.presses(0), expected);
        assert_eq!(inp.nav, nav::LEFT);

        inp.nav = nav::DOWN;
        let repeat = bound_pause_buttons(&mut inp, &bindings, PAD_DOWN, 0, true, |_| None);
        assert_eq!(repeat.held, expected);
        assert_eq!(repeat.presses(0), 0);
        assert_eq!(inp.nav, 0, "holding a remapped shoulder must not repeat list movement");
    }

    #[test]
    fn the_stick_chooses_one_cardinal_direction_and_releases_at_neutral() {
        assert_eq!(stick_dpad([2500, 4000], 0), 0);
        assert_eq!(stick_dpad([0, 20_000], 0), PAD_UP);
        assert_eq!(stick_dpad([0, -20_000], 0), PAD_DOWN);
        assert_eq!(stick_dpad([-20_000, 1_000], 0), PAD_LEFT);
        assert_eq!(stick_dpad([24_000, 20_000], 0), PAD_RIGHT);
        assert_eq!(stick_dpad([0, 0], PAD_RIGHT), 0);
    }

    #[test]
    fn near_diagonals_do_not_turn_vertical_navigation_into_a_column_change() {
        assert_eq!(stick_dpad([21_000, 20_000], PAD_UP), PAD_UP);
        assert_eq!(stick_dpad([20_000, 21_000], PAD_RIGHT), PAD_RIGHT);
        assert_eq!(stick_dpad([28_000, 20_000], PAD_UP), PAD_RIGHT);
        assert_eq!(stick_dpad([0, 13_000], PAD_UP), PAD_UP);
        assert_eq!(stick_dpad([0, 11_000], PAD_UP), 0);
    }
}
