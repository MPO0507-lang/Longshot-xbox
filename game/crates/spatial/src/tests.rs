use std::sync::Mutex;

use host_sys::{ctx::Ctx, fake};

use super::{Body, hos_native_spatial, layout, start, stats};

unsafe extern "C" {
    static fake_spatial_native_layout: [u64; 10];
    fn fake_native_spatial_distWalk(c: *mut Ctx, body: Body);
    fn fake_native_check_spatial_distWalk(c: *mut Ctx, body: Body);
}

static LOCK: Mutex<()> = Mutex::new(());

const IMAGE_LO: u64 = 0x83e6_0000;
const IMAGE_HI: u64 = 0x84eb_7000;

unsafe extern "C" fn lifted(c: *mut Ctx) {
    // SAFETY: the test passes its own context. X2 counts entries in the fake body.
    unsafe {
        (*c).x[0] = 0;
        (*c).x[2] += 1;
    }
}

unsafe extern "C" fn wrong_lifted(c: *mut Ctx) {
    // SAFETY: the test passes its own context.
    unsafe { (*c).x[0] = 1 };
}

#[test]
fn layout_matches_the_adapter() {
    assert_eq!(unsafe { fake_spatial_native_layout }, layout::ADAPTER);
}

#[test]
fn plain_and_check_keep_the_right_context() {
    let _lock = LOCK.lock().unwrap();
    fake::reset();
    stats::reset();
    fake::map(IMAGE_LO, (IMAGE_HI - IMAGE_LO) as usize);
    fake::set_image_span(IMAGE_LO, IMAGE_HI);
    for walker in [1 << 36, (1 << 39) - 0x1000] {
        // The walker's skip bit returns zero without reading the other actor.
        fake::map(walker, 0x1000);
        fake::write(walker + 0xe8, &[1]);
        let mut context = Ctx::zeroed();
        context.x[0] = walker;
        context.x[1] = u64::MAX;
        context.x[19] = 123;
        context.vreg[8] = [456, 789];
        context.fpsr = 0x0800_0000;
        // SAFETY: fake memory and the context are mapped for the duration of each call.
        unsafe { fake_native_spatial_distWalk(&raw mut context, lifted) };
        assert_eq!(context.x[0], 0);
        assert_eq!(context.x[2], 0);
        assert_eq!(context.x[19], 123);
        assert_eq!(context.vreg[8], [456, 789]);
        assert_eq!(context.fpsr, 0x0800_0000);

        context.x[0] = walker;
        unsafe { fake_native_check_spatial_distWalk(&raw mut context, lifted) };
        assert_eq!(context.x[0], 0);
        assert_eq!(context.x[2], 1);
        context.x[0] = walker;
        unsafe { fake_native_check_spatial_distWalk(&raw mut context, wrong_lifted) };
        assert_eq!(context.x[0], 1, "check mode keeps the body");
    }

    let mut declined = Ctx::zeroed();
    declined.x[0] = u64::MAX;
    unsafe { fake_native_check_spatial_distWalk(&raw mut declined, lifted) };
    assert_eq!(declined.x[2], 1);
    declined.fpcr = 1 << 22;
    unsafe { fake_native_check_spatial_distWalk(&raw mut declined, lifted) };
    assert_eq!(declined.x[2], 2);

    let counts = stats::snapshot();
    assert_eq!(counts.calls, 6);
    assert_eq!(counts.answered, 4);
    assert_eq!(counts.declined, [1, 0, 0, 1]);
    assert_eq!(counts.mismatches, 2);
}

#[test]
fn switch_drives_the_wrapper_byte_and_ab() {
    let _lock = LOCK.lock().unwrap();
    fake::reset();
    fake::set_switch("HOS_NATIVE_SPATIAL", "0");
    start();
    assert_eq!(hos_native_spatial.load(super::Relaxed), 0);
    fake::set_switch("HOS_NATIVE_SPATIAL", "check");
    start();
    assert_eq!(hos_native_spatial.load(super::Relaxed), 2);
    fake::set_switch("HOS_NATIVE_SPATIAL", "1");
    start();
    assert_eq!(hos_native_spatial.load(super::Relaxed), 1);
    fake::set_ab("HOS_NATIVE_SPATIAL", Some(0));
    assert_eq!(hos_native_spatial.load(super::Relaxed), 0);
}
