//! The title screen's Continue taken over by a mod, and a save loaded from the title for it.
//!
//! The title waits for one of its buttons, then a selector on the decided button's name goes on. Both are reached at the
//! wait request's sites:
//! - **A press** ([`on_name`], at `save.listName`, the decided name just written): while a mod has taken Continue, its
//!   name is changed to one the selector does not know, so the title waits again, and the press is counted for the mod.
//!   Only where a load could follow: on a title with a save (with none, the first button is New Game), whose graph has
//!   the route ([`Route`]). Anywhere else the button is the game's.
//! - **A load** ([`answer`], at `save.listBack`, before the request looks for a decided button): with a slot asked for,
//!   the slot is picked as the save list's card picks it ([`crate::title::pick`]), the loaded graph's Continue case is
//!   pointed at the saved-game load, and the wait is answered with Continue. The next time the title waits, the case is
//!   put back, so the game's own Continue opens its save list again.
//!
//! A load needs the Continue button's part to answer with, which a press gives: it works from the mod's own menu, opened
//! by that press, until the player chooses another button or leaves the title.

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
/// The most of a loaded graph read (the title's is 23 KB), a page at a time.
const GRAPH_PAGES: u64 = 16;
const PAGE: usize = 0x1000;

/// Where in a title graph's bytes to write, and the value, to make Continue load
/// (`content::ainb::title::continue_route`, which this crate does not hold).
pub type Route = fn(&[u8]) -> Option<(usize, u32)>;

/// Who has Continue.
#[derive(Debug, Clone, Copy)]
pub struct Owner {
    /// Its key, not 0.
    pub key: u64,
    /// The graph's change for a load.
    pub route: Route,
    /// Whether there is a save: whether the title's first button is Continue.
    pub has_save: fn() -> bool,
}

#[derive(Debug)]
struct State {
    owner: Option<Owner>,
    /// Presses not yet taken.
    presses: u32,
    /// The title's wait node and Continue's part, as the last press had them.
    pressed: Option<(u64, u64)>,
    /// The load asked for: which ask it is, and the slot.
    load: Option<(u64, u32)>,
    /// The asks so far.
    asks: u64,
    /// The word written into a loaded graph: its address, what it held, what was written.
    patched: Option<(u64, u32, u32)>,
}

static STATE: Mutex<State> =
    Mutex::new(State { owner: None, presses: 0, pressed: None, load: None, asks: 0, patched: None });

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

/// Gives Continue to `owner`: false when another has it.
#[must_use]
pub fn take(owner: Owner) -> bool {
    let mut s = state();
    if s.owner.is_some_and(|o| o.key != owner.key) {
        return false;
    }
    s.owner = Some(owner);
    true
}

/// Gives Continue back to the game, if `key` has it. A load not yet answered is dropped.
pub fn release(key: u64) {
    let mut s = state();
    if s.owner.is_some_and(|o| o.key == key) {
        s.owner = None;
        s.presses = 0;
        s.pressed = None;
        s.load = None;
    }
}

/// The player left the title: the last press is no longer one to load after.
pub fn forget() {
    let mut s = state();
    s.pressed = None;
    s.load = None;
}

/// The presses of `key`'s Continue since the last call.
pub fn presses(key: u64) -> u32 {
    let mut s = state();
    if s.owner.is_some_and(|o| o.key == key) { std::mem::take(&mut s.presses) } else { 0 }
}

/// Asks for the save in `slot` to be loaded: false when Continue has not been chosen on this title.
#[must_use]
pub fn load(slot: u32) -> bool {
    let mut s = state();
    if s.pressed.is_none() {
        return false;
    }
    s.asks += 1;
    s.load = Some((s.asks, slot));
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

/// The wait node of `req` and its graph's bytes in the game, when it is the title graph's button wait.
fn title_wait(req: u64) -> Option<(u64, u64)> {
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
    (text(base + pool + at, 64)? == MODULE).then_some((node, base))
}

/// Where in the loaded graph at `base` the route writes, and the value.
fn route_at(base: u64, route: Route) -> Option<(u64, u32)> {
    let mut bytes = Vec::new();
    for page in 0..GRAPH_PAGES {
        let mut one = [0u8; PAGE];
        if !mem::read_bytes(base, page * PAGE as u64, &mut one) {
            break;
        }
        bytes.extend_from_slice(&one);
    }
    let (at, value) = route(&bytes)?;
    Some((base + at as u64, value))
}

/// Puts back the word a load wrote, if it is still there.
fn restore(s: &mut State) {
    if let Some((at, old, new)) = s.patched.take()
        && mem::read::<u32>(at, 0) == Some(new)
    {
        let _ = mem::write::<u32>(at, 0, old);
    }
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
    let Some(owner) = state().owner else { return };
    let Some((node, base)) = title_wait(req) else { return };
    if name_of(req).as_deref() != Some(CONTINUE) {
        // (another of the title's buttons: the player went on without the mod's menu)
        forget();
        return;
    }
    if !(owner.has_save)() {
        return;
    }
    if route_at(base, owner.route).is_none() {
        host_sys::log::warn("title menu: this title graph is not one a load can be made on: Continue stays the game's");
        return;
    }
    let Some(part) = mem::read_ptr(req, REQ_PART).filter(|&p| p != 0) else { return };
    let mut s = state();
    if s.owner.is_some_and(|o| o.key == owner.key) && set_name(req, NOTHING) {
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
    {
        let s = state();
        if s.load.is_none() && s.patched.is_none() {
            return false;
        }
    }
    let req = g.x(0);
    let Some((node, base)) = title_wait(req) else { return false };
    let (ask, slot, part, owner) = {
        let mut s = state();
        // (the title waits again: the graph is the game's again)
        restore(&mut s);
        match (s.load, s.pressed, s.owner) {
            (Some((ask, slot)), Some((pressed, part)), Some(owner)) if pressed == node => (ask, slot, part, owner),
            _ => return false,
        }
    };
    // (not under the lock: the pick calls into the game)
    let picked = title::pick(g, slot);
    let route = route_at(base, owner.route);
    let mut s = state();
    // (released, or asked again, while the pick ran: nothing is answered)
    if s.load.is_none_or(|(now, _)| now != ask) {
        return false;
    }
    let cannot = match (picked, route) {
        (Pick::NotYet, _) => return false,
        (Pick::Cannot(why), _) => why,
        (Pick::Picked, None) => "the title graph has no route to the load",
        (Pick::Picked, Some((at, value))) => {
            let old = mem::read::<u32>(at, 0);
            if let Some(old) = old
                && mem::write::<u32>(at, 0, value)
            {
                s.patched = Some((at, old, value));
                if set_name(req, CONTINUE) && mem::write::<u64>(req, REQ_PART, part) {
                    (s.load, s.pressed) = (None, None);
                    host_sys::log::info(&format!("title menu: loading save slot {slot}"));
                    g.set_x(0, 1);
                    return true;
                }
                restore(&mut s);
            }
            "the title's wait could not be answered"
        }
    };
    host_sys::log::warn(&format!("title menu: save slot {slot} cannot be loaded: {cannot}"));
    s.load = None;
    false
}
