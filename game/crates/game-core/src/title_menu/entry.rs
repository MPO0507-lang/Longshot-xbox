//! The title screen's list (Continue, New Game, Options): an entry of a mod's own in its spare slot
//! (`game.titleMenu`'s `setEntry`, api::services::title_menu).
//!
//! The list is a screen of four slots (`Pa_Button_00` to `03`, [`layout::TITLE_LIST_VTABLE`]) the game fills in order:
//! Continue with a save, New Game, Options. The rest stay hidden, and the last is never used. An entry is shown in the
//! first hidden slot after the game's rows: its layout pane's shown bit set and its y put a row under the game's last
//! (the game lays the list out for one more row and its focus reaches it), its label written in the row's four text
//! boxes (each keeps a pointer to UTF-8 and its bytes; laid out again, the layout counts the glyphs itself).
//!
//! Called from the menu screens' update hook (`menu.update`, [`crate::menus::tick`]), on the game's job threads, before
//! the screen's own update: each update sets the slot again, so the game's own layout never hides it for a frame. The
//! API's side (the main thread) sets what is wanted ([`set_entry`]) and reads whether the entry has the focus
//! ([`focused`]); the input it takes from the game is the input service's (api::services::input).
//!
//! Found on build e0f3ccfa (docs/dev/reference/title-screen.md): on another build the screen is never this one and nothing
//! is shown.

use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard};

use crate::call::{Caller, menus as call};
use crate::layout::menus as layout;
use crate::menus::{each_entry, peek64};

/// The longest label, in bytes.
pub const LABEL_MAX: usize = 240;
/// The label's buffers' size (two: one shown while the other is written).
const BUF: u64 = 256;
/// How long after its last update the title list counts as up (the hook runs each frame it is).
const UP_NS: i64 = 250_000_000;

/// What the API wants shown, and what the hook did with it.
struct State {
    /// The entry's label; `None`: no entry.
    want: Option<String>,
    /// The label written into the boxes, and into which buffer.
    written: Option<(String, usize)>,
    /// The two label buffers (the system region's, kept for the session); 0 until the first label.
    bufs: [u64; 2],
    /// The screen and the slot the entry was shown in.
    shown_in: Option<(u64, usize)>,
}

static STATE: Mutex<State> = Mutex::new(State { want: None, written: None, bufs: [0; 2], shown_in: None });
/// The entry has the focus.
static FOCUSED: AtomicBool = AtomicBool::new(false);
/// The entry shows (its slot taken and its label written).
static SHOWN: AtomicBool = AtomicBool::new(false);
/// When the title list's last update ran (`host_sys::time::now_ns`).
static LIST_AT: AtomicI64 = AtomicI64::new(i64::MIN / 2);

fn lock() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The entry to show (`Some(label)`, at most [`LABEL_MAX`] bytes, cut on a character's edge), or none. Any thread.
pub fn set_entry(label: Option<&str>) {
    let label = label.map(|l| {
        let mut end = l.len().min(LABEL_MAX);
        while !l.is_char_boundary(end) {
            end -= 1;
        }
        l[..end].to_owned()
    });
    let mut s = lock();
    if s.want != label {
        s.want = label;
    }
    if s.want.is_none() {
        FOCUSED.store(false, Ordering::Relaxed);
    }
}

/// The title list is up (its update ran in the last quarter second).
#[must_use]
pub fn list_up() -> bool {
    host_sys::time::now_ns().saturating_sub(LIST_AT.load(Ordering::Relaxed)) < UP_NS
}

/// The entry shows in the title list now.
#[must_use]
pub fn shown() -> bool {
    SHOWN.load(Ordering::Relaxed) && list_up()
}

/// The entry has the focus now.
#[must_use]
pub fn focused() -> bool {
    FOCUSED.load(Ordering::Relaxed) && shown()
}

/// The slot the entry goes in: the first hidden after the game's last shown row, with that row's y. `None` when every
/// slot is the game's.
fn free_slot(rows: &[u64], own: Option<usize>) -> Option<(usize, f32)> {
    let shown = |p: u64| layout::ROW_FLAGS.read(p).unwrap_or(0) & layout::ROW_SHOWN != 0;
    let last = (0..rows.len()).filter(|&i| Some(i) != own && shown(rows[i])).max()?;
    let slot = own.filter(|&o| o > last).unwrap_or(last + 1);
    (slot < rows.len()).then(|| (slot, layout::ROW_Y.read(rows[last]).unwrap_or(0.0)))
}

/// The row's four text boxes pointed at `text` (`len` bytes) and laid out again; false when it has none.
fn point_boxes(button: u64, text: u64, len: u32) -> bool {
    let part = layout::BUTTON_PART.read(button).unwrap_or(0);
    let mut any = false;
    for i in 0..layout::TEXT_BOXES {
        let b = part.wrapping_add(layout::PART_TEXT_BOXES + i * layout::TEXT_BOX_STRIDE);
        if part == 0 || peek64(b) != layout::TEXT_BOX_VTABLE {
            continue;
        }
        if layout::TEXT_BOX_TEXT.read(b) != Some(text) || layout::TEXT_BOX_BYTES.read(b) != Some(len) {
            let _ = layout::TEXT_BOX_TEXT.write(b, text);
            let _ = layout::TEXT_BOX_BYTES.write(b, len);
            crate::prompts::mark_box(b, layout::TEXT_BOX_DIRTY);
        }
        any = true;
    }
    any
}

/// The label into the buffer not shown now (allocated at the first), its address and bytes.
fn label_buffer(s: &mut State, label: &str) -> Option<(u64, u32)> {
    if let Some((w, i)) = &s.written
        && w == label
    {
        return Some((s.bufs[*i], u32::try_from(label.len()).ok()?));
    }
    if s.bufs[0] == 0 {
        let a = host_sys::mem::sys_alloc(BUF * 2, 16)?;
        s.bufs = [a, a + BUF];
    }
    let i = s.written.as_ref().map_or(0, |(_, i)| 1 - i);
    let mut bytes = label.as_bytes().to_vec();
    bytes.push(0);
    if !crate::mem::write_bytes(s.bufs[i], 0, &bytes) {
        return None;
    }
    s.written = Some((label.to_owned(), i));
    Some((s.bufs[i], u32::try_from(label.len()).ok()?))
}

/// `menu.update` (a job thread): the title list's update, before its own runs. Any other screen: nothing.
pub(crate) fn tick(c: &mut impl Caller, screen: u64) {
    if peek64(screen) != layout::TITLE_LIST_VTABLE {
        return;
    }
    LIST_AT.store(host_sys::time::now_ns(), Ordering::Relaxed);
    let mut s = lock();
    let mut buttons = Vec::with_capacity(layout::TITLE_SLOTS);
    each_entry(screen, layout::TITLE_SLOTS, |b| buttons.push(b));
    let lay = layout::SCREEN_LAYOUT.read(screen).unwrap_or(0);
    if buttons.len() != layout::TITLE_SLOTS || lay == 0 {
        return;
    }
    let mut rows = Vec::with_capacity(layout::TITLE_SLOTS);
    for &b in &buttons {
        let name = layout::BUTTON_NAME.read(b).unwrap_or(0);
        let pane = if b != 0 && name != 0 { call::layout_pane(c, lay, name).unwrap_or(0) } else { 0 };
        if pane == 0 {
            return;
        }
        rows.push(pane);
    }
    let own = s.shown_in.filter(|(sc, _)| *sc == screen).map(|(_, i)| i);
    let Some(label) = s.want.clone() else {
        // (no entry: the slot it took hidden again)
        if let Some(i) = own {
            let flags = layout::ROW_FLAGS.read(rows[i]).unwrap_or(0);
            let _ = layout::ROW_FLAGS.write(rows[i], flags & !layout::ROW_SHOWN);
        }
        s.shown_in = None;
        SHOWN.store(false, Ordering::Relaxed);
        FOCUSED.store(false, Ordering::Relaxed);
        return;
    };
    let Some((slot, last_y)) = free_slot(&rows, own) else {
        SHOWN.store(false, Ordering::Relaxed);
        FOCUSED.store(false, Ordering::Relaxed);
        return;
    };
    let row = rows[slot];
    let flags = layout::ROW_FLAGS.read(row).unwrap_or(0);
    if flags & layout::ROW_SHOWN == 0 {
        let _ = layout::ROW_FLAGS.write(row, flags | layout::ROW_SHOWN);
    }
    let _ = layout::ROW_Y.write(row, last_y - layout::ROW_STEP);
    if s.shown_in != Some((screen, slot)) {
        s.shown_in = Some((screen, slot));
        // (a new screen or slot: its boxes written again)
        s.written = None;
        host_sys::log::info(&format!("title menu: an entry shown in the title list's slot {slot}"));
    }
    let ok = label_buffer(&mut s, &label).is_some_and(|(text, len)| point_boxes(buttons[slot], text, len));
    SHOWN.store(ok, Ordering::Relaxed);
    FOCUSED.store(ok && layout::BUTTON_STATE.read(buttons[slot]) == Some(layout::BUTTON_FOCUSED), Ordering::Relaxed);
}

/// The fake game's title list (`game.titleMenu` of mod test): up or not, the entry focused or not; what the API asked
/// for is read with [`wanted`].
#[cfg(feature = "fake")]
pub fn fake_list(up: bool, focused: bool) {
    let want = lock().want.is_some();
    LIST_AT.store(if up { host_sys::time::now_ns() } else { i64::MIN / 2 }, Ordering::Relaxed);
    SHOWN.store(up && want, Ordering::Relaxed);
    FOCUSED.store(up && want && focused, Ordering::Relaxed);
}

/// The label the API asked for (the fake game's and the tests' view).
#[must_use]
pub fn wanted() -> Option<String> {
    lock().want.clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_is_cut_on_a_characters_edge() {
        let long = "é".repeat(200);
        set_entry(Some(&long));
        let w = wanted().unwrap();
        assert!(w.len() <= LABEL_MAX && w.chars().all(|c| c == 'é'));
        set_entry(None);
        assert_eq!(wanted(), None);
        assert!(!focused());
    }
}
