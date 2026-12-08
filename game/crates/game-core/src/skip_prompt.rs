//! The game's skip prompt (`UIEventSkipScreen`, its layout `EventSkip_00`: "Skip" and the skip button's icon at the
//! bottom right) shown over a mod's scene (`game.skipPrompt`: api's `services::skip_prompt`), the way the game's event
//! skip controller shows it over the game's own events. That controller (its per-frame update `f_80592700`, in the
//! table `0x84b41598`) runs only while one of the game's events plays, so a mod's scene has none: this does what it
//! does, with the same screen and the same buttons.
//!
//! - The screen is one of the UI's own, there with the game's common screens: found by its name's hash through the
//!   screen manager (`[[saves.screenMgrRef]]`) with the controller's own find (`skip.screenFind`: the screens' index,
//!   then the cast to UIEventSkipScreen; 0 when it is not there).
//! - Shown: its guide's kind set (`+0x2b8`, the controller's `f_833fbed0`: 9, the kind it shows on a press), then the
//!   screen's own open (its table's `+0x28`, `(screen, 1)`) when it is closed or going.
//! - Hidden: the screen's own close (its table's `+0x30`, `(screen, -1)`).
//! - The controller's input ([`Prompt`]): the top face button shows the prompt, Plus while it shows skips, and it goes
//!   by itself 180 of the game's frames after it was shown. The buttons are the player's, read before any mod's filter
//!   (a scene keeps the controller from the game, as the game's events do).
//!
//! Every call is made on the game's own thread (the acquire phase).

use guest::GameFn;

use crate::call::{self, Caller};
use crate::locations::Location;
use crate::mem;

/// murmur3("EventSkip_00"): the prompt's screen, by its layout's name.
pub const SCREEN_HASH: u32 = 0xb928_3e8a;
/// The screen's guide kind (what the controller's `f_833fbed0` writes).
pub const KIND: u64 = 0x2b8;
/// The kind the controller shows on a press (3 is the one it shows by itself as an event begins).
pub const KIND_ON_PRESS: u32 = 9;
/// The screen's own open in its table: `(screen, 1)` plays its In.
pub const OPEN_SLOT: u64 = 0x28;
/// The screen's own close in its table: `(screen, -1)` plays its Out.
pub const CLOSE_SLOT: u64 = 0x30;
/// The screen's phase byte: 3 while it goes (its Out).
pub const PHASE: u64 = 0x1a6;
/// The phase of a screen going.
pub const PHASE_GOING: u8 = 3;
/// How long the prompt shows after the press that showed it, in the game's frames (the controller's 180.0).
pub const SHOW_FRAMES: f64 = 180.0;
/// The game's frames a second the controller's count is in.
pub const FRAMES_A_SECOND: f64 = 60.0;

/// Whether this build has what the prompt needs.
#[must_use]
pub fn available() -> bool {
    Location::skip_screenFind.func().is_some()
        && Location::saves_screenClosed.func().is_some()
        && Location::saves_screenMgrRef.addr() != 0
}

fn manager() -> u64 {
    mem::read_ptr(Location::saves_screenMgrRef.addr(), 0).and_then(|p| mem::read_ptr(p, 0)).unwrap_or(0)
}

/// A virtual function of `obj` (its table's byte offset `slot`), 0 none.
fn virt(obj: u64, slot: u64) -> u64 {
    mem::read_ptr(obj, 0).and_then(|vt| mem::read_ptr(vt, slot)).unwrap_or(0)
}

/// The prompt's screen now, 0 none (the UI not made yet: the title screen's first frames).
pub fn screen(c: &mut impl Caller) -> u64 {
    let m = manager();
    if m == 0 {
        return 0;
    }
    call::at(c, Location::skip_screenFind, &[m, u64::from(SCREEN_HASH)]).unwrap_or(0)
}

fn closed(c: &mut impl Caller, screen: u64) -> bool {
    call::at(c, Location::saves_screenClosed, &[screen]).is_ok_and(|r| r & 1 != 0)
}

fn call_slot(c: &mut impl Caller, screen: u64, slot: u64, arg: u64, what: &'static str) -> bool {
    let f = virt(screen, slot);
    if f == 0 {
        return false;
    }
    call::fixed(GameFn(f), what).is_ok_and(|f| c.call(f, &[screen, arg]).is_ok())
}

/// Shows the prompt as the controller does on a press: false when its screen is not there.
pub fn show(c: &mut impl Caller) -> bool {
    let s = screen(c);
    if s == 0 {
        return false;
    }
    if closed(c, s) || mem::read::<u8>(s, PHASE) == Some(PHASE_GOING) {
        let _ = mem::write::<u32>(s, KIND, KIND_ON_PRESS);
        return call_slot(c, s, OPEN_SLOT, 1, "the skip prompt's open");
    }
    true
}

/// Takes the prompt away (its Out): false when its screen is not there.
pub fn hide(c: &mut impl Caller) -> bool {
    let s = screen(c);
    if s == 0 {
        return false;
    }
    if closed(c, s) {
        return true;
    }
    call_slot(c, s, CLOSE_SLOT, u64::from(u32::MAX), "the skip prompt's close")
}

/// What a frame of the prompt does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Nothing changes.
    Stay,
    /// The prompt is shown (the top face button pressed).
    Show,
    /// Its time is up: it goes.
    Hide,
    /// Plus pressed while it shows: the scene is skipped, and the prompt goes.
    Skipped,
}

/// The controller's own input, frame by frame: which buttons do what, and how long the prompt shows.
#[derive(Debug, Clone, Copy, Default)]
pub struct Prompt {
    /// The game's frames left while it shows.
    left: Option<f64>,
    /// The buttons down the frame before (a press is a button going down).
    was_show: bool,
    was_skip: bool,
}

impl Prompt {
    /// One frame: `show` the top face button down, `skip` Plus down, `dt` the frame's seconds.
    pub fn step(&mut self, show: bool, skip: bool, dt: f64) -> Step {
        let (show_pressed, skip_pressed) = (show && !self.was_show, skip && !self.was_skip);
        self.was_show = show;
        self.was_skip = skip;
        match self.left {
            None if show_pressed => {
                self.left = Some(SHOW_FRAMES);
                Step::Show
            }
            None => Step::Stay,
            Some(_) if skip_pressed => {
                self.left = None;
                Step::Skipped
            }
            Some(left) => {
                let left = left - dt * FRAMES_A_SECOND;
                if left <= 0.0 {
                    self.left = None;
                    Step::Hide
                } else {
                    self.left = Some(left);
                    Step::Stay
                }
            }
        }
    }

    /// Whether the prompt shows now.
    #[must_use]
    pub fn shown(&self) -> bool {
        self.left.is_some()
    }

    /// Back to nothing shown; the buttons down now are not presses (`show`, `skip` as they are).
    pub fn reset(&mut self, show: bool, skip: bool) {
        *self = Self { left: None, was_show: show, was_skip: skip };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f64 = 1.0 / 60.0;

    #[test]
    fn the_top_button_shows_it_and_plus_then_skips() {
        let mut p = Prompt::default();
        assert_eq!(p.step(false, false, DT), Step::Stay);
        assert_eq!(p.step(false, true, DT), Step::Stay, "plus with nothing shown: nothing");
        assert_eq!(p.step(true, false, DT), Step::Show);
        assert!(p.shown());
        assert_eq!(p.step(true, false, DT), Step::Stay, "held: no second show");
        assert_eq!(p.step(false, true, DT), Step::Skipped);
        assert!(!p.shown());
    }

    #[test]
    fn plus_held_from_before_the_prompt_is_no_skip() {
        let mut p = Prompt::default();
        p.step(false, true, DT);
        assert_eq!(p.step(true, true, DT), Step::Show);
        assert_eq!(p.step(false, true, DT), Step::Stay, "still the same press");
        p.step(false, false, DT);
        assert_eq!(p.step(false, true, DT), Step::Skipped, "a new press");
    }

    #[test]
    fn it_goes_after_its_frames_and_shows_again_on_a_press() {
        let mut p = Prompt::default();
        p.step(true, false, DT);
        let mut frames = 0;
        while p.step(false, false, DT) == Step::Stay {
            frames += 1;
            assert!(frames < 400);
        }
        assert!((178..=180).contains(&frames), "{frames}");
        assert_eq!(p.step(false, true, DT), Step::Stay, "gone: plus does nothing");
        assert_eq!(p.step(true, false, DT), Step::Show);
    }

    #[test]
    fn a_reset_takes_the_buttons_down_as_held_not_pressed() {
        let mut p = Prompt::default();
        p.step(true, false, DT);
        p.reset(true, true);
        assert!(!p.shown());
        assert_eq!(p.step(true, true, DT), Step::Stay);
    }

    #[test]
    fn the_screen_s_name_hash() {
        assert_eq!(crate::flags::hash(b"EventSkip_00"), SCREEN_HASH);
    }
}
