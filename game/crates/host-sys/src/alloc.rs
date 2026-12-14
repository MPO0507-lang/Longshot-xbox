//! The game's Rust allocations at Windows' commit limit (RAM plus the page file full).
//!
//! Rust's own allocator gives up at once: the allocation fails, std prints `memory allocation of N bytes failed` and
//! the game aborts (exit 0xC0000409 on Windows), with no crash window and no out-of-memory notice. The host's C
//! allocations (`host/mkw_glue.c`'s `hos_alloc_failed`) and the renderer's C++ (`gpu/vk/vk_main.cpp`'s `new_refused`,
//! issue 1280) instead try again for up to 5 s while the renderer's textures give commit back, then show the notice
//! that says what to do and stop with a FATAL line. [`wait_for`] is that wait for the Rust.

use core::ffi::CStr;

/// What the out-of-memory line and the FATAL name (and `HOS_TEST_ALLOC_REFUSE`'s text is matched against).
pub const WHAT: &CStr = c"the game's Rust allocations";
/// How many times a refused allocation is tried again, [`TRY_MS`] apart: 5 s, as the host's and the renderer's.
pub const TRIES: u32 = 100;
/// The wait before each try, in milliseconds.
pub const TRY_MS: u32 = 50;

/// What [`wait_for`] does besides trying again: the system's in the game, a record in a test.
pub trait Hooks {
    /// Waits `ms` milliseconds.
    fn sleep(&mut self, ms: u32);
    /// The first refusal of an allocation of `size` bytes (to be said, at most a few times a run).
    fn refused(&mut self, size: usize);
    /// The allocation of `size` bytes came through after `ms` milliseconds of waiting.
    fn recovered(&mut self, size: usize, ms: u32);
    /// Still refused after the whole wait: the host's out-of-memory line, notice and stop. In the game it does not
    /// return.
    fn gave_up(&mut self, size: usize);
}

/// A refused allocation of `size` bytes: `again` tried after each of up to [`TRIES`] waits of [`TRY_MS`], its pointer
/// returned once it gives one; still null after them all, [`Hooks::gave_up`], and null if that returns. Nothing here
/// allocates: the memory is what has run out.
pub fn wait_for(again: impl FnMut() -> *mut u8, size: usize, hooks: &mut impl Hooks) -> *mut u8 {
    // (as the game's Rust does now: a refusal is the end, std's abort, with no wait and no notice)
    let _ = (again, size, hooks);
    core::ptr::null_mut()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the hooks were asked, in order.
    #[derive(Default)]
    struct Record {
        slept: Vec<u32>,
        refused: Vec<usize>,
        recovered: Vec<(usize, u32)>,
        gave_up: Vec<usize>,
    }

    impl Hooks for Record {
        fn sleep(&mut self, ms: u32) {
            self.slept.push(ms);
        }
        fn refused(&mut self, size: usize) {
            self.refused.push(size);
        }
        fn recovered(&mut self, size: usize, ms: u32) {
            self.recovered.push((size, ms));
        }
        fn gave_up(&mut self, size: usize) {
            self.gave_up.push(size);
        }
    }

    /// What [`wait_for`] did with an allocation the system refuses for its first `refusals` tries again, then gives:
    /// whether it returned the system's pointer (else null), how many times it tried again, and what it asked the
    /// hooks. (The caller's own first try, refused, came before.)
    fn run(refusals: u32, size: usize) -> (bool, u32, Record) {
        let mut block = 0u8;
        let given: *mut u8 = &raw mut block;
        let mut tries = 0u32;
        let mut hooks = Record::default();
        let p = wait_for(
            || {
                tries += 1;
                if tries > refusals { given } else { core::ptr::null_mut() }
            },
            size,
            &mut hooks,
        );
        assert!(p.is_null() || p == given, "a pointer the system never gave");
        (p == given, tries, hooks)
    }

    #[test]
    fn a_refusal_that_passes_waits_for_it() {
        // (the log's case: 1 MiB + 16 refused at the commit limit, commit given back meanwhile; here after 3 more tries)
        let (given, tries, hooks) = run(3, 1_048_592);
        assert!(given, "the allocation came through on its 4th try again, but it was not returned");
        assert_eq!(tries, 4);
        assert_eq!(hooks.slept, vec![TRY_MS; 4], "a wait of {TRY_MS} ms before each try");
        assert_eq!(hooks.refused, vec![1_048_592]);
        assert_eq!(hooks.recovered, vec![(1_048_592, 4 * TRY_MS)]);
        assert!(hooks.gave_up.is_empty(), "the out-of-memory end after an allocation that came through");
    }

    #[test]
    fn a_refusal_that_lasts_ends_in_the_notice_after_5_s() {
        let (given, tries, hooks) = run(u32::MAX, 1_048_592);
        assert!(!given);
        assert_eq!(tries, TRIES, "tried again {TRIES} times");
        assert_eq!(hooks.slept.iter().sum::<u32>(), 5000, "the whole wait is 5 s, as the host's and the renderer's");
        assert!(hooks.recovered.is_empty());
        assert_eq!(hooks.gave_up, vec![1_048_592], "the host's out-of-memory end, once, with the size asked for");
    }

    #[test]
    fn the_last_try_still_counts() {
        // (commit back on the 100th try again: it comes through, with no notice)
        let (given, tries, hooks) = run(TRIES - 1, 64);
        assert!(given);
        assert_eq!(tries, TRIES);
        assert_eq!(hooks.recovered, vec![(64, TRIES * TRY_MS)]);
        assert!(hooks.gave_up.is_empty());
    }
}
