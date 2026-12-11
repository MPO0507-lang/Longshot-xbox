//! A held owned horse whose copy was torn down is released before the scene load waits on it (owned.horseWait).
//!
//! Registering a horse (EventCopyAndRegisterOwnedHorse) makes a copy of its actor, keeps the copy's handle in the
//! owned horse manager's slot and marks the copy held. At the next map change the copy is torn down with the map, but
//! nothing of the game's releases the handle: the manager's update acts on a made one only, its unregister needs a
//! flag the copy does not set, and its reset is not reached. The scene load's step that waits for the manager's horses
//! (SeqExecuteOwnedHorseWaitCreateHorses) counts a handle in a teardown state as pending, so the load waited for ever
//! (child Link with young Epona registered, a mod's). At the wait's check, a slot whose handle is torn down is
//! released the way the reset releases it (actors.handleRelease, with 1), and the copy marked free (-1) as the reset
//! and the unregister do; the wait then sees the slot empty, and the load goes on. A handle the release declines (a
//! teardown still going) is left for the next poll. Adult Epona in normal play has no copy, and is not touched.

use std::sync::atomic::{AtomicU32, Ordering};

use game_sites::{SiteCx, SiteFn};
use guest::GuestCtx;

use crate::call;
use crate::layout::fixes::owned_horse as layout;

/// Whether a handle in `state` (its first word) is one whose actor is torn down: the slot is to be released.
#[must_use]
pub fn torn_down(state: u32) -> bool {
    (layout::STATE_TEARDOWN_FIRST..=layout::STATE_TEARDOWN_LAST).contains(&(state & layout::STATE_MASK))
}

/// The slots of `manager` whose handle is torn down, released: how many were. `manager` not the owned horse
/// manager releases nothing.
pub fn release_torn_down(c: &mut impl call::Caller, manager: u64) -> u32 {
    if manager == 0 || layout::VTABLE_FIELD.read(manager) != Some(layout::VTABLE) {
        return 0;
    }
    let mut released = 0;
    for off in [layout::HANDLE_FIRST, layout::HANDLE_SECOND] {
        let handle = crate::mem::read_ptr(manager, off).unwrap_or(0);
        let Some(state) = (handle != 0).then(|| layout::HANDLE_STATE.read(handle)).flatten() else { continue };
        if !torn_down(state) {
            continue;
        }
        if !matches!(call::fixes::handle_release(c, manager + off, layout::RELEASE_ARG), Ok(true)) {
            continue;
        }
        if off == layout::HANDLE_FIRST {
            let _ = layout::HELD.write(manager, layout::HELD_FREE);
        }
        released += 1;
        tell(state & layout::STATE_MASK);
    }
    released
}

/// The log line of a release, the first 8.
fn tell(state: u32) {
    static TOLD: AtomicU32 = AtomicU32::new(0);
    if TOLD.fetch_add(1, Ordering::Relaxed) < 8 {
        host_sys::log::info(&format!(
            "game: owned horse: the held copy was torn down (state {state}): released, the load goes on"
        ));
    }
}

fn wait_site(g: &mut GuestCtx<'_>) -> i32 {
    let manager = g.x(layout::MANAGER_REG);
    release_torn_down(g, manager);
    0
}

pub(crate) fn on_owned_horse_wait(cx: &mut SiteCx<'_, '_>) -> i32 {
    wait_site(cx.guest())
}

/// This module's engine callbacks, by site (for `engine::install`).
pub(crate) const ENGINE_CALLBACKS: &[(&str, SiteFn)] = &[("owned.horseWait", on_owned_horse_wait)];

#[cfg(test)]
mod tests {
    use super::*;
    use host_sys::call::CallResult;
    use host_sys::fake;

    use crate::locations::{Location, fake as locations};

    const MGR: u64 = 0x8000_1000;
    const HANDLE: u64 = 0x8000_2000;
    const RELEASE: u64 = 0x8100_0000;

    /// The manager with a held copy whose handle is in `state`, and a release that frees a state-9 handle only,
    /// clearing its slot, as f_80b4e2e0 does.
    fn held(state: u32) -> guest::Ctx {
        fake::reset();
        fake::map(MGR, 0x400);
        fake::map(HANDLE, 0x40);
        fake::write_u64(MGR, layout::VTABLE);
        fake::write_u64(MGR + layout::HANDLE_FIRST, HANDLE);
        fake::write_u32(MGR + layout::HELD.offset(), 0);
        fake::write_u32(HANDLE, 0x0005_0000 | state);
        locations::set(Location::actors_handleRelease, RELEASE);
        fake::add_function(RELEASE, |a| {
            let h = u64::from_le_bytes(fake::read(a[0], 8).try_into().unwrap());
            let state = u32::from_le_bytes(fake::read(h, 4).try_into().unwrap()) & 0xffff;
            if a[1] != 1 || state != 9 {
                return CallResult::default();
            }
            fake::write_u64(a[0], 0);
            CallResult { x0: 1, ..CallResult::default() }
        });
        guest::Ctx::zeroed()
    }

    fn slot() -> u64 {
        u64::from_le_bytes(fake::read(MGR + layout::HANDLE_FIRST, 8).try_into().unwrap())
    }

    fn held_word() -> i32 {
        i32::from_le_bytes(fake::read(MGR + layout::HELD.offset(), 4).try_into().unwrap())
    }

    #[test]
    fn the_teardown_states_are_7_to_11() {
        let torn: Vec<u32> = (0..16).filter(|&s| torn_down(s)).collect();
        assert_eq!(torn, [7, 8, 9, 10, 11]);
        assert!(torn_down(0x0003_0009), "the state is the low 16 bits");
        assert!(!torn_down(0x0009_0003));
    }

    #[test]
    fn a_torn_down_held_copy_is_released_and_the_slot_freed() {
        let mut raw = held(9);
        let mut g = GuestCtx::new(&mut raw);
        assert_eq!(release_torn_down(&mut g, MGR), 1);
        assert_eq!(slot(), 0, "the wait sees no handle: done");
        assert_eq!(held_word(), layout::HELD_FREE);
        assert!(fake::log_lines().iter().any(|(_, l)| l.contains("torn down (state 9)")));
    }

    #[test]
    fn a_made_or_live_copy_is_left_alone() {
        for state in [0, 3, 4, 5, 6] {
            let mut raw = held(state);
            let mut g = GuestCtx::new(&mut raw);
            assert_eq!(release_torn_down(&mut g, MGR), 0, "state {state}");
            assert_eq!(slot(), HANDLE);
            assert_eq!(held_word(), 0);
        }
    }

    #[test]
    fn a_release_declined_keeps_the_slot_for_the_next_poll() {
        let mut raw = held(10);
        let mut g = GuestCtx::new(&mut raw);
        assert_eq!(release_torn_down(&mut g, MGR), 0);
        assert_eq!(slot(), HANDLE);
        assert_eq!(held_word(), 0);
    }

    #[test]
    fn another_object_or_none_is_left_alone() {
        let mut raw = held(9);
        fake::write_u64(MGR, layout::VTABLE + 8);
        let mut g = GuestCtx::new(&mut raw);
        assert_eq!(release_torn_down(&mut g, MGR), 0);
        assert_eq!(release_torn_down(&mut g, 0), 0);
        assert_eq!(slot(), HANDLE);
    }

    #[test]
    fn every_callback_names_a_site_of_the_def() {
        for (site, _) in ENGINE_CALLBACKS {
            assert!(game_sites::SiteId::by_name(site).is_some(), "{site}");
        }
    }
}
