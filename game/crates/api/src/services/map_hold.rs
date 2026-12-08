//! `game.holdMap`: the loading screen kept up over a loaded map while a mod puts its things in it. The game's side is
//! `content::ainb::hold` (the after-load graph waits on a flag before it lets the screen go, served changed by
//! [`crate::map_hold`]); here the holds are counted and the flag is set while one of the load's is held.
//!
//! A load is the map watch's (`game_core::watch`): `mapLoading` opens it, `mapLoaded` marks it loaded. Holds are
//! taken while it is open; from the frame after `mapLoaded` (the frame its listeners took theirs in) the flag is true
//! while any is held, for [`HOLD_MAX`] at most (the flag is Longshot's own, `content::ainb::hold::FLAG`, added to the
//! game's flag list by [`crate::map_hold`]: nothing of the game sets it). When the last hold goes, the time is up or the next load
//! begins, the flag is false again and the load's holds end.

use std::time::{Duration, Instant};

use game_sites::MainThread;

use crate::bindings::{HandleType, MapHoldApi};
use crate::call::{CallCx, ModId};
use crate::error::{ApiError, ApiResult};
use crate::journal::LiveKey;
use crate::value::Handle;

use super::Services;
use super::slots::Slots;

/// Holds at once, all mods together.
pub const HOLDS_MAX: usize = 32;
/// The longest a load's screen is held after `mapLoaded`.
pub const HOLD_MAX: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// No load open: no hold may be taken.
    Idle,
    /// A map loads.
    Loading,
    /// The map is loaded, since then; the screen is held while a hold is.
    Loaded(Instant),
}

pub(crate) struct MapHolds {
    holds: Slots<LiveKey>,
    phase: Phase,
    /// The flag as last written (true: held).
    set: bool,
}

impl Default for MapHolds {
    fn default() -> Self {
        Self { holds: Slots::new(HandleType::MapHold, HOLDS_MAX), phase: Phase::Idle, set: false }
    }
}

fn flag_hash() -> u32 {
    game_core::flags::hash(content::ainb::hold::FLAG.as_bytes())
}

/// The flag written: true when written (or as wanted already).
fn write_flag(on: bool) -> bool {
    let Some(mgr) = game_core::flags::GameData::current() else { return false };
    let h = flag_hash();
    if mgr.bool(h) == Some(on) {
        return true;
    }
    mgr.set_bool(h, on).is_ok()
}

impl Services {
    /// `game.holdMap`.
    pub(crate) fn map_hold_take(&self, cx: &CallCx<'_>) -> ApiResult<Handle> {
        let main = cx.main()?;
        let id = cx.mod_id.clone();
        let h = {
            let mut s = self.map_holds.borrow_mut();
            if s.phase == Phase::Idle {
                return Err(ApiError::context(
                    "a map is held only while it loads (from mapLoading) or at its mapLoaded, before its screen goes",
                ));
            }
            let Some(h) = s.holds.insert(&id, LiveKey::default()) else {
                return Err(ApiError::limit(format!(
                    "{HOLDS_MAX} map holds are held at once, all mods together: release one first"
                )));
            };
            h
        };
        let owner = id.clone();
        let key = self.live_add(main, &id, "a map's loading screen held (game.holdMap)".into(), move |s, _| {
            s.map_hold_give(&owner, h);
        });
        if let Some(k) = self.map_holds.borrow_mut().holds.get_mut(&id, h) {
            *k = key;
        }
        Ok(h)
    }

    fn map_hold_give(&self, id: &ModId, h: Handle) -> Option<LiveKey> {
        self.map_holds.borrow_mut().holds.remove(id, h)
    }

    /// Every hold of the load ended (its screen went, or the next load began).
    fn map_holds_end(&self) {
        let keys: Vec<LiveKey> = {
            let mut s = self.map_holds.borrow_mut();
            let all: Vec<(ModId, Handle)> = s.holds.iter().map(|(h, id, _)| (id.clone(), h)).collect();
            all.into_iter().filter_map(|(id, h)| s.holds.remove(&id, h)).collect()
        };
        for k in keys {
            self.live_end(k);
        }
    }

    /// The map watch saw a load begin (`loaded` false) or end.
    pub(crate) fn map_hold_event(&self, loaded: bool) {
        if loaded {
            let mut s = self.map_holds.borrow_mut();
            if s.phase == Phase::Loading {
                s.phase = Phase::Loaded(Instant::now());
            }
            return;
        }
        self.map_holds_end();
        let mut s = self.map_holds.borrow_mut();
        s.phase = Phase::Loading;
        if s.set {
            s.set = !write_flag(false);
        }
    }

    /// Once a frame, after the game's events: the flag set while a loaded map's hold is held, and the holds ended
    /// when the screen may go.
    pub(crate) fn map_hold_step(&self, _main: &MainThread) {
        let (phase, n) = {
            let s = self.map_holds.borrow();
            (s.phase, s.holds.iter().count())
        };
        let Phase::Loaded(since) = phase else { return };
        let late = since.elapsed() >= HOLD_MAX;
        if n > 0 && !late {
            let mut s = self.map_holds.borrow_mut();
            if !s.set {
                s.set = write_flag(true);
                if !s.set {
                    host_sys::log::warn("mods: a map's hold: the game's flag could not be set; its screen goes now");
                }
            }
            if s.set {
                return;
            }
        }
        if late && n > 0 {
            let who: Vec<String> = self.map_holds.borrow().holds.iter().map(|(_, id, _)| id.to_string()).collect();
            host_sys::log::warn(&format!(
                "mods: a map's loading screen was held {} s, the most: it goes now (held by {})",
                HOLD_MAX.as_secs(),
                who.join(", ")
            ));
        }
        self.map_holds_end();
        let mut s = self.map_holds.borrow_mut();
        s.phase = Phase::Idle;
        if s.set || late {
            s.set = !write_flag(false);
        }
    }
}

impl MapHoldApi for Services {
    fn release(&self, cx: &mut CallCx<'_>, this: Handle) -> ApiResult<()> {
        cx.main()?;
        if let Some(key) = self.map_hold_give(cx.mod_id, this) {
            self.live_end(key);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::call::{CallHost, HeapCharge, HeapCounter, Promise, Settlements};
    use crate::disk::MemDisk;
    use crate::error::ErrorClass;
    use crate::manifest::{Reader, parse};
    use crate::perms::Grants;
    use crate::value::{CallbackId, Value};
    use std::sync::Arc;

    struct Host(Arc<Settlements>);

    impl CallHost for Host {
        fn promise(&mut self) -> Promise {
            self.0.promise(1)
        }
        fn call_now(&mut self, _cb: CallbackId) -> ApiResult<Value> {
            Err(ApiError::host("none"))
        }
        fn keep(&mut self, _cb: CallbackId) {}
        fn release(&mut self, _cb: CallbackId) {}
        fn charge(&mut self, bytes: usize) -> Option<HeapCharge> {
            HeapCharge::take(&HeapCounter::new(1 << 20), bytes)
        }
        fn fault(&mut self, _at: &str, _what: &str) {}
    }

    #[test]
    fn a_hold_is_taken_in_a_load_and_ends_with_it() {
        let main = MainThread::for_tests();
        let mut s = Services::for_tests(Arc::new(MemDisk::new()));
        let a = ModId::new("a/x");
        let json = format!(
            "{{\"id\":\"{a}\",\"name\":\"X\",\"version\":\"1.0.0\",\"permissions\":[\"state.write\"],\"multiplayer\":\"all\"}}"
        );
        let m = Arc::new(parse(json.as_bytes(), Reader::Player).unwrap());
        s.mod_starting(&main, &a, &m, &Grants::from_names(["state.write"]), true);
        let mut h = Host(Arc::default());
        let take = |s: &Services, h: &mut Host| {
            let cx = CallCx::on_main(&main, &a, h);
            s.map_hold_take(&cx).map(|x| (x, ()))
        };
        let e = take(&s, &mut h).expect_err("no load");
        assert_eq!(e.class, ErrorClass::Context);
        s.map_hold_event(false);
        let (first, _) = take(&s, &mut h).expect("in a load");
        s.map_hold_event(true);
        assert_eq!(s.map_holds.borrow().holds.iter().count(), 1);
        // (no game here: the flag cannot be set, so the screen goes at once and the load's holds end)
        s.map_hold_step(&main);
        assert_eq!(s.map_holds.borrow().holds.iter().count(), 0);
        assert_eq!(take(&s, &mut h).expect_err("the screen went").class, ErrorClass::Context);
        // (a release after the end does nothing)
        let mut cx = CallCx::on_main(&main, &a, &mut h);
        MapHoldApi::release(&s, &mut cx, first).unwrap();
        // (the next load ends any hold left of the last)
        s.map_hold_event(false);
        take(&s, &mut h).expect("in the next load");
        s.map_hold_event(false);
        assert_eq!(s.map_holds.borrow().holds.iter().count(), 0);
        // (a stopped mod's hold ends)
        take(&s, &mut h).expect("again");
        s.mod_stopped(&main, &a);
        assert_eq!(s.map_holds.borrow().holds.iter().count(), 0);
    }
}
