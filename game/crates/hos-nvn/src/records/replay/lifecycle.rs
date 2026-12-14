//! Queue switches, pending uniform bytes and recent program releases.
//! All borrows are exclusive to replay_mu. The renderer owns the box and
//! retains program snapshots and GPU resources on its side of the ABI.

use std::collections::{HashSet, VecDeque};

mod uniform;

const RELEASES: usize = 4096;
const STAGES: usize = 8;

#[derive(Default)]
struct Lifecycle {
    generation: u64,
    order: VecDeque<u64>,
    released: HashSet<u64>,
    uniforms: uniform::History,
}

// Choose the fallback before the first write if reservation fails. One extra
// set entry lets us recognize duplicates before evicting the oldest serial.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_lifecycle_create() -> Option<Box<Lifecycle>> {
    let mut state = Box::<Lifecycle>::default();
    state.order.try_reserve(RELEASES).ok()?;
    state.released.try_reserve(RELEASES + 1).ok()?;
    Some(state)
}

// Exactly once on normal renderer teardown, after the last replay borrow.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_lifecycle_destroy(_state: Box<Lifecycle>) {}

// The renderer calls this only for an actual switch. These five disjoint
// fields are exclusively borrowed until the function returns.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_lifecycle_select(
    state: &mut Lifecycle,
    bind: &mut u64,
    targets: &mut u64,
    textures: &mut [u64; STAGES],
    storage: &mut [u64; STAGES],
    uniforms: &mut [u64; STAGES],
) {
    state.generation = state.generation.wrapping_add(1 << 32);
    *bind = state.generation;
    *targets = state.generation;
    textures.fill(state.generation);
    storage.fill(state.generation);
    uniforms.fill(state.generation);
}

// Called after the renderer has retained a snapshot for a still-bound
// program, even on a duplicate release. Releasing it again does not renew
// its place. Eviction never retires a snapshot still held by a queue.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_lifecycle_release(state: &mut Lifecycle, serial: u64) {
    if serial == 0 || !state.released.insert(serial) {
        return;
    }
    if state.order.len() == RELEASES
        && let Some(oldest) = state.order.pop_front()
    {
        state.released.remove(&oldest);
    }
    state.order.push_back(serial);
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_lifecycle_contains(state: &Lifecycle, serial: u64) -> i32 {
    i32::from(state.released.contains(&serial))
}

#[test]
fn repeated_release_keeps_its_position_and_only_the_latest_window_survives() {
    let mut state = hos_nvn_lifecycle_create().unwrap();
    hos_nvn_lifecycle_release(&mut state, 0);
    assert_eq!(hos_nvn_lifecycle_contains(&state, 0), 0);
    // Colliding low words still identify separate programs.
    let key = |n: u64| (n << 32) | 7;
    for n in 0..(RELEASES as u64 * 3) {
        let first = n.saturating_sub(RELEASES as u64);
        if n != 0 {
            hos_nvn_lifecycle_release(&mut state, key(first));
        }
        hos_nvn_lifecycle_release(&mut state, key(n));
        assert_eq!(hos_nvn_lifecycle_contains(&state, key(n)), 1);
        if n >= RELEASES as u64 {
            assert_eq!(hos_nvn_lifecycle_contains(&state, key(first)), 0);
            assert_eq!(hos_nvn_lifecycle_contains(&state, key(first + 1)), 1);
        }
    }
    assert_eq!(state.order.len(), RELEASES);
    assert_eq!(state.released.len(), RELEASES);
    hos_nvn_lifecycle_destroy(state);
}

#[test]
fn switches_reseed_every_stage_and_leave_release_history_alone() {
    let mut state = hos_nvn_lifecycle_create().unwrap();
    hos_nvn_lifecycle_release(&mut state, u64::MAX);
    state.generation = u64::MAX << 32;
    let (mut bind, mut targets) = (4, 5);
    let (mut tex, mut ssbo, mut ubo) = ([1; STAGES], [2; STAGES], [3; STAGES]);
    for expected in [0_u64, 1 << 32, 2 << 32] {
        hos_nvn_lifecycle_select(&mut state, &mut bind, &mut targets, &mut tex, &mut ssbo, &mut ubo);
        assert_eq!((bind, targets), (expected, expected));
        assert_eq!([tex, ssbo, ubo], [[expected; STAGES]; 3]);
        assert_eq!(hos_nvn_lifecycle_contains(&state, u64::MAX), 1);
    }
    let fresh = hos_nvn_lifecycle_create().unwrap();
    assert_eq!(hos_nvn_lifecycle_contains(&fresh, u64::MAX), 0);
    hos_nvn_lifecycle_destroy(fresh);
    hos_nvn_lifecycle_destroy(state);
}
