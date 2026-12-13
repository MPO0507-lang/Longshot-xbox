//! Host-owned recording blocks. The allocator and its retry policy stay on the
//! host. Only idle blocks reside here, linked through their first pointer word.

use core::mem::MaybeUninit;
use core::ptr::{self, NonNull};
use std::sync::Mutex;

const MIN: u32 = 6;
const MAX: u32 = 26;
const KEEP: usize = 64 << 20;
const RESERVE: usize = 24;
const INITIAL: usize = 64 << 10;

struct Bin {
    head: Option<NonNull<u8>>,
    bytes: usize,
}

// SAFETY: returning a block transfers exclusive ownership to the bin. The pool
// mutex guards every link and a block can be taken by any recording thread.
#[allow(unsafe_code)]
unsafe impl Send for Bin {}

static POOL: Mutex<[Bin; MAX as usize + 1]> = Mutex::new([const { Bin { head: None, bytes: 0 } }; MAX as usize + 1]);

// Zero signals an impossible allocation. Segment differences must fit ptrdiff_t.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_segment_capacity(used: usize, need: usize) -> usize {
    used.checked_add(need)
        .and_then(|n| n.checked_add(RESERVE))
        .and_then(|n| n.max(INITIAL).checked_next_power_of_two())
        .filter(|&n| n <= isize::MAX as usize)
        .unwrap_or(0)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_pool_class(size: usize) -> u32 {
    (usize::BITS - size.saturating_sub(1).leading_zeros()).clamp(MIN, MAX + 1)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_pool_take(size: usize, out: &mut MaybeUninit<u32>) -> *mut u8 {
    let class = hos_nvn_pool_class(size);
    out.write(class);
    if class > MAX {
        return ptr::null_mut();
    }
    let mut bins = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let bin = &mut bins[class as usize];
    let Some(block) = bin.head else { return ptr::null_mut() };
    // SAFETY: put initialized this link in an aligned block. Its lifetime in the
    // bin ends when we detach it. The caller resumes exclusive ownership.
    bin.head = unsafe { block.cast::<Option<NonNull<u8>>>().read() };
    bin.bytes -= 1 << class;
    block.as_ptr()
}

/// # Safety
/// The caller exclusively owns a retired, pointer-aligned heap block of this
/// class. A return of one transfers ownership. On zero the caller must free it.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_pool_put(block: NonNull<u8>, class: u32) -> i32 {
    if !(MIN..=MAX).contains(&class) {
        return 0;
    }
    let mut bins = POOL.lock().unwrap_or_else(|e| e.into_inner());
    let bin = &mut bins[class as usize];
    let size = 1 << class;
    if bin.bytes + size > KEEP {
        return 0;
    }
    // SAFETY: even the smallest class fits the link. All old readers have retired.
    unsafe { block.cast::<Option<NonNull<u8>>>().write(bin.head) };
    bin.head = Some(block);
    bin.bytes += size;
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growth_retains_the_reserve_and_rejects_overflow() {
        assert_eq!(hos_nvn_segment_capacity(0, 0), INITIAL);
        assert_eq!(hos_nvn_segment_capacity(INITIAL - RESERVE, 0), INITIAL);
        assert_eq!(hos_nvn_segment_capacity(INITIAL - RESERVE, 1), INITIAL * 2);
        assert_eq!(hos_nvn_segment_capacity(1, usize::MAX), 0);
        assert_eq!(hos_nvn_segment_capacity(0, usize::MAX - 1), 0);
        assert_eq!(hos_nvn_segment_capacity(0, isize::MAX as usize), 0);
    }

    #[test]
    #[allow(unsafe_code)]
    fn retired_blocks_can_be_reused_on_another_thread_in_reverse_order() {
        for id in [1_u64, 2] {
            let block = NonNull::from(Box::leak(Box::new([id; 8])));
            // SAFETY: each 64-byte block is aligned, exclusively owned and retired here.
            assert_eq!(unsafe { hos_nvn_pool_put(block.cast(), MIN) }, 1);
        }
        std::thread::spawn(|| {
            let mut class = MaybeUninit::uninit();
            for id in [2, 1] {
                let block = hos_nvn_pool_take(64, &mut class);
                assert!(!block.is_null());
                // SAFETY: this test is the only pool user in the unit test process.
                // Each detached block came from a Box above. The first word was the link.
                let block = unsafe { Box::from_raw(block.cast::<[u64; 8]>()) };
                assert_eq!(block[1], id);
            }
            assert!(hos_nvn_pool_take(64, &mut class).is_null());
        })
        .join()
        .unwrap();
    }
}
