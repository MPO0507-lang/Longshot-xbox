//! The title screen's Continue taken over by a mod, and a save loaded from the title for it.
//!
//! The title waits for one of its buttons, then a selector on the decided button's name goes on. Both are reached at the
//! wait request's sites:
//! - **A press** ([`on_name`], at `save.listName`, the decided name just written): while a mod has taken Continue, its
//!   name is changed to one the selector does not know, so the title waits again, and the press is counted for the mod.
//! - **A load** ([`answer`], at `save.listBack`, before the request looks for a decided button): with a slot asked for,
//!   the slot is picked as the save list's card picks it ([`crate::title::pick`]) and the wait is answered with
//!   Continue. The title graph was changed so that Continue then loads the picked save
//!   (`content::ainb::title::continue_loads`).
//!
//! A load needs the Continue button's part to answer with, which a press gives: it works from the mod's own menu, opened
//! by that press.

use std::sync::{Mutex, PoisonError};

use game_sites::chain::{self, Handler};
use game_sites::{SiteCx, SiteId};
use guest::GuestCtx;

use crate::locations::Location;
use crate::mem;
use crate::title::{self, Pick};

/// The name the title's selector knows Continue by.
const CONTINUE: &str = "Pa_Button_00";
/// A name it does not know: its last case, which goes back to the wait.
const NOTHING: &str = "Pa_Longshot";
/// The title graph's file name.
const MODULE: &str = "NormalTitle.module";

/// A wait node's request.
const WAIT_REQ: u64 = 32;
/// A request's decided button name `{text, length i32, capacity i32}`.
const REQ_NAME: u64 = 40;
/// A request's decided part.
const REQ_PART: u64 = 184;
/// A node's graph instance (`[+16]` the file, `[[+16]+16]` its bytes).
const NODE_INST: u64 = 8;
/// An `.ainb` file's magic, "AIB ".
const AINB_MAGIC: u32 = 0x2042_4941;
/// Its string pool's offset.
const AINB_POOL: u64 = 0x24;
/// Its file name's offset into the pool.
const AINB_NAME: u64 = 8;

#[derive(Debug, Default)]
struct State {
    /// Whose Continue is.
    owner: Option<u64>,
    /// Presses not yet taken.
    presses: u32,
    /// The title's wait node and Continue's part, as the last press had them.
    pressed: Option<(u64, u64)>,
    /// The slot asked for.
    load: Option<u32>,
}

static STATE: Mutex<State> = Mutex::new(State { owner: None, presses: 0, pressed: None, load: None });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Adds the press's handler: false when this game build has not the site.
pub fn install() -> bool {
    SiteId::by_name("save.listName").is_some_and(|site| chain::add(site, 5, Handler::Fn(on_name)).is_ok())
}

/// Whether this game build has what the title menu needs.
#[must_use]
pub fn available() -> bool {
    title::this_build() && ["save.listName", "save.listBack"].iter().all(|s| game_sites::placed(s))
}

/// Gives Continue to `key`: false when another has it.
#[must_use]
pub fn take(key: u64) -> bool {
    let mut s = state();
    if s.owner.is_some_and(|o| o != key) {
        return false;
    }
    s.owner = Some(key);
    true
}

/// Gives Continue back to the game, if `key` has it.
pub fn release(key: u64) {
    let mut s = state();
    if s.owner == Some(key) {
        *s = State::default();
    }
}

/// The presses of `key`'s Continue since the last call.
pub fn presses(key: u64) -> u32 {
    let mut s = state();
    if s.owner == Some(key) { std::mem::take(&mut s.presses) } else { 0 }
}

/// Asks for the save in `slot` to be loaded: false when Continue has not been chosen on this title.
#[must_use]
pub fn load(slot: u32) -> bool {
    let mut s = state();
    if s.pressed.is_none() {
        return false;
    }
    s.load = Some(slot);
    true
}

/// A NUL-terminated string of at most `max` bytes.
fn text(at: u64, max: u64) -> Option<String> {
    let mut out = Vec::new();
    for i in 0..max {
        match mem::read::<u8>(at, i)? {
            0 => return String::from_utf8(out).ok(),
            b => out.push(b),
        }
    }
    None
}

/// The wait node of `req`, when it is the title graph's button wait.
fn title_wait(req: u64) -> Option<u64> {
    let node = req.checked_sub(WAIT_REQ)?;
    let vtable = Location::title_waitNodeVtable.addr();
    if vtable == 0 || mem::read::<u64>(node, 0) != Some(vtable) {
        return None;
    }
    let file = mem::read_ptr(mem::read_ptr(node, NODE_INST)?, 16)?;
    let base = mem::read_ptr(file, 16)?;
    if mem::read::<u32>(base, 0) != Some(AINB_MAGIC) {
        return None;
    }
    let pool = u64::try_from(mem::read::<i32>(base, AINB_POOL)?).ok()?;
    let at = u64::try_from(mem::read::<i32>(base, AINB_NAME)?).ok()?;
    (text(base + pool + at, 64)? == MODULE).then_some(node)
}

/// The request's decided name.
fn name_of(req: u64) -> Option<String> {
    let buf = mem::read_ptr(req + REQ_NAME, 0)?;
    let len = mem::read::<u32>(req + REQ_NAME, 8)?.min(63);
    let mut out = vec![0u8; len as usize];
    mem::read_bytes(buf, 0, &mut out).then_some(())?;
    String::from_utf8(out).ok()
}

/// The request's decided name set to `name`: false when it does not fit.
fn set_name(req: u64, name: &str) -> bool {
    let at = req + REQ_NAME;
    let (Some(buf), Some(cap)) = (mem::read_ptr(at, 0), mem::read::<i32>(at, 12)) else { return false };
    if buf == 0 || usize::try_from(cap).map_or(true, |c| c <= name.len()) {
        return false;
    }
    let mut bytes = name.as_bytes().to_vec();
    bytes.push(0);
    mem::write_bytes(buf, 0, &bytes) && mem::write::<u32>(at, 8, name.len() as u32)
}

/// A decided name was written into `req`.
fn decided(req: u64) {
    let mut s = state();
    if s.owner.is_none() {
        return;
    }
    let Some(node) = title_wait(req) else { return };
    if name_of(req).as_deref() != Some(CONTINUE) {
        return;
    }
    let Some(part) = mem::read_ptr(req, REQ_PART).filter(|&p| p != 0) else { return };
    if set_name(req, NOTHING) {
        s.pressed = Some((node, part));
        s.presses = s.presses.saturating_add(1);
    }
}

/// `save.listName` (x20 the request).
fn on_name(cx: &mut SiteCx<'_, '_>) -> i32 {
    decided(cx.guest().x(20));
    cx.next()
}

/// `save.listBack` (x0 the request): true when the request was answered for a load, with x0 set.
pub fn answer(g: &mut GuestCtx<'_>) -> bool {
    let req = g.x(0);
    let (slot, node, part) = {
        let s = state();
        match (s.load, s.pressed) {
            (Some(slot), Some((node, part))) => (slot, node, part),
            _ => return false,
        }
    };
    if title_wait(req) != Some(node) {
        return false;
    }
    // (not under the lock: the pick calls into the game)
    match title::pick(g, slot) {
        Pick::NotYet => false,
        Pick::Cannot(why) => {
            host_sys::log::warn(&format!("title menu: save slot {slot} cannot be loaded: {why}"));
            state().load = None;
            false
        }
        Pick::Picked => {
            if !set_name(req, CONTINUE) || !mem::write::<u64>(req, REQ_PART, part) {
                state().load = None;
                return false;
            }
            let mut s = state();
            (s.load, s.pressed) = (None, None);
            host_sys::log::info(&format!("title menu: loading save slot {slot}"));
            g.set_x(0, 1);
            true
        }
    }
}
