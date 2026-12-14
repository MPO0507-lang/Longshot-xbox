//! NVN registrations and uploads submitted before the renderer is selected.
//! The host owns the call format and interprets each snapshot synchronously.

use core::mem::{MaybeUninit, offset_of};
use std::sync::Mutex;

type Bytes<const N: usize> = [MaybeUninit<u8>; N];

// Guest views are byte-aligned. The renderer copies a C nvn_view, which
// also contains 16-bit fields. Keep the usual aligned path zero-copy.
#[repr(C, align(2))]
struct AlignedView(Bytes<16>);
type RegisterTexture = extern "C" fn(i32, *const Bytes<128>, *const AlignedView);

// Keep the temporary and its call frame off the aligned path.
#[cold]
#[inline(never)]
fn register_odd_view(id: i32, texture: *const Bytes<128>, view: &Bytes<16>, register: RegisterTexture) {
    register(id, texture, &AlignedView(*view));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_register_texture(
    id: u64,
    texture: *const Bytes<128>,
    view: Option<&Bytes<16>>,
    register: RegisterTexture,
) {
    let Some(view) = view else { return register(id as i32, texture, core::ptr::null()) };
    let ptr = core::ptr::from_ref(view).cast::<AlignedView>();
    if ptr.is_aligned() {
        register(id as i32, texture, ptr);
    } else {
        register_odd_view(id as i32, texture, view, register);
    }
}

// rx_backend.c only reads the fields selected by kind. Snapshot those
// directly into queue storage, including any padding in embedded objects.
#[derive(Clone, Copy)]
#[repr(C, align(8))]
struct Call {
    kind: MaybeUninit<i32>,
    id: MaybeUninit<i32>,
    texture: Bytes<128>,
    view: Bytes<16>,
    has_view: MaybeUninit<i32>,
    sampler: Bytes<44>,
    upload: Bytes<56>,
}

const EMPTY: Call = Call {
    kind: MaybeUninit::uninit(),
    id: MaybeUninit::uninit(),
    texture: [MaybeUninit::uninit(); 128],
    view: [MaybeUninit::uninit(); 16],
    has_view: MaybeUninit::uninit(),
    sampler: [MaybeUninit::uninit(); 44],
    upload: [MaybeUninit::uninit(); 56],
};
const _: () = {
    assert!(size_of::<Call>() == 256 && offset_of!(Call, texture) == 8);
    assert!(offset_of!(Call, view) == 136 && offset_of!(Call, has_view) == 152);
    assert!(offset_of!(Call, sampler) == 156 && offset_of!(Call, upload) == 200);
};

struct Pending {
    call: Call,
    data: Vec<MaybeUninit<u8>>,
}

// None means the renderer is live. A producer racing startup waits until all
// earlier calls have been delivered before it can take the direct path.
static EARLY: Mutex<Option<Vec<Pending>>> = Mutex::new(Some(Vec::new()));

fn enqueue(data: Vec<MaybeUninit<u8>>, fill: impl FnOnce(&mut Call)) -> i32 {
    let mut gate = EARLY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(calls) = gate.as_mut() else { return 0 };
    if calls.is_empty() {
        calls.reserve(1024);
    }
    let item = calls.push_mut(Pending { call: EMPTY, data });
    fill(&mut item.call);
    1
}

// All inputs are borrowed through this call only. No guest address is retained.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_keep_descriptor(
    kind: i32,
    id: i32,
    texture: Option<&Bytes<128>>,
    view: Option<&Bytes<16>>,
    sampler: Option<&Bytes<44>>,
) -> i32 {
    enqueue(Vec::new(), |call| {
        call.kind.write(kind);
        call.id.write(id);
        call.has_view.write(i32::from(view.is_some()));
        if let Some(t) = texture {
            call.texture = *t;
        }
        if let Some(v) = view {
            call.view = *v;
        }
        if let Some(p) = sampler {
            call.sampler = *p;
        }
    })
}

/// # Safety
/// The host supplies a checked record and, for uploads, a source covering
/// the last byte of the final row. Row padding need not be initialized.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_keep_early(call: &Call, src: *const MaybeUninit<u8>, size: usize) -> i32 {
    let mut data = Vec::new();
    if size != 0 {
        if data.try_reserve_exact(size).is_err() {
            return 0; // The C path also forwards directly if the upload copy cannot be allocated.
        }
        // SAFETY: the source span was validated, the allocation is fresh, and
        // MaybeUninit permits copying the bytes between rows without reading them.
        unsafe {
            core::ptr::copy_nonoverlapping(src, data.as_mut_ptr(), size);
            data.set_len(size);
        }
    }
    enqueue(data, |dst| *dst = *call)
}

// Forward under the startup lock as in rx_backend.c. Neither callback may
// reenter the queue. The upload bytes live through exactly one callback.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_flush_early(
    forward: extern "C" fn(&mut Call, *mut MaybeUninit<u8>),
    publish: extern "C" fn(usize, usize),
) {
    let mut gate = EARLY.lock().unwrap_or_else(|e| e.into_inner());
    let Some(mut calls) = gate.take() else { return };
    let count = calls.len();
    let mut uploads = 0;
    for item in &mut calls {
        if item.data.is_empty() {
            forward(&mut item.call, core::ptr::null_mut());
        } else {
            uploads += 1;
            forward(&mut item.call, item.data.as_mut_ptr());
            item.data = Vec::new();
        }
    }
    drop(calls);
    publish(count, uploads);
}
