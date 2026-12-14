//! CPU event signals on the submitting thread. The caller holds ev_cpu_mu
//! throughout. The threaded path captures at the signal's job instead.

use super::CpuSignal as Signal;
use std::collections::HashMap;

#[derive(Default)]
struct Signals {
    pending: Vec<Signal>,
    captures: HashMap<u64, u64>,
}

impl Signals {
    // The host resolves ADD before delivery. Only the last of adjacent
    // absolute stores can be observed when the replay drains this list.
    fn stage(&mut self, gpu: u64, value: u32) -> bool {
        if self.captures.try_reserve(1).is_err() {
            return false;
        }
        if let Some(last) = self.pending.last_mut().filter(|last| last.gpu == gpu) {
            last.value = value;
        } else {
            if self.pending.try_reserve(1).is_err() {
                return false;
            }
            self.pending.push(Signal { gpu, value, reserved: 0 });
        }
        true
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_signals_create() -> Box<Signals> {
    Box::default()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_signals_destroy(_signals: Box<Signals>) {}

/// # Safety
/// The renderer lends its live, exclusive owner until return. The callback
/// only reads the atomic capture count. It cannot unwind or reenter replay.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_signals_enqueue(
    signals: *mut Signals,
    gpu: u64,
    value: u32,
    capture_epoch: extern "C" fn() -> u64,
) -> i32 {
    // SAFETY: ev_cpu_mu protects this owner. End the borrow before the
    // acquire load, which must follow staging even for a repeated value.
    if !unsafe { (*signals).stage(gpu, value) } {
        return 0;
    }
    let epoch = capture_epoch();
    // SAFETY: the owner stayed locked. Stage reserved the map slot.
    unsafe { (*signals).captures.insert(gpu, epoch) };
    1
}

// The slice belongs to the owner until its next mutation. The renderer
// applies it under the same lock, then acknowledges only a complete drain.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_signals_pending(signals: &Signals, count: &mut usize) -> *const Signal {
    *count = signals.pending.len();
    if signals.pending.is_empty() { std::ptr::null() } else { signals.pending.as_ptr() }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_signals_ack(signals: &mut Signals) {
    signals.pending.clear();
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_signals_uncaptured(signals: &Signals, gpu: u64, begun: u64) -> i32 {
    i32::from(signals.captures.get(&gpu).is_some_and(|&latest| latest >= begun))
}

#[test]
#[allow(unsafe_code)]
fn signals_sample_every_epoch_and_retry_the_same_pending_batch() {
    use std::sync::atomic::{AtomicU64, Ordering};
    static EPOCH: AtomicU64 = AtomicU64::new(0);
    extern "C" fn epoch() -> u64 {
        EPOCH.fetch_add(1, Ordering::Relaxed)
    }
    let mut signals = hos_nvn_signals_create();
    let a = 0x100;
    let b = a + (1 << 32);
    let mut n = 0;
    assert!(hos_nvn_signals_pending(&signals, &mut n).is_null());
    assert_eq!(hos_nvn_signals_uncaptured(&signals, a, 0), 0);
    for (gpu, value) in [(a, 7), (a, 8), (b, u32::MAX), (b, 0), (a, 9)] {
        // SAFETY: this test owns the state and epoch only reads and increments a counter.
        assert_eq!(unsafe { hos_nvn_signals_enqueue(&mut *signals, gpu, value, epoch) }, 1);
    }
    let batch = hos_nvn_signals_pending(&signals, &mut n);
    assert_eq!(n, 3);
    assert_eq!(hos_nvn_signals_pending(&signals, &mut n), batch);
    assert_eq!(signals.pending[0], Signal { gpu: a, value: 8, reserved: 0 });
    assert_eq!(signals.pending[1], Signal { gpu: b, value: 0, reserved: 0 });
    assert_eq!(signals.pending[2], Signal { gpu: a, value: 9, reserved: 0 });
    hos_nvn_signals_ack(&mut signals);
    assert!(hos_nvn_signals_pending(&signals, &mut n).is_null());
    assert_eq!(n, 0);
    assert_eq!(hos_nvn_signals_uncaptured(&signals, a, 4), 1);
    assert_eq!(hos_nvn_signals_uncaptured(&signals, b, 4), 0);
    assert_eq!(hos_nvn_signals_uncaptured(&signals, b, 3), 1);
    hos_nvn_signals_destroy(signals);
}
