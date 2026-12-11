use super::*;

type Entry = unsafe extern "C" fn(*mut Ctx, u64) -> i32;

macro_rules! entries {
    ($($name:ident),+ $(,)?) => {
        unsafe extern "C" {
            $(fn $name(c: *mut Ctx, entry: u64) -> i32;)+
        }
        const ENTRIES: [Entry; EXPORTS.len()] = [$($name),+];
    };
}

entries!(
    entry_sym_powf,
    entry_sym_expf,
    entry_sym_exp2f,
    entry_sym_sinf,
    entry_sym_cosf,
    entry_sym_sincosf,
    entry_sym_acos,
    entry_sym_acosf,
    entry_sym_atan2f,
    entry_sym_logf,
    entry_sym_log2f,
    entry_sym_log10f,
    entry_sym_atanf,
    entry_sym_tanf,
    entry_sym_asinf,
    entry_sym_fmodf,
    entry_sym_round,
);

fn set_direct() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe { ls_libm_set_path(0, ls_libm_cpu_supported()) });
}

fn cpu_can_answer() -> bool {
    set_direct();
    let mut c = Ctx::zeroed();
    // A baseline CPU must decline even exp(0), before entering any vendored function.
    let answered = unsafe { entry_sym_expf(&raw mut c, 0) };
    if answered == 0 {
        eprintln!("skipping v3 numerical cases on this CPU; native calls decline");
    }
    assert_eq!(c.vreg[0], if answered == 0 { [0, 0] } else { [u64::from(1.0f32.to_bits()), 0] });
    answered == 1
}

// The C adapter sees the same contiguous window and end check as on the real host.
// Pair tests each publish their stand-in's window and hold this guard while calling C.
fn pair_memory(base: u64, len: usize, image: (u64, u64)) -> std::sync::MutexGuard<'static, ()> {
    static PAIR: Mutex<()> = Mutex::new(());
    let guard = PAIR.lock().unwrap();
    host_sys::fake::reset();
    // Give calls an aligned stack below the output buffers.
    let first = base - 128;
    host_sys::fake::map(first, len + 128);
    let host = host_sys::mem::range(base, len as u64).unwrap().as_ptr() as usize;
    unsafe { ls_libm_set_memory(host.wrapping_sub(base as usize), base + len as u64, image.0, image.1) };
    guard
}

/// This thread's counts flushed into the totals.
fn flushed() {
    LOCAL.with_borrow_mut(|local| local.0.flush(&STATS));
}

#[test]
fn check_reads_the_declared_result_and_keeps_the_lifted_answer() {
    if !cpu_can_answer() {
        return;
    }
    const ENTRY: u64 = 0x8100_0000;
    host_sys::fake::reset();
    host_sys::fake::add_function(ENTRY, |_| host_sys::call::CallResult { x0: 123, s0: 0.0, s1: 9.0 });
    let mut c = Ctx::zeroed();
    c.fpsr = 0x0800_0003;
    // exp(0) = 1. Plant zero in the lifted stand-in.
    flushed();
    let old = STATS.get(1, MISMATCH);
    assert_eq!(unsafe { dispatch(&raw mut c, ENTRY, 1, Mode::Check, true) }, 1);
    flushed();
    assert_eq!(STATS.get(1, MISMATCH), old + 1);
    assert_eq!(c.vreg[0][0], 0);
    let logs = host_sys::fake::log_lines();
    assert!(
        logs.iter().any(|(_, l)| l.contains("expf mismatch fpcr=0x0 input=00000000 native=3f800000 lifted=00000000"))
    );
    assert_eq!(unsafe { dispatch(&raw mut c, ENTRY, 1, Mode::Check, true) }, 1);
    assert_eq!(host_sys::fake::log_lines(), logs);
    assert_eq!(c.x[0], 123);
    assert_eq!(c.fpsr, 0x0800_0003);
}

#[test]
fn sincos_checks_only_the_two_guest_words() {
    if !cpu_can_answer() {
        return;
    }
    const A: u64 = (1 << 39) - 64;
    const B: u64 = (1 << 39) - 4;
    const ENTRY: u64 = 0x8100_0200;
    let _memory = pair_memory(A, 64, (0, 0));
    host_sys::fake::write(A, &[0xa5; 64]);
    let mut c = Ctx::zeroed();
    c.x[0] = A + 1;
    c.x[1] = B;
    c.x[31] = A;
    c.fpsr = 1 << 27;
    c.vreg[0][1] = u64::MAX;
    assert_eq!(unsafe { entry_sym_sincosf(&raw mut c, ENTRY) }, 1);
    assert_eq!(c.vreg[0], [0, u64::MAX]);
    assert_eq!(c.fpsr, 1 << 27);
    assert_eq!(host_sys::fake::read(A + 1, 4), 0u32.to_le_bytes());
    assert_eq!(host_sys::fake::read(B, 4), 1.0f32.to_le_bytes());
    assert_eq!(host_sys::fake::read(A, 1), [0xa5]);
    assert_eq!(host_sys::fake::read(A + 5, 55), [0xa5; 55]);
    // Both words lie on one page, which takes one mark.
    assert_eq!(host_sys::fake::marks(), [(A + 1, 4)]);
    host_sys::fake::add_function(ENTRY, |args| {
        host_sys::fake::write_u32(args[0], 0);
        host_sys::fake::write_u32(args[1], 1.0f32.to_bits());
        host_sys::call::CallResult { x0: 42, s0: 9.0, s1: 3.0 }
    });
    flushed();
    let old = STATS.get(SINCOS, MISMATCH);
    assert_eq!(unsafe { dispatch(&raw mut c, ENTRY, SINCOS, Mode::Check, true) }, 1);
    flushed();
    assert_eq!(STATS.get(SINCOS, MISMATCH), old);
    assert_eq!(c.vreg[0][0], u64::from(9.0f32.to_bits()));
    assert_eq!(c.fpsr, 1 << 27);
    // A fault only in the second store must count and the lifted bytes must survive.
    host_sys::fake::add_function(ENTRY, |args| {
        assert_eq!(host_sys::fake::read(args[0], 4), [0xa5; 4]);
        assert_eq!(host_sys::fake::read(args[1], 4), [0x5a; 4]);
        host_sys::fake::write_u32(args[0], 0);
        host_sys::fake::write_u32(args[1], 0);
        host_sys::call::CallResult::default()
    });
    c.x[0] = A + 1;
    c.x[1] = B;
    c.vreg[0] = [0, 0];
    host_sys::fake::write(A + 1, &[0xa5; 4]);
    host_sys::fake::write(B, &[0x5a; 4]);
    assert_eq!(unsafe { dispatch(&raw mut c, ENTRY, SINCOS, Mode::Check, true) }, 1);
    flushed();
    assert_eq!(STATS.get(SINCOS, MISMATCH), old + 1);
    assert_eq!(host_sys::fake::read(B, 4), [0; 4]);
    assert!(host_sys::fake::log_lines().iter().any(|(_, l)| {
        l.contains("sincosf mismatch fpcr=0x0 input=00000000 native=00000000 3f800000 lifted=00000000 00000000")
    }));
}

#[test]
fn sincos_marks_every_page_it_wrote() {
    if !cpu_can_answer() {
        return;
    }
    const PAGE: u64 = (1 << 39) - 4096;
    for (a, b, second) in [
        (PAGE - 16, PAGE - 4, None),
        (PAGE - 4, PAGE - 16, None),
        (PAGE - 8, PAGE + 4, Some((PAGE + 4, 4))),
        (PAGE + 4, PAGE - 8, Some((PAGE - 8, 4))),
        (PAGE - 12, PAGE - 2, Some((PAGE - 2, 4))),
        (PAGE - 2, PAGE + 8, Some((PAGE + 8, 4))),
    ] {
        let _memory = pair_memory(PAGE - 16, 32, (0, 0));
        let mut c = Ctx::zeroed();
        c.x[0] = a;
        c.x[1] = b;
        c.x[31] = PAGE - 16;
        assert_eq!(unsafe { entry_sym_sincosf(&raw mut c, 0) }, 1);
        assert_eq!(host_sys::fake::read(a, 4), 0u32.to_le_bytes());
        assert_eq!(host_sys::fake::read(b, 4), 1.0f32.to_le_bytes());
        let marks: Vec<(u64, u64)> = [(a, 4)].into_iter().chain(second).collect();
        assert_eq!(host_sys::fake::marks(), marks);
    }
}

#[test]
fn sincos_uses_the_hosts_gpu_page_bitmap() {
    if !cpu_can_answer() {
        return;
    }
    unsafe extern "C" {
        static mut a64_dirty_at: *mut u8;
        static mut a64_gpu_pages_at: *mut u8;
    }
    const PAGE: u64 = 4096;
    let _memory = pair_memory(PAGE - 16, PAGE as usize + 32, (0, 0));
    let mut c = Ctx::zeroed();
    c.x[31] = PAGE - 16;
    c.x[0] = PAGE - 2;
    c.x[1] = 2 * PAGE + 4;
    let mut dirty = [0; 3];
    let mut gpu_pages = 0b101u8;
    let answered = unsafe {
        a64_dirty_at = dirty.as_mut_ptr();
        a64_gpu_pages_at = &raw mut gpu_pages;
        let answered = entry_sym_sincosf(&raw mut c, 0);
        a64_gpu_pages_at = std::ptr::null_mut();
        a64_dirty_at = std::ptr::null_mut();
        answered
    };
    assert_eq!(answered, 1);
    assert_eq!(dirty, [1, 0, 1]);
    assert!(host_sys::fake::marks().is_empty());
}

#[test]
fn declines_preserve_registers_and_guest_memory() {
    if !cpu_can_answer() {
        return;
    }
    const BASE: u64 = (1 << 39) - 16;
    let _memory = pair_memory(BASE, 16, (0, 0));
    host_sys::fake::write(BASE, &[0x5a; 16]);
    let mut c = Ctx::zeroed();
    c.vreg[0] = [0, u64::MAX];
    c.x[0] = BASE;
    let mut output = Output::default();
    for (b, reason) in [(BASE, 10), (BASE + 2, 10), ((1 << 39) - 1, 9), (1 << 39, 9), (u64::MAX, 9)] {
        c.x[1] = b;
        assert_eq!(unsafe { entry_sym_sincosf(&raw mut c, 0) }, 0);
        assert_eq!(unsafe { ls_libm_prepare(SINCOS as u32, &raw const c, &raw mut output) }, reason);
    }
    c.x[0] = u64::MAX;
    c.x[1] = BASE;
    assert_eq!(unsafe { entry_sym_sincosf(&raw mut c, 0) }, 0);
    c.fpcr = 1 << 25;
    assert_eq!(unsafe { entry_sym_expf(&raw mut c, 0) }, 0);
    assert_eq!(c.vreg[0], [0, u64::MAX]);
    assert_eq!(host_sys::fake::read(BASE, 16), [0x5a; 16]);
    assert!(host_sys::fake::marks().is_empty());
}

#[test]
fn nested_checks_follow_the_context() {
    let mut first = Ctx::zeroed();
    let mut second = Ctx::zeroed();
    let outer = Comparison::enter(&raw mut first).unwrap();
    assert!(Comparison::enter(&raw mut first).is_none());
    assert!(Comparison::enter(&raw mut second).is_some());
    drop(outer);
    assert!(Comparison::enter(&raw mut first).is_some());
}

#[test]
fn sincos_declines_if_either_word_meets_the_loaded_image() {
    if !cpu_can_answer() {
        return;
    }
    const BASE: u64 = 1 << 36;
    let _memory = pair_memory(BASE, 40, (BASE + 8, BASE + 24));
    let mut output = Output::default();
    for (a, b) in [(5, 32), (32, 23), (12, 32)] {
        host_sys::fake::write(BASE, &[0xa5; 40]);
        let mut c = Ctx::zeroed();
        c.x[0] = BASE + a;
        c.x[1] = BASE + b;
        assert_eq!(unsafe { entry_sym_sincosf(&raw mut c, 0) }, 0);
        assert_eq!(unsafe { ls_libm_prepare(SINCOS as u32, &raw const c, &raw mut output) }, 14);
        assert_eq!(host_sys::fake::read(BASE, 40), [0xa5; 40]);
        assert!(host_sys::fake::marks().is_empty());
    }
    let mut c = Ctx::zeroed();
    c.x[0] = BASE + 4;
    c.x[1] = BASE + 24;
    c.x[31] = BASE;
    assert_eq!(unsafe { entry_sym_sincosf(&raw mut c, 0) }, 1);
}

#[test]
fn declines_cover_both_operands_and_preserve_the_outputs() {
    if !cpu_can_answer() {
        return;
    }
    let nan = u64::from(f32::NAN.to_bits());
    let one = u64::from(1.0f32.to_bits());
    let minus = u64::from((-1.0f32).to_bits());
    let fz = 1 << 24;
    for (id, mode, a, b, why) in [
        (1, 1 << 22, 0, 0, 2),
        (7, 0, minus, 0, 3),
        (0, 0, nan, one, 4),
        (0, 0, one, nan, 4),
        (8, 0, one, nan, 4),
        (6, 0, f64::NAN.to_bits(), 0, 4),
        (8, 0, 0, one, 3),
        (15, 0, one, nan, 4),
        (15, 0, one, 0, 6),
        (16, 0, f64::NAN.to_bits(), 0, 4),
        (3, fz, 1, 0, 5),
        (8, fz, one, 1, 5),
        (9, 0, minus, 0, 6),
    ] {
        let mut c = Ctx::zeroed();
        c.fpcr = mode;
        c.fpsr = 0x91;
        c.vreg[0] = [a, u64::MAX];
        c.vreg[1] = [b, u64::MAX];
        let mut output = Output { values: [41, 42], ..Output::default() };
        assert_eq!(unsafe { ENTRIES[id](&raw mut c, 0) }, 0, "{}", EXPORTS[id]);
        assert_eq!(unsafe { ls_libm_prepare(id as u32, &raw const c, &raw mut output) }, why);
        assert_eq!(output.values, [41, 42]);
        assert_eq!(c.vreg[0], [a, u64::MAX]);
        assert_eq!(c.vreg[1], [b, u64::MAX]);
        assert_eq!(c.fpsr, 0x91);
    }
}

#[test]
fn answers_tiny_results_with_flush_to_zero() {
    if !cpu_can_answer() {
        return;
    }
    const SP: u64 = 1 << 36;
    let _memory = pair_memory(SP, 16, (0, 0));
    let mut c = Ctx::zeroed();
    c.fpcr = 1 << 24;
    c.x[31] = SP;
    c.x[0] = SP;
    c.x[1] = SP + 4;
    let tiny = f32::MIN_POSITIVE;
    for (id, a, b, expected) in [
        (0, 2.0f32, -126.0f32, tiny),
        (1, -100.0, 0.0, 0.0),
        (2, -126.0, 0.0, tiny),
        (3, -tiny, 0.0, -tiny),
        (8, tiny, 1.0, tiny),
        (12, -tiny, 0.0, -tiny),
        (13, -tiny, 0.0, -tiny),
        (14, -tiny, 0.0, -tiny),
        (15, -1.0, 1.0, -0.0),
    ] {
        c.vreg[0] = [u64::from(a.to_bits()), u64::MAX];
        c.vreg[1][0] = u64::from(b.to_bits());
        assert_eq!(unsafe { ENTRIES[id](&raw mut c, 0) }, 1, "{}", EXPORTS[id]);
        assert_eq!(c.vreg[0], [u64::from(expected.to_bits()), 0], "{}", EXPORTS[id]);
    }
    c.vreg[0] = [u64::from((-0.0f32).to_bits()), u64::MAX];
    assert_eq!(unsafe { entry_sym_sincosf(&raw mut c, 0) }, 1);
    assert_eq!(host_sys::fake::read(SP, 4), (-0.0f32).to_le_bytes());
    assert_eq!(host_sys::fake::read(SP + 4, 4), 1.0f32.to_le_bytes());
    c.vreg[0] = [(-0.25f64).to_bits(), u64::MAX];
    assert_eq!(unsafe { entry_sym_round(&raw mut c, 0) }, 1);
    assert_eq!(c.vreg[0], [(-0.0f64).to_bits(), 0]);
}

#[test]
fn scalar_results_and_binary_argument_order() {
    if !cpu_can_answer() {
        return;
    }
    const SP: u64 = 1 << 36;
    let _memory = pair_memory(SP, 16, (0, 0));
    let mut c = Ctx::zeroed();
    c.x[31] = SP;
    for (id, a, b, result) in [
        (0, 2.0f32, 10.0f32, 1024.0f32),
        (0, 10.0, 2.0, 100.0),
        (2, 3.0, 0.0, 8.0),
        (10, 8.0, 0.0, 3.0),
        (8, 1.0, 0.0, std::f32::consts::FRAC_PI_2),
        (15, -5.5, 2.0, -1.5),
    ] {
        c.vreg[0] = [u64::from(a.to_bits()) | (u64::MAX << 32), u64::MAX];
        c.vreg[1][0] = u64::from(b.to_bits());
        assert_eq!(unsafe { ENTRIES[id](&raw mut c, 0) }, 1);
        assert_eq!(c.vreg[0], [u64::from(result.to_bits()), 0]);
    }
    c.vreg[0] = [0, u64::MAX];
    assert_eq!(unsafe { entry_sym_acos(&raw mut c, 0) }, 1);
    assert_eq!(c.vreg[0], [std::f64::consts::FRAC_PI_2.to_bits(), 0]);
    for (a, expected) in [(2.5f64, 3.0f64), (-2.5, -3.0), (-0.25, -0.0)] {
        c.vreg[0] = [a.to_bits(), u64::MAX];
        assert_eq!(unsafe { entry_sym_round(&raw mut c, 0) }, 1);
        assert_eq!(c.vreg[0], [expected.to_bits(), 0]);
    }
}

#[test]
fn off_and_missing_lift_leave_the_scalar_context_alone() {
    set_direct();
    host_sys::fake::reset();
    for mode in [Mode::Off, Mode::Check] {
        let mut c = Ctx::zeroed();
        c.vreg[0] = [0, u64::MAX];
        c.fpsr = 0x91;
        assert_eq!(unsafe { dispatch(&raw mut c, 0x8000_0800, 1, mode, true) }, 0);
        assert_eq!(c.vreg[0], [0, u64::MAX]);
        assert_eq!(c.fpsr, 0x91);
    }
}

#[test]
fn installed_entry_routes_only_diagnostics_to_rust() {
    const CHILD: &str = "LONGSHOT_LIBM_ENTRY_TEST";
    let Some(case) = std::env::var_os(CHILD) else {
        for case in ["off", "plain", "log", "check", "no-cpu", "mask"] {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "tests::installed_entry_routes_only_diagnostics_to_rust"])
                .env(CHILD, case)
                .output()
                .unwrap();
            assert!(result.status.success(), "{case}: {}", String::from_utf8_lossy(&result.stdout));
        }
        return;
    };
    let mut c = Ctx::zeroed();
    c.vreg[0][1] = u64::MAX;
    // Before installation, even an entry invoked directly cannot enter a v3 kernel or mutate the context.
    for entry in ENTRIES {
        assert_eq!(unsafe { entry(&raw mut c, 0) }, 0);
        assert_eq!(c.vreg[0], [0, u64::MAX]);
    }
    let case = case.to_str().unwrap();
    host_sys::fake::reset();
    host_sys::fake::set_switch(
        "HOS_NATIVE_LIBM",
        match case {
            "off" => "0",
            "check" => "check",
            _ => "1",
        },
    );
    host_sys::fake::set_switch("HOS_NATIVE_LIBM_LOG", if matches!(case, "log" | "no-cpu") { "1" } else { "0" });
    if case == "no-cpu" {
        unsafe { ls_libm_set_path(1, 0) };
        for (id, entry) in ENTRIES.into_iter().enumerate() {
            let mut output = Output { values: [41, 42], ..Output::default() };
            assert_eq!(unsafe { ls_libm_prepare(id as u32, &raw const c, &raw mut output) }, 1);
            assert_eq!(output.values, [41, 42]);
            assert_eq!(unsafe { entry(&raw mut c, 0) }, 0);
            assert_eq!(c.vreg[0], [0, u64::MAX]);
        }
        flushed();
        assert!((0..ENTRIES.len()).all(|id| STATS.get(id, 1) == 1));
        return;
    }
    const ENTRY: u64 = 0x8100_0000;
    host_sys::fake::add_function(ENTRY, |_| host_sys::call::CallResult { x0: 123, s0: 2.0, s1: 0.0 });
    if case == "mask" {
        // Bits 0 and 16 are the first and last exports in the table.
        host_sys::fake::set_switch("HOS_NATIVE_LIBM_MASK", "65537");
    }
    install();
    let active = || ACTIVE.iter().enumerate().fold(0, |mask, (id, byte)| mask | i32::from(byte.load(Relaxed)) << id);
    if case == "mask" {
        assert_eq!(active(), 65537);
        for (flipped, expected) in [(Some(34), 34), (Some(0), 0), (Some(131072), 65537), (None, 65537)] {
            host_sys::fake::set_ab("HOS_NATIVE_LIBM_MASK", flipped);
            ls_libm_refresh_mask();
            assert_eq!(active(), expected);
        }
        return;
    }
    assert_eq!(active(), if case == "off" { 0 } else { ALL_EXPORTS });
    if case == "off" {
        host_sys::fake::set_ab("HOS_NATIVE_LIBM_MASK", Some(ALL_EXPORTS));
        ls_libm_refresh_mask();
        assert_eq!(active(), 0);
    }
    let answered = unsafe { entry_sym_expf(&raw mut c, ENTRY) };
    flushed();
    if case == "off" {
        assert_eq!(answered, 0);
    }
    let diag = matches!(case, "log" | "check");
    assert_eq!(STATS.get(1, 0), i64::from(diag && answered == 1));
    assert_eq!(STATS.get(1, 1), i64::from(diag && answered == 0));
    if answered == 0 {
        assert_eq!(c.vreg[0], [0, u64::MAX]);
    } else if case == "check" {
        assert_eq!(STATS.get(1, COMPARED), 1);
        assert_eq!(STATS.get(1, MISMATCH), 1);
        assert_eq!(c.vreg[0][0], u64::from(2.0f32.to_bits()));
        assert_eq!(c.x[0], 123);
    } else {
        assert_eq!(c.vreg[0], [u64::from(1.0f32.to_bits()), 0]);
        assert_eq!(c.x[0], 0);
    }
}

fn mxcsr() -> u32 {
    let mut word: u32 = 0;
    unsafe {
        core::arch::asm!("stmxcsr [{}]", in(reg) &mut word, options(nostack, preserves_flags));
    }
    word
}

unsafe fn set_mxcsr(word: u32) {
    unsafe {
        core::arch::asm!("ldmxcsr [{}]", in(reg) &word, options(nostack, preserves_flags));
    }
}

#[test]
fn other_controls_come_back_on_answers_and_after_a_computed_decline() {
    if !cpu_can_answer() {
        return;
    }
    let saved = mxcsr();
    for (id, mode, answered) in [(1, 0, 1), (3, 1 << 24, 0)] {
        let changed = 0xffe5; // masked traps, toward zero, DAZ/FTZ and sticky flags
        let mut c = Ctx::zeroed();
        c.fpcr = mode;
        unsafe {
            set_mxcsr(changed);
        }
        let got = unsafe { ENTRIES[id](&raw mut c, 0) };
        let actual = mxcsr();
        unsafe {
            set_mxcsr(saved);
        }
        // The probe ran first, so its flags (underflow here) stay raised beside the caller's.
        assert_eq!((got, actual & !0x3f, actual & changed & 0x3f), (answered, changed & !0x3f, changed & 0x3f));
    }
}

#[test]
fn the_game_controls_are_never_written_and_no_flag_is_cleared() {
    if !cpu_can_answer() {
        return;
    }
    const SP: u64 = 1 << 36;
    let _memory = pair_memory(SP, 16, (0, 0));
    let saved = mxcsr();
    for (mode, controls) in [(0, 0x1f80), (1 << 24, 0x9fc0)] {
        for flags in [0, 0x15, 0x3f] {
            for (id, arg, answered) in
                [(1, 0.5, 1), (3, f32::MIN_POSITIVE, 1), (3, f32::from_bits(1), i32::from(mode == 0))]
            {
                let mut c = Ctx::zeroed();
                c.x[31] = SP;
                c.fpcr = mode;
                c.vreg[0][0] = u64::from(arg.to_bits());
                unsafe {
                    set_mxcsr(controls | flags);
                }
                let got = unsafe { ENTRIES[id](&raw mut c, 0) };
                let left = mxcsr();
                unsafe {
                    set_mxcsr(saved);
                }
                assert_eq!((got, left & !0x3f, left & flags), (answered, controls, flags));
            }
        }
    }
}

#[test]
fn stack_residue_uses_only_the_live_abi_bytes() {
    if !cpu_can_answer() {
        return;
    }
    const SP: u64 = 1 << 36;
    let _memory = pair_memory(SP, 16, (0, 0));
    let mut c = Ctx::zeroed();
    c.x[31] = SP;
    c.x[29] = 0x1234_5678_aaaa_bbbb;
    c.x[30] = 0x9876_5432_cccc_dddd;
    c.vreg[8] = [0x3344_5566_7788_99aa, u64::MAX];
    c.vreg[9] = [0x2233_4455_6677_8899, u64::MAX];

    let sin = [c.vreg[8][0], c.x[29], c.x[30]].map(u64::to_le_bytes).concat();
    for (id, offset, bytes) in [
        (3, 40, sin),
        (SINCOS, 64, c.vreg[9][0].to_le_bytes().to_vec()),
        (8, 20, ((c.x[30] >> 32) as u32).to_le_bytes().to_vec()),
    ] {
        host_sys::fake::write(SP - 80, &[0x5a; 80]);
        c.vreg[0][0] = u64::from(0.5f32.to_bits());
        c.vreg[1][0] = u64::from(2.0f32.to_bits());
        c.x[0] = SP;
        c.x[1] = SP + 4;
        let mut out = Output::default();
        assert_eq!(unsafe { ls_libm_prepare(id as u32, &raw const c, &raw mut out) }, 0);
        assert_eq!(unsafe { ls_libm_residue_matches(id as u32, &raw const out) }, 0);
        assert_eq!(unsafe { ENTRIES[id](&raw mut c, 0) }, 1);
        assert_eq!(unsafe { ls_libm_residue_matches(id as u32, &raw const out) }, 1);
        let mut expected = [0x5a; 80];
        expected[80 - offset..][..bytes.len()].copy_from_slice(&bytes);
        assert_eq!(host_sys::fake::read(SP - 80, 80), expected);
    }

    c.x[0] = SP - 64;
    c.x[1] = SP + 4;
    let before = host_sys::fake::read(SP - 80, 96);
    assert_eq!(unsafe { entry_sym_sincosf(&raw mut c, 0) }, 0);
    assert_eq!(host_sys::fake::read(SP - 80, 96), before);
}

#[test]
fn ffi_enum_order_matches_the_rust_tables() {
    let header = include_str!("../maths.h");
    let names = |tag: &str| {
        let start = header.split_once(&format!("enum {tag} {{")).unwrap().1;
        start
            .split_once('}')
            .unwrap()
            .0
            .split(',')
            .map(|s| s.trim().strip_prefix("LM_").unwrap().to_lowercase().replace('_', "-"))
            .collect::<Vec<_>>()
    };
    let mut exports = names("LibmExport");
    assert_eq!(exports.pop().as_deref(), Some("count"));
    assert_eq!(exports, EXPORTS);
    let mut reasons = names("LibmResult");
    assert_eq!(reasons[0], "answer");
    reasons[0] = "answered".into();
    assert_eq!(reasons, COUNTS);
}

#[test]
fn diagnostic_counts_flush_and_log_during_calls() {
    use native_hook::stats::{FLUSH_CALLS, LOG_NS};
    host_sys::fake::reset();
    let mut c = Ctx::zeroed();
    c.fpcr = 1 << 22;
    let id = 11;
    let reason = if cpu_can_answer() { 2 } else { 1 };
    let previous = STATS.get(id, reason);
    host_sys::fake::set_now(1);
    let mut calls = |n| {
        for _ in 0..n {
            assert_eq!(unsafe { dispatch(&raw mut c, 0, id, Mode::On, true) }, 0);
        }
    };
    calls(FLUSH_CALLS - 1);
    assert_eq!(STATS.get(id, reason), previous);
    calls(1);
    assert_eq!(STATS.get(id, reason), previous + i64::from(FLUSH_CALLS));
    host_sys::fake::set_now(2 * LOG_NS);
    calls(FLUSH_CALLS);
    assert!(host_sys::fake::log_lines().iter().any(|(_, s)| s.contains("log10f:")));
}
