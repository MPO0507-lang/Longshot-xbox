//! Native NVN operations, reached through the host's C ABI.

use core::ffi::c_void;

type Read = unsafe extern "C" fn(u64, *mut c_void, u64) -> i32;
type Write = unsafe extern "C" fn(u64, *const c_void, u64) -> i32;

macro_rules! setter {
    ($name:ident, $ty:ty, $($field:ident).+) => {
        setter!($name, Builder, $ty, $($field).+);
    };
    ($name:ident, $builder:ty, $ty:ty, $($field:ident).+) => {
        /// # Safety
        /// The caller checks the builder and owns the selected field.
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(dst: *mut $builder, value: $ty) {
            // SAFETY: no other field needs to have been initialized.
            unsafe { (*dst).$($field).+ = value };
        }
    };
}

macro_rules! getter {
    ($name:ident, $obj:ty, $($field:ident).+, $ty:ty) => {
        /// # Safety
        /// The selected field in the checked object must be readable.
        #[allow(unsafe_code)]
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $name(src: *const $obj) -> $ty {
            // SAFETY: load only this field, even for a partially initialized builder.
            unsafe { (*src).$($field).+ }
        }
    };
}

mod device;
mod early;
mod event;
mod image;
mod layout;
mod memory;
mod packed;
mod procedures;
mod queue;
mod records;
mod sampler;
mod texels;
mod texture;
mod view;
mod window;
