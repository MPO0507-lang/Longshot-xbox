//! Per-queue fences on the submitting thread. The renderer holds sync_order_mu
//! for each call. This allocation is independent of the replay_mu lifecycle.

use std::collections::{HashMap, VecDeque};

const WINDOW: usize = 8192;

#[derive(Default)]
struct Fences {
    // The last submission survives eviction from the reverse index.
    latest: HashMap<u64, u64>,
    // The largest WINDOW distinct values, in numeric order. Presents and
    // unnamed queues leave holes in the timeline.
    owners: VecDeque<(u64, u64)>,
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_fence_create() -> Option<Box<Fences>> {
    let mut fences = Box::<Fences>::default();
    // Inserting before eviction also covers a wrapped or repeated value.
    fences.owners.try_reserve(WINDOW + 1).ok()?;
    Some(fences)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_fence_destroy(_fences: Box<Fences>) {}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_fence_submit(fences: &mut Fences, queue: u64, value: u64) -> i32 {
    if queue == 0 {
        return 1;
    }
    if let Some(last) = fences.latest.get_mut(&queue) {
        *last = value;
    } else {
        // A failed reserve leaves both directions unchanged.
        if fences.latest.try_reserve(1).is_err() {
            return 0;
        }
        fences.latest.insert(queue, value);
    }

    let owners = &mut fences.owners;
    if owners.back().is_none_or(|entry| entry.0 < value) {
        owners.push_back((value, queue));
    } else {
        match owners.binary_search_by_key(&value, |entry| entry.0) {
            Ok(i) => owners[i].1 = queue,
            Err(i) => owners.insert(i, (value, queue)),
        }
    }
    if owners.len() > WINDOW {
        owners.pop_front();
    }
    1
}

// A wrapped submission value can be zero. Leave the caller's word alone
// on a miss so it can obtain the global fence only when needed.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_fence_lookup(fences: &Fences, key: u64, by_queue: u32, out: &mut u64) -> i32 {
    let found = match by_queue {
        1 => fences.latest.get(&key).copied(),
        0 => fences.owners.binary_search_by_key(&key, |entry| entry.0).ok().map(|i| fences.owners[i].1),
        _ => None,
    };
    if let Some(value) = found {
        *out = value;
        return 1;
    }
    0
}

#[test]
fn queue_fences_keep_the_forward_mapping_and_reuse_both_allocations() {
    let mut fences = hos_nvn_fence_create().unwrap();
    let a = 7;
    let b = a + (1 << 32);
    let mut out = 88;
    assert_eq!(hos_nvn_fence_submit(&mut fences, 0, 77), 1);
    assert_eq!(hos_nvn_fence_lookup(&fences, 77, 0, &mut out), 0);
    assert_eq!(out, 88);
    assert_eq!(hos_nvn_fence_submit(&mut fences, a, 0), 1);
    assert_eq!(hos_nvn_fence_lookup(&fences, a, 1, &mut out), 1);
    assert_eq!(out, 0);
    assert_eq!(hos_nvn_fence_submit(&mut fences, b, 0), 1);
    assert_eq!(hos_nvn_fence_lookup(&fences, 0, 0, &mut out), 1);
    assert_eq!(out, b);
    let capacity = (fences.latest.capacity(), fences.owners.capacity());
    for i in 1..=3 * WINDOW as u64 {
        let value = i * 3;
        assert_eq!(hos_nvn_fence_submit(&mut fences, b, value), 1);
        assert_eq!(hos_nvn_fence_lookup(&fences, value, 0, &mut out), 1);
        assert_eq!(out, b);
        assert_eq!(hos_nvn_fence_lookup(&fences, value - 1, 0, &mut out), 0);
        assert_eq!(capacity, (fences.latest.capacity(), fences.owners.capacity()));
    }
    assert_eq!(hos_nvn_fence_lookup(&fences, 0, 0, &mut out), 0);
    assert_eq!(hos_nvn_fence_lookup(&fences, a, 1, &mut out), 1);
    assert_eq!(out, 0);
    assert_eq!(hos_nvn_fence_submit(&mut fences, a, u64::MAX), 1);
    assert_eq!(hos_nvn_fence_submit(&mut fences, b, 1), 1);
    assert_eq!(hos_nvn_fence_lookup(&fences, 1, 0, &mut out), 0);
    assert_eq!(hos_nvn_fence_lookup(&fences, b, 1, &mut out), 1);
    assert_eq!(out, 1);
    assert_eq!(hos_nvn_fence_lookup(&fences, u64::MAX, 0, &mut out), 1);
    assert_eq!(out, a);
    hos_nvn_fence_destroy(fences);
}
