//! Texture commands use stable snapshot pointers. Only the texture identity outlives
//! the call. Views, regions and clear colors are copied from checked guest spans.

use super::{Range, Record, pool, record, recording};
use crate::texels::Region;
use crate::view::View;
use core::ffi::c_void;
use core::mem::{MaybeUninit, offset_of};
use core::sync::atomic::AtomicUsize;

const SET_RT: u32 = 8;
const COPY_B2T: u32 = 31;
pub(super) const COPY_STRIDE: u32 = 32;
const COPY_T2T: u32 = 36;
const CLEAR_TEX: u32 = 38;

type Texture = *const c_void;

#[repr(u8)]
enum BcAction {
    Ordinary,
    Encode,
    Decompress,
    Resized,
    Skip,
}

#[repr(C)]
struct BcPlan {
    prepare_dst: u8,
    prepare_src: u8,
    action: BcAction,
    pad: u8,
}

const _: () = assert!(size_of::<BcPlan>() == 4 && offset_of!(BcPlan, action) == 2);

// BC1 blits directly into an uncompressed destination. BC5 must first
// become a color image because a raw blit would expose its red/green channels.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_bc_copy(
    src_bc: i32,
    dst_bc: i32,
    src_empty: i32,
    src_bc5: i32,
    resized: i32,
    same_size: i32,
) -> BcPlan {
    let (src, dst) = (src_bc != 0, dst_bc != 0);
    let action = match (src, dst, same_size != 0) {
        (false, false, _) | (true, true, true) => BcAction::Ordinary,
        (false, true, true) => BcAction::Encode,
        (true, false, _) if resized != 0 => BcAction::Resized,
        (true, false, _) => BcAction::Decompress,
        (_, true, false) => BcAction::Skip,
    };
    BcPlan {
        prepare_dst: u8::from(dst),
        prepare_src: u8::from(src && (dst || src_empty != 0 || src_bc5 != 0)),
        action,
        pad: 0,
    }
}

#[repr(C)]
struct CopySide {
    format: u32,
    samples: u32,
    bpb: u32,
    bw: u32,
    bh: u32,
    down: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct BlitCaps {
    src: u8,
    dst: u8,
    linear: u8,
    kind: u8,
}

const _: () = {
    assert!(size_of::<CopySide>() == 24 && offset_of!(CopySide, down) == 20);
    assert!(size_of::<BlitCaps>() == 4);
};

#[repr(i32)]
enum CopyAction {
    Skip,
    Copy,
    Resolve,
    Nearest,
    Linear,
}

/// Only blits need format capabilities. Reuse each answer within this
/// command, leaving device selection and feature caching to the renderer.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_copy_action(
    src: &CopySide,
    dst: &CopySide,
    same_size: i32,
    color: i32,
    flags: u32,
    features: extern "C" fn(u32) -> BlitCaps,
) -> CopyAction {
    if same_size != 0 {
        if src.samples != 1 && dst.samples == 1 {
            return CopyAction::Resolve;
        }
        if src.samples == dst.samples && (src.bpb, src.bw, src.bh) == (dst.bpb, dst.bw, dst.bh) {
            return CopyAction::Copy;
        }
    }
    let from = features(src.format);
    if from.src == 0 {
        return CopyAction::Skip;
    }
    let to = if src.format == dst.format { from } else { features(dst.format) };
    if to.dst == 0
        || from.kind != to.kind
        || (color == 0 && src.format != dst.format)
        || src.samples != 1
        || dst.samples != 1
    {
        return CopyAction::Skip;
    }
    const LINEAR_FILTER: u32 = 1;
    let linear = flags & LINEAR_FILTER != 0 || dst.down > src.down;
    if linear && color != 0 && from.linear != 0 && from.kind == 0 { CopyAction::Linear } else { CopyAction::Nearest }
}

#[repr(C)]
struct Attachment<'a> {
    texture: Texture,
    view: Option<&'a View>,
}

#[repr(C)]
struct Image<'a> {
    attachment: Attachment<'a>,
    region: &'a Region,
}

#[repr(C)]
pub(super) struct Targets {
    count: i32,
    pad: u32,
    colors: [Texture; 8],
    views: [View; 8],
    has_views: [u8; 8],
    depth: Texture,
    depth_view: View,
    has_depth_view: u8,
    tail: [u8; 7],
}

#[repr(C)]
struct BufferCopy {
    buffer: u64,
    texture: Texture,
    view: View,
    has_view: u8,
    pad: [u8; 3],
    region: Region,
    flags: i32,
}

#[repr(C)]
struct ImageCopy {
    src: Texture,
    dst: Texture,
    src_view: View,
    dst_view: View,
    has_src: u8,
    has_dst: u8,
    pad: [u8; 2],
    src_region: Region,
    dst_region: Region,
    flags: i32,
}

#[repr(C)]
struct Clear {
    texture: Texture,
    view: View,
    has_view: u8,
    is_uint: u8,
    pad: [u8; 2],
    region: Region,
    mask: i32,
    color: [u8; 16],
}

const _: () = {
    assert!(size_of::<Attachment>() == 16 && size_of::<Image>() == 24);
    assert!(align_of::<Region>() == 1 && align_of::<View>() == 1 && size_of::<RecordedImage>() == 24);
    assert!(size_of::<Record<Targets>>() == 248 && offset_of!(Targets, depth) == 208);
    assert!(size_of::<Record<BufferCopy>>() == 72 && offset_of!(BufferCopy, region) == 36);
    assert!(size_of::<Record<ImageCopy>>() == 112 && offset_of!(ImageCopy, src_region) == 52);
    assert!(size_of::<Record<Clear>>() == 80 && offset_of!(Clear, color) == 56);
};

impl Attachment<'_> {
    fn view(&self) -> View {
        self.view.copied().unwrap_or_default()
    }
}

type Guest = extern "C" fn(u64, u64) -> *mut c_void;

struct Images<'a> {
    pins: &'a AtomicUsize,
    guest: Guest,
}

impl Images<'_> {
    /// # Safety
    /// T is a byte-aligned view, region or color. Guest memory stays readable
    /// through the write. A zero address is invalid for a required span.
    #[allow(unsafe_code)]
    unsafe fn required<T>(&self, address: u64) -> Result<&T, Range> {
        let size = size_of::<T>() as u64;
        if address == 0 {
            return Err(Range { address, size });
        }
        // SAFETY: the translator returns null or a readable span of size bytes.
        unsafe { (self.guest)(address, size).cast::<T>().as_ref() }.ok_or(Range { address, size })
    }

    /// # Safety
    /// The translator returns a readable span through the record write, or
    /// null. The pin table copies any texture it retains.
    #[allow(unsafe_code)]
    unsafe fn attachment(&self, texture: u64, view: u64) -> Result<Attachment<'_>, Range> {
        let texture = if texture == 0 {
            core::ptr::null()
        } else {
            let source = (self.guest)(texture, 128);
            if source.is_null() {
                return Err(Range { address: texture, size: 128 });
            }
            // SAFETY: check the whole texture and pin before probing its view.
            unsafe { crate::texture::pin_target(source.cast(), self.pins) }
                .ok_or(Range { address: texture, size: 0 })?
        };
        // SAFETY: View is packed, and the guest span is borrowed only until emission.
        let view = if view == 0 { None } else { Some(unsafe { self.required(view)? }) };
        Ok(Attachment { texture, view })
    }

    /// # Safety
    /// Guest lookups follow the same contract as attachment. The host chooses
    /// the first register of a complete texture, view and region triple.
    #[allow(unsafe_code)]
    unsafe fn image(&self, x: &[u64; 8], first: usize) -> Result<Image<'_>, Range> {
        // SAFETY: the region is packed. Check it after its texture and view.
        unsafe {
            let attachment = self.attachment(x[first], x[first + 1])?;
            let region = self.required(x[first + 2])?;
            Ok(Image { attachment, region })
        }
    }
}

// Validate the count before either optional guest translation or the watch.
// A zero count still checks the address of each non-null argument.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_target_span(count: i32) -> i32 {
    if (0..=8).contains(&count) { count * 8 } else { -1 }
}

/// # Safety
/// After the watch, the host owns the slot and lends two optional arrays
/// checked with hos_nvn_target_span. Growth makes room or terminates. Guest
/// lookup returns a readable span or null and never unwinds or longjmps.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_targets(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    count: i32,
    colors: *const u8,
    views: *const u8,
    depth: &[u64; 2],
    pins: &AtomicUsize,
    guest: Guest,
    grow: pool::Grow,
) -> Range {
    // SAFETY: the aligned recording is disjoint from both arrays. Charge
    // before reading either array, which may alias the guest counters.
    let dst = unsafe { recording::hos_nvn_cmd_space(slot, size_of::<Record<Targets>>(), cmd, grow) };
    let address = |array: *const u8, i: usize| {
        if array.is_null() {
            return 0;
        }
        // SAFETY: only the checked color prefix is indexed. Guest arrays need no alignment.
        unsafe { array.add(i * 8).cast::<u64>().read_unaligned() }
    };
    let mut slots = [const { MaybeUninit::uninit() }; 9];
    let images = Images { pins, guest };
    for i in (0..count as usize).chain([8]) {
        let (t, v) = if i == 8 { (depth[0], depth[1]) } else { (address(colors, i), address(views, i)) };
        // SAFETY: checked guest views stay readable until all slots have been copied.
        match unsafe { images.attachment(t, v) } {
            Ok(slot) => slots[i].write(slot),
            Err(bad) => return bad,
        };
    }
    // SAFETY: all active color slots and depth are initialized. No guest view escapes.
    unsafe { hos_nvn_targets(&mut *dst.cast(), count, &slots) };
    Range { address: 0, size: 0 }
}

/// # Safety
/// The caller checks count in 0..=8 and fills just those colors plus slot 8 (depth).
/// Each non-null view covers 16 readable bytes until the call returns.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_targets(
    dst: &mut MaybeUninit<Record<Targets>>,
    count: i32,
    slots: &[MaybeUninit<Attachment>; 9],
) {
    // SAFETY: the host always writes the depth slot, including when both pointers are null.
    let depth = unsafe { slots[8].assume_init_ref() };
    let record = dst.write(Record::new(
        SET_RT,
        Targets {
            count,
            pad: 0,
            colors: [core::ptr::null(); 8],
            views: [View::default(); 8],
            has_views: [0; 8],
            depth: depth.texture,
            depth_view: depth.view(),
            has_depth_view: u8::from(depth.view.is_some()),
            tail: [0; 7],
        },
    ));
    for (i, slot) in slots[..8].iter().take(count as usize).enumerate() {
        // SAFETY: the producer initialized exactly this prefix. Unused slots are never read.
        let slot = unsafe { slot.assume_init_ref() };
        record.payload.colors[i] = slot.texture;
        if let Some(view) = slot.view {
            record.payload.views[i] = *view;
            record.payload.has_views[i] = 1;
        }
    }
}

#[repr(C)]
struct RecordedImage {
    dst: *mut u8,
    bad: Range,
}

/// # Safety
/// The caller owns a recording slot and command. Growth makes room or
/// terminates. The opcode is a buffer/image copy, image copy or clear.
/// Guest spans remain readable until return and are disjoint from the
/// reservation, but may overlap the command. No callback may unwind.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_image(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    op: u32,
    x: &[u64; 8],
    is_uint: i32,
    pins: &AtomicUsize,
    guest: Guest,
    grow: pool::Grow,
) -> RecordedImage {
    let size = match op {
        COPY_T2T => size_of::<Record<ImageCopy>>(),
        CLEAR_TEX => size_of::<Record<Clear>>(),
        _ => size_of::<Record<BufferCopy>>(),
    };
    // SAFETY: charge before any guest lookup, including one that fails.
    let dst = unsafe { recording::hos_nvn_cmd_space(slot, size, cmd, grow) };
    let images = Images { pins, guest };
    let write = || -> Result<(), Range> {
        // SAFETY: every destination matches its reservation above. Source
        // validation and pinning finish before the destination is examined.
        unsafe {
            let image = images.image(x, if op == COPY_B2T { 2 } else { 1 })?;
            match op {
                COPY_T2T => {
                    let to = images.image(x, 4)?;
                    hos_nvn_copy_image(&mut *dst.cast(), &image, &to, x[7] as i32);
                }
                CLEAR_TEX => {
                    let color = images.required(x[4])?;
                    hos_nvn_clear_image(&mut *dst.cast(), &image, color, x[5] as i32, is_uint);
                }
                _ => {
                    let buffer = if op == COPY_B2T { x[1] } else { x[4] };
                    hos_nvn_copy_buffer_image(&mut *dst.cast(), op, &image, buffer, x[5] as i32);
                }
            }
        }
        Ok(())
    };
    let bad = write().err().unwrap_or(Range { address: 0, size: 0 });
    RecordedImage { dst, bad }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_copy_buffer_image(
    dst: &mut MaybeUninit<Record<BufferCopy>>,
    op: u32,
    image: &Image,
    buffer: u64,
    flags: i32,
) {
    dst.write(Record::new(
        op,
        BufferCopy {
            buffer,
            texture: image.attachment.texture,
            view: image.attachment.view(),
            has_view: u8::from(image.attachment.view.is_some()),
            pad: [0; 3],
            region: *image.region,
            flags,
        },
    ));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_copy_image(dst: &mut MaybeUninit<Record<ImageCopy>>, src: &Image, to: &Image, flags: i32) {
    dst.write(Record::new(
        COPY_T2T,
        ImageCopy {
            src: src.attachment.texture,
            dst: to.attachment.texture,
            src_view: src.attachment.view(),
            dst_view: to.attachment.view(),
            has_src: u8::from(src.attachment.view.is_some()),
            has_dst: u8::from(to.attachment.view.is_some()),
            pad: [0; 2],
            src_region: *src.region,
            dst_region: *to.region,
            flags,
        },
    ));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_clear_image(
    dst: &mut MaybeUninit<Record<Clear>>,
    image: &Image,
    color: &[u8; 16],
    mask: i32,
    is_uint: i32,
) {
    dst.write(Record::new(
        CLEAR_TEX,
        Clear {
            texture: image.attachment.texture,
            view: image.attachment.view(),
            has_view: u8::from(image.attachment.view.is_some()),
            is_uint: is_uint as u8,
            pad: [0; 2],
            region: *image.region,
            mask,
            color: *color,
        },
    ));
}

/// # Safety
/// The caller owns the slot and counters. Growth makes room or terminates.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_stride(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    stride: i64,
    grow: pool::Grow,
) {
    // SAFETY: the reservation covers exactly one copy-stride record.
    unsafe { record(slot, cmd, grow, |dst| hos_nvn_copy_stride(dst, stride)) };
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_copy_stride(dst: &mut MaybeUninit<Record<i64>>, stride: i64) {
    dst.write(Record::new(COPY_STRIDE, stride));
}
