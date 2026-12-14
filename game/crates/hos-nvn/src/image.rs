//! NVN2 native images. The host supplies guest storage for a linear display
//! surface. The builder's external handle is diagnostic only.

use crate::texture::{Object, TextureHost};
use core::ffi::c_void;
use core::mem::offset_of;

#[repr(C)]
struct Builder {
    device: *mut c_void,
    format: i32,
    permission: i32,
    handle: u64,
}

#[repr(C)]
struct Image {
    magic: u32,
    format: i32,
    width: i32,
    height: i32,
    storage: u64,
    size: u64,
}

const _: () = {
    assert!(size_of::<Builder>() == 24 && offset_of!(Builder, handle) == 16);
    assert!(size_of::<Image>() == 32 && offset_of!(Image, storage) == 16);
};

/// # Safety
/// The caller checks the span and owns all fields following the device.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_image_defaults(dst: *mut Builder) {
    const RGBA8: i32 = 0x25;
    // SAFETY: preserve the device without reading a possibly unset pointer.
    unsafe {
        (*dst).format = RGBA8;
        (*dst).permission = 0;
        (*dst).handle = 0;
    }
}

setter!(hos_nvn_image_device, *mut c_void, device);
setter!(hos_nvn_image_format, i32, format);
setter!(hos_nvn_image_permission, i32, permission);
setter!(hos_nvn_image_handle, u64, handle);
getter!(hos_nvn_image_get_device, Builder, device, *mut c_void);
getter!(hos_nvn_image_get_format, Builder, format, i32);
getter!(hos_nvn_image_get_permission, Builder, permission, i32);
getter!(hos_nvn_image_get_handle, Builder, handle, u64);

const MAGIC: u32 = u32::from_le_bytes(*b"NIMG");

/// # Safety
/// The caller checks both spans, supplies a readable format, and keeps the
/// output live across the host's synchronous allocation and tracking callbacks.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_image_init(
    dst: *mut Image,
    src: *const Builder,
    allocate: extern "C" fn(u64, u64) -> u64,
    track: extern "C" fn(u64, u64, i32),
) {
    const WIDTH: i32 = 1920;
    const HEIGHT: i32 = 1080;
    const SIZE: u64 = WIDTH as u64 * HEIGHT as u64 * 4;
    // SAFETY: publish the description before allocation and the resulting
    // guest address before tracking. Never borrow the object across a call.
    unsafe {
        dst.write_bytes(0, 1);
        (*dst).magic = MAGIC;
        (*dst).format = (*src).format;
        (*dst).width = WIDTH;
        (*dst).height = HEIGHT;
        (*dst).size = SIZE;
        let storage = allocate(SIZE, 0x10000);
        (*dst).storage = storage;
        if storage != 0 {
            track(storage, (*dst).size, 1);
        }
    }
}

/// # Safety
/// The caller owns the magic field. The host keeps the guest region registered.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_image_finalize(dst: *mut Image) {
    // SAFETY: leave the backing storage and description untouched.
    unsafe { (*dst).magic = 0 };
}

/// # Safety
/// Both guest spans remain valid throughout the callbacks. The caller owns
/// the texture and the image fields are readable. An optional host layout
/// override must finish synchronously without retaining the texture.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_image_texture(
    dst: *mut Object,
    image: *const Image,
    host: &TextureHost,
    layout: Option<unsafe extern "C" fn(*mut Object)>,
) -> i32 {
    // SAFETY: use fields only between callbacks. Even an invalid image tag
    // is reported after publishing the texture, matching the native API.
    unsafe {
        host.begin(dst);
        // Interleave loads and stores in guest order. The image may overlap
        // the texture, so even the stride reads the width again.
        (*dst).desc.fields.target = 1; // NVN_TEXTURE_TARGET_2D
        (*dst).desc.fields.format = (*image).format;
        (*dst).desc.fields.flags = 0x41; // DISPLAY | LINEAR_RENDER_TARGET
        (*dst).desc.fields.width = (*image).width as u32;
        (*dst).desc.fields.height = (*image).height as u32;
        (*dst).desc.fields.levels = 1;
        (*dst).desc.fields.depth = 1;
        (*dst).desc.fields.stride = ((*image).width as u32).wrapping_mul(4);
        match layout {
            Some(apply) => apply(dst),
            None => Object::display_layout(dst),
        }
        (*dst).gpu = (*image).storage;
        host.finish(dst, true);
        i32::from((*image).magic == MAGIC)
    }
}
