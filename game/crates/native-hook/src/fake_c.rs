//! The stand-in host's side of the adapters' C (`include/native_hook.h` built with `NATIVE_HOOK_FAKE`): the guest
//! window, the game's image and the page marks as host-sys's stand-in has them, for an adapter run by a crate's
//! game-free tests or an offline proof. Never in the game: an adapter built so is a symbol of its own (`fake_native_...`)
//! that nothing of the game names.
#![allow(unsafe_code)]

/// `nh_range`: the host pointer of the guest bytes `[a, a + n)`, null unless all of them are in the window.
#[unsafe(no_mangle)]
pub extern "C" fn nh_fake_range(a: u64, n: u64) -> *mut core::ffi::c_void {
    crate::mem::host(a, n).map_or(core::ptr::null_mut(), <*mut u8>::cast)
}

/// `nh_in_image`: whether any byte of `[a, a + n)` is in the game's loaded image ([`crate::mem::in_image`]).
#[unsafe(no_mangle)]
pub extern "C" fn nh_fake_in_image(a: u64, n: u64) -> i32 {
    i32::from(crate::mem::in_image(a, n))
}

/// `nh_mark`: the range marked written.
#[unsafe(no_mangle)]
pub extern "C" fn nh_fake_mark(a: u64, n: u64) {
    crate::mem::mark(a, n);
}
