//! Controls' D-pad down shortcut. Only a short press reaches the boots action, on release.
use api::settings::OptionsFile;
use game_core::{locations::Location, mem, session, state};
use guest::{Ctx, GameFn, GuestCtx};
use std::sync::Mutex;

const DOWN: u64 = 1 << 15;
const SHOWN: i32 = 1;
const HIDDEN: i32 = 2;

#[derive(Default)]
struct Press {
    held: bool,
    since: Option<i64>,
    consumed: bool,
    tap_until: i64,
}

impl Press {
    // (toggle, pass through). Keep a tap visible across several controller reads.
    fn step(&mut self, down: bool, playing: bool, now: i64) -> (bool, bool) {
        if down && !self.held && playing {
            self.since = Some(now);
        }
        self.held = down;
        if !playing {
            self.since = None;
        }
        if !down {
            self.consumed = false;
            if self.since.take().is_some() {
                self.tap_until = now + 100_000_000;
            }
        }
        let fire = self.since.is_some_and(|start| now - start >= 350_000_000);
        if fire {
            self.since = None;
            self.consumed = true;
        }
        (fire, (down && self.since.is_none() && !self.consumed) || now < self.tap_until)
    }
}

// MapMenu_00 also serves the pause map. Only the small form (+0x2350) belongs to this shortcut.
fn screen(g: &mut GuestCtx<'_>) -> Option<u64> {
    let holder = mem::read_ptr(Location::saves_screenMgrRef.addr(), 0)?;
    let manager = mem::read_ptr(holder, 0)?;
    mem::read_ptr(manager, 0x48)?;
    let s = g.call(Location::minimap_find.func()?, &[manager, 0xc333_2ad4]).ok()?;
    (s != 0 && mem::read_ptr(s, 0)? == Location::minimap_class.addr()).then_some(s)
}

#[derive(Default)]
struct Toggle {
    press: Press,
    drawn: Option<u64>,
    opened: Option<u64>,
    last_update: Option<i64>,
    closed: u8,
}

impl Toggle {
    fn update(&mut self, g: &mut GuestCtx<'_>, buttons: u64, enabled: bool, mut mode: i32, blocked: bool) -> u64 {
        let now = host_sys::time::now_ns();
        let seen = session::player_seen_ns();
        let frame = seen != self.last_update;
        self.last_update = seen;
        let event = state::event_running();
        let playing = !blocked && !event && seen.is_some_and(|t| now - t < 100_000_000);
        let (fire, pass) = if enabled {
            self.press.step(buttons & DOWN != 0, playing, now)
        } else {
            self.press = Press::default();
            mode = 0;
            (false, buttons & DOWN != 0)
        };
        let buttons = if pass { buttons | DOWN } else { buttons & !DOWN };
        if !fire && mode == 0 && self.drawn.is_none() && self.opened.is_none() {
            return buttons;
        }
        let screen = screen(g);
        let byte = |offset| screen.and_then(|s| mem::read::<u8>(s, offset)).unwrap_or(0);
        let mini = byte(0x2350) != 0;
        let visible = byte(0x1a8) != 0;
        let request = byte(0x1a5) as i8;
        let up = request > 0 || (request == 0 && matches!(byte(0x1a6), 1 | 2));
        if fire {
            mode = if mode == SHOWN || (mode == 0 && mini && up && visible) { HIDDEN } else { SHOWN };
            if let Some(doc) = crate::settings_now::opened() {
                doc.set_line("minimap", &mode.to_string());
            }
        }
        let Some(s) = screen else { return buttons };
        if self.drawn == Some(s) && !visible && (!mini || mode == 0) {
            let _ = mem::write(s, 0x1a8, 1u8);
        }
        self.drawn = None;
        if !mini {
            self.opened = None;
            self.closed = 0;
            return buttons;
        }
        if mode == HIDDEN && (!visible || mem::write(s, 0x1a8, 0u8)) {
            self.drawn = Some(s);
        } else if mode == SHOWN && !visible {
            let _ = mem::write(s, 0x1a8, 1u8);
        }
        // Close only a screen we opened. Leave the game's own open/close sequence alone.
        if up && self.opened == Some(s) && (event || mode == 0) {
            if let Some(close) = mem::read_ptr(Location::minimap_class.addr(), 0x30) {
                let _ = g.call(GameFn(close), &[s, (-4i64) as u64]);
            }
            self.opened = None;
        }
        if !up {
            self.opened = None;
        }
        if up || mode != SHOWN || !playing {
            self.closed = 0;
        } else if frame || fire {
            // Pro leaves the minimap closed. Wait out transitions before reopening it.
            self.closed += 1;
            if fire || self.closed >= 20 {
                self.closed = 0;
                if let Some(open) = mem::read_ptr(Location::minimap_class.addr(), 0x28) {
                    if mem::write(s, 0x2354, 0u8) && g.call(GameFn(open), &[s, 3]).is_ok() {
                        self.opened = Some(s);
                    }
                }
            }
        }
        buttons
    }
}

/// First controller's buttons after the optional minimap shortcut.
///
/// # Safety
/// The controller read supplies its own live guest context.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn game_minimap_input(c: *mut Ctx, buttons: u64, enabled: i32, mode: i32, blocked: i32) -> u64 {
    static TOGGLE: Mutex<Option<Toggle>> = Mutex::new(None);
    let Ok(mut slot) = TOGGLE.try_lock() else { return buttons };
    if enabled == 0 && slot.is_none() {
        return buttons;
    }
    // SAFETY: the controller read's context, borrowed for this call alone.
    let Some(c) = (unsafe { c.as_mut() }) else { return buttons };
    let toggle = slot.get_or_insert_default();
    let result = toggle.update(&mut GuestCtx::new(c), buttons, enabled != 0, mode, blocked != 0);
    if enabled == 0 && toggle.drawn.is_none() && toggle.opened.is_none() {
        *slot = None;
    }
    result
}

#[cfg(test)]
mod tests {
    use super::Press;
    #[test]
    fn hold_fires_once_at_350_ms() {
        let mut p = Press::default();
        assert_eq!(p.step(true, true, 0), (false, false));
        assert_eq!(p.step(true, true, 349_999_999), (false, false));
        assert_eq!(p.step(true, true, 350_000_000), (true, false));
        assert_eq!(p.step(true, true, 900_000_000), (false, false));
        assert_eq!(p.step(false, true, 910_000_000), (false, false));
    }
    #[test]
    fn tap_and_interrupted_hold_reach_the_game() {
        let mut p = Press::default();
        p.step(true, true, 0);
        assert_eq!(p.step(false, true, 349_000_000), (false, true));
        assert_eq!(p.step(false, true, 449_000_000), (false, false));
        p.step(true, true, 500_000_000);
        assert_eq!(p.step(true, false, 600_000_000), (false, true));
        assert_eq!(p.step(true, true, 900_000_000), (false, true));
    }

    #[test]
    fn quick_taps_have_two_edges() {
        let mut p = Press::default();
        let mut edges = 0;
        let mut last = false;
        for ms in 0..300 {
            let (fire, pass) = p.step(ms < 20 || (40..60).contains(&ms), true, ms * 1_000_000);
            assert!(!fire);
            if pass && !last {
                edges += 1;
            }
            last = pass;
        }
        assert_eq!(edges, 2);
    }

    #[test]
    fn a_menu_cancels_the_tap_tail() {
        let mut p = Press::default();
        p.step(true, true, 0);
        assert_eq!(p.step(false, true, 10), (false, true));
        assert_eq!(p.step(false, false, 20), (false, false));
        assert_eq!(p.step(false, true, 30), (false, false));
    }
}
