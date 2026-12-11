//! The SDK's maths exports, attached by symbol. Each call either writes its ABI result or leaves the context alone.
#![allow(unsafe_code)]

use host_sys::ctx::Ctx;
use native_hook::{
    Mode,
    stats::{Lines, Local, Totals},
};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, Once, OnceLock};

macro_rules! exports {
    ($($name:ident),+ $(,)?) => {
        const EXPORTS: &[&str] = &[$(stringify!($name)),+];
        const ACTIVE: &[&AtomicU8] = &[$({
            #[unsafe(export_name = concat!("game_libm_active_", stringify!($name)))]
            static BYTE: AtomicU8 = AtomicU8::new(0);
            &BYTE
        }),+];
    };
}

// The order in maths.h is also the bit order of HOS_NATIVE_LIBM_MASK.
exports!(
    powf, expf, exp2f, sinf, cosf, sincosf, acos, acosf, atan2f, logf, log2f, log10f, atanf, tanf, asinf, fmodf, round
);
const ALL_EXPORTS: i32 = (1 << EXPORTS.len()) - 1;
const SINCOS: usize = 5;
const ACOS: usize = 6;
const ROUND: usize = 16;
// maths.h's LibmResult values, in order.
const COUNTS: [&str; 15] = [
    "answered",
    "cpu",
    "fpcr",
    "trivial",
    "nan-input",
    "subnormal-input",
    "nan-output",
    "tiny-output",
    "off",
    "guest-range",
    "overlap",
    "lift-unavailable",
    "compared",
    "mismatch",
    "image",
];
const OFF: usize = 8;
const LIFT_UNAVAILABLE: usize = 11;
const COMPARED: usize = 12;
const MISMATCH: usize = 13;
static REPORTED: [AtomicBool; EXPORTS.len()] = [const { AtomicBool::new(false) }; EXPORTS.len()];
static STATS: Totals<{ EXPORTS.len() }, { COUNTS.len() }> = Totals::new();
static SETTINGS: OnceLock<(Mode, bool)> = OnceLock::new();
static NORMAL_MASK: OnceLock<i32> = OnceLock::new();

struct ThreadCounts(Local<{ EXPORTS.len() }, { COUNTS.len() }>);

impl Drop for ThreadCounts {
    fn drop(&mut self) {
        self.0.flush(&STATS);
    }
}

thread_local! {
    static LOCAL: RefCell<ThreadCounts> = const { RefCell::new(ThreadCounts(Local::new())) };
}

fn settings() -> (Mode, bool) {
    *SETTINGS.get_or_init(|| {
        let mode = native_hook::read_mode("HOS_NATIVE_LIBM");
        (mode, mode == Mode::Check || native_hook::switch_on("HOS_NATIVE_LIBM_LOG"))
    })
}

/// Enable the selected entry hooks before the first guest instruction. Off leaves their enable bytes zero.
pub fn install() {
    static INSTALLED: Once = Once::new();
    INSTALLED.call_once(|| {
        let (mode, count) = settings();
        if mode == Mode::Off {
            return;
        }
        let (base, end) = host_sys::mem::window();
        let (first, last) = host_sys::info::image_span();
        // SAFETY: the host's spans are fixed for the run. Install before any guest instruction.
        unsafe {
            ls_libm_set_memory(base, end, first, last);
            ls_libm_set_path(i32::from(count), ls_libm_cpu_supported());
        }
        let configured = host_sys::paths::switch("HOS_NATIVE_LIBM_MASK");
        let normal = configured.as_deref().and_then(|s| s.trim().parse().ok());
        NORMAL_MASK.get_or_init(|| normal.filter(|mask| (0..=ALL_EXPORTS).contains(mask)).unwrap_or(ALL_EXPORTS));
        ls_libm_refresh_mask();
    });
}

/// The host's A/B thread calls this after publishing a new side. Each lifted entry
/// loads only its own byte. Either implementation can run independently on a flip.
#[unsafe(no_mangle)]
extern "C" fn ls_libm_refresh_mask() {
    if let Some(&normal) = NORMAL_MASK.get() {
        let value = host_sys::paths::ab_value(c"HOS_NATIVE_LIBM_MASK", normal);
        let mask = if (0..=ALL_EXPORTS).contains(&value) { value } else { normal };
        for (id, byte) in ACTIVE.iter().enumerate() {
            byte.store(u8::from(mask & (1 << id) != 0), Relaxed);
        }
    }
}

// A lifted back edge can poll and resume this guest thread on another host thread.
static CHECKING: Mutex<Vec<usize>> = Mutex::new(Vec::new());

struct Comparison(usize);

impl Comparison {
    fn enter(c: *mut Ctx) -> Option<Self> {
        let key = c as usize;
        let mut active = CHECKING.lock().unwrap_or_else(|e| e.into_inner());
        if active.contains(&key) {
            return None;
        }
        active.push(key);
        Some(Self(key))
    }
}

impl Drop for Comparison {
    fn drop(&mut self) {
        CHECKING.lock().unwrap_or_else(|e| e.into_inner()).retain(|&key| key != self.0);
    }
}

unsafe extern "C" {
    fn ls_libm_cpu_supported() -> i32;
    fn ls_libm_set_path(diagnostics: i32, supported: i32);
    fn ls_libm_set_memory(base: usize, end: u64, image_base: u64, image_end: u64);
    fn ls_libm_prepare(id: u32, c: *const Ctx, out: *mut Output) -> i32;
    fn ls_libm_store(id: u32, c: *mut Ctx, out: *const Output);
    fn ls_libm_residue_matches(id: u32, out: *const Output) -> i32;
}

#[repr(C)]
#[derive(Default)]
struct Output {
    values: [u64; 2],
    addresses: [u64; 2],
    words: [*const u32; 2],
    stack: *mut u8,
    residue: [u64; 3],
}

impl Output {
    unsafe fn read(&self, id: usize, c: *const Ctx) -> [u64; 2] {
        match id {
            SINCOS => {
                // SAFETY: the C candidate checked both ranges. The host window has stayed fixed across the lift.
                self.words.map(|word| u64::from(unsafe { word.read_unaligned() }))
            }
            // SAFETY: D0 or S0 is the live ABI return value.
            ACOS | ROUND => [unsafe { (*c).vreg[0][0] }, 0],
            _ => [unsafe { (*c).vreg[0][0] } & u64::from(u32::MAX), 0],
        }
    }
}

// Only the C diagnostic arm calls this with a live guest context and the resolved entry.
#[unsafe(no_mangle)]
unsafe extern "C" fn ls_libm_diagnostics(c: *mut Ctx, entry: u64, export: u32) -> i32 {
    let id = export as usize;
    if id >= EXPORTS.len() || c.is_null() {
        return 0;
    }
    let (mode, count) = settings();
    // SAFETY: the caller supplies a live, exclusive guest context.
    unsafe { dispatch(c, entry, id, mode, count) }
}

unsafe fn dispatch(c: *mut Ctx, entry: u64, id: usize, mode: Mode, count: bool) -> i32 {
    let record = |reason, compared| {
        if count {
            let due = LOCAL.with_borrow_mut(|local| {
                let t = &mut local.0;
                t.count(id, reason, 1);
                if compared {
                    t.count(id, COMPARED, 1);
                }
                if t.call_done() {
                    t.flush(&STATS);
                    return STATS.log_due();
                }
                false
            });
            if due {
                log_totals();
            }
        }
    };
    if mode == Mode::Off {
        record(OFF, false);
        return 0;
    }
    let _comparison = if mode == Mode::Check {
        let Some(guard) = Comparison::enter(c) else { return 0 };
        Some(guard)
    } else {
        None
    };
    // SAFETY: read only the call arguments and FPCR, no reference lives across run_on.
    let (fpcr, a, b) = unsafe { ((*c).fpcr, (*c).vreg[0][0], (*c).vreg[1][0]) };
    let mut output = Output::default();
    // SAFETY: valid export index and live guest context. C checks the CPU and resolves any guest outputs.
    let why = unsafe { ls_libm_prepare(id as u32, c, &raw mut output) };
    if why != 0 {
        record(why as usize, false);
        return 0;
    }
    let values = output.values;
    if mode == Mode::Check {
        // SAFETY: the entry was resolved by the lift and c is this invocation's guest context.
        let ran = unsafe { host_sys::call::run_on(c, entry) };
        if !ran {
            record(LIFT_UNAVAILABLE, false);
            return 0;
        }
        // SAFETY: the lifted result is live. Native outputs stayed in local storage.
        let got = unsafe { output.read(id, c) };
        // SAFETY: C checked the residue span before the lift ran and kept its expected bytes in output.
        let residue_mismatch = unsafe { ls_libm_residue_matches(id as u32, &raw const output) } == 0;
        if got != values || residue_mismatch {
            // (in the thread's table with this call's comparison, so a flushed total never has more mismatches than
            // comparisons)
            if count {
                LOCAL.with_borrow_mut(|local| local.0.count(id, MISMATCH, 1));
            }
            if !REPORTED[id].swap(true, Relaxed) {
                let (input, native, lifted) = match id {
                    ACOS | ROUND => (format!("{a:016x}"), format!("{:016x}", values[0]), format!("{:016x}", got[0])),
                    SINCOS => (
                        format!("{:08x}", a as u32),
                        format!("{:08x} {:08x}", values[0], values[1]),
                        format!("{:08x} {:08x}", got[0], got[1]),
                    ),
                    _ => {
                        let input = if matches!(id, 0 | 8 | 15) {
                            format!("{:08x} {:08x}", a as u32, b as u32)
                        } else {
                            format!("{:08x}", a as u32)
                        };
                        (input, format!("{:08x}", values[0]), format!("{:08x}", got[0]))
                    }
                };
                host_sys::log::warn(&format!(
                    "libm: {} mismatch fpcr={fpcr:#x} input={input} native={native} lifted={lifted}{}",
                    EXPORTS[id],
                    if residue_mismatch { " stack residue differs" } else { "" }
                ));
            }
        }
    } else {
        // SAFETY: the output was resolved for this call.
        unsafe { ls_libm_store(id as u32, c, &raw const output) };
    }
    record(0, mode == Mode::Check);
    1
}

/// Per-export shutdown counts. A comparison counts as an answer, with the lifted result kept.
pub fn end() {
    LOCAL.with_borrow_mut(|local| local.0.flush(&STATS));
    if settings().1 {
        log_totals();
    }
}

fn log_totals() {
    let mut lines = Lines::new("libm".into());
    for (id, name) in EXPORTS.iter().enumerate() {
        let counts = COUNTS
            .iter()
            .enumerate()
            .filter_map(|(i, label)| {
                let n = STATS.get(id, i);
                (n != 0).then(|| format!("{label} {n}"))
            })
            .collect::<Vec<_>>();
        if !counts.is_empty() {
            lines.push(&format!(" {name}: {}", counts.join(", ")));
        }
    }
    lines.end("");
}

#[cfg(test)]
mod tests;
