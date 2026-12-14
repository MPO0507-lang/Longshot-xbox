//! Recordings outlive guest textures. Keep one stable, immutable allocation for each
//! distinct texture description, including the original pool pointer and offset.

use crate::layout::{Desc, Layout};
use crate::view::View;
#[cfg(test)]
use core::cell::Cell;
use core::cell::RefCell;
use core::ffi::c_void;
use core::hash::{Hash, Hasher};
use core::mem::{MaybeUninit, offset_of};
use core::sync::atomic::{AtomicUsize, Ordering};
use std::collections::HashSet;
use std::hash::DefaultHasher;
use std::sync::{LazyLock, Mutex, RwLock};

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct Description {
    pub(crate) fields: Desc,
    packed: u32,
}

impl Description {
    fn bytes(&self) -> &[u8; 40] {
        // SAFETY: the two repr(C) structs contain exactly ten initialized
        // four-byte words without padding. Borrow only for the life of self.
        #[allow(unsafe_code)]
        unsafe {
            &*core::ptr::from_ref(self).cast()
        }
    }
}

#[repr(C)]
struct Builder {
    device: *mut c_void,
    desc: Description,
    pool: *const c_void,
    offset: i64,
    has_layout: u8,
    package: [u8; 8],
    package_data: u64,
    scene_key: u32,
    scene_set: u8,
    scene_on: u8,
}

/// Mutable guest representation. Only completed objects may be borrowed as
/// immutable snapshots below.
#[repr(C)]
pub(crate) struct Object {
    magic: u32,
    pub(crate) desc: Description,
    has_layout: u8,
    package: [u8; 8],
    preview: u8,
    layout: Layout,
    pub(crate) gpu: u64,
    pool: *const c_void,
    offset: i64,
    serial: u64,
}

const _: () = {
    assert!(size_of::<Builder>() == 96 && offset_of!(Builder, pool) == 48 && offset_of!(Builder, package) == 65);
    assert!(offset_of!(Builder, package_data) == 80 && offset_of!(Builder, scene_set) == 92);
    assert!(size_of::<Description>() == 40 && offset_of!(Description, packed) == 36);
    assert!(size_of::<Object>() == 128 && offset_of!(Object, desc) == 4);
    assert!(offset_of!(Object, package) == 45 && offset_of!(Object, pool) == 104 && offset_of!(Object, offset) == 112);
    assert!(offset_of!(Object, layout) == 56 && offset_of!(Object, gpu) == 96 && offset_of!(Object, serial) == 120);
};

#[repr(C)]
pub(crate) struct TextureHost {
    remove: unsafe extern "C" fn(*const Object),
    released: unsafe extern "C" fn(*const Object),
    serial: extern "C" fn() -> u64,
    insert: unsafe extern "C" fn(*const Object),
    created: unsafe extern "C" fn(*const Object),
    scene_on: extern "C" fn() -> i32,
    pool_base: unsafe extern "C" fn(*const c_void, *mut u64) -> i32,
    write_package: extern "C" fn(u64, u64, u64) -> i32,
}

const _: () = {
    assert!(size_of::<TextureHost>() == 64 && offset_of!(TextureHost, pool_base) == 48);
};

// nvn_texdesc on the supported little-endian hosts: package byte, four
// three-bit swizzles, then twelve reserved bits included in the scene hash.
fn packed_swizzle([r, g, b, a]: [u8; 4]) -> u32 {
    u32::from(r) << 8 | u32::from(g) << 11 | u32::from(b) << 14 | u32::from(a) << 17
}

/// # Safety
/// The host owns the builder. Its device pointer may still be unset.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_tb_defaults(dst: *mut Builder) {
    const START: usize = offset_of!(Builder, desc);
    // SAFETY: clear all bytes after the preserved device, including padding.
    unsafe {
        dst.cast::<u8>().add(START).write_bytes(0, size_of::<Builder>() - START);
        (*dst).desc = Description {
            fields: Desc { target: 1, width: 1, height: 1, depth: 1, levels: 1, ..Desc::default() },
            packed: packed_swizzle([2, 3, 4, 5]),
        };
    }
}

setter!(hos_nvn_tb_device, *mut c_void, device);
setter!(hos_nvn_tb_flags, i32, desc.fields.flags);
setter!(hos_nvn_tb_target, i32, desc.fields.target);
setter!(hos_nvn_tb_width, u32, desc.fields.width);
setter!(hos_nvn_tb_height, u32, desc.fields.height);
setter!(hos_nvn_tb_depth, u32, desc.fields.depth);
setter!(hos_nvn_tb_levels, u32, desc.fields.levels);
setter!(hos_nvn_tb_format, i32, desc.fields.format);
setter!(hos_nvn_tb_samples, i32, desc.fields.samples);
setter!(hos_nvn_tb_stride, u32, desc.fields.stride);
setter!(hos_nvn_tb_data, u64, package_data);
getter!(hos_nvn_tb_get_data, Builder, package_data, u64);
getter!(hos_nvn_tb_get_offset, Builder, offset, i64);
getter!(hos_nvn_tb_get_pool, Builder, pool, *const c_void);
getter!(hos_nvn_texture_get_offset, Object, offset, i64);
getter!(hos_nvn_texture_get_pool, Object, pool, *const c_void);
getter!(hos_nvn_texture_get_address, Object, gpu, u64);
getter!(hos_nvn_texture_get_id, Object, serial, u64);
getter!(hos_nvn_texture_get_size, Layout, size, u64);
getter!(hos_nvn_desc_flags, Desc, flags, i32);
getter!(hos_nvn_desc_width, Desc, width, u32);
getter!(hos_nvn_desc_height, Desc, height, u32);
getter!(hos_nvn_desc_depth, Desc, depth, u32);
getter!(hos_nvn_desc_levels, Desc, levels, u32);
getter!(hos_nvn_desc_format, Desc, format, i32);
getter!(hos_nvn_desc_samples, Desc, samples, i32);
getter!(hos_nvn_desc_target, Desc, target, i32);
getter!(hos_nvn_desc_stride, Desc, stride, u32);

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_desc_class(d: &Desc) -> u32 {
    u32::from(d.target != 10) // Buffer textures have class zero.
}

#[repr(C)]
struct Swizzle {
    channels: [u8; 4],
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_desc_swizzle(d: &Description) -> Swizzle {
    Swizzle { channels: core::array::from_fn(|i| ((d.packed >> (8 + 3 * i)) & 7) as u8) }
}

/// # Safety
/// Both checked guest textures have a readable address and complete description.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_texture_equal(a: *const Object, b: *const Object) -> i32 {
    // SAFETY: only these fields participate, even for textures with different
    // pools or initialization serials. The two inputs may alias.
    unsafe { i32::from((*a).gpu == (*b).gpu && (*a).desc.bytes() == (*b).desc.bytes()) }
}

/// # Safety
/// The caller checks the builder and owns its dimension fields.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_tb_size(dst: *mut Builder, w: u32, h: u32, d: u32) {
    // SAFETY: only these three fields need to be writable.
    unsafe {
        (*dst).desc.fields.width = w;
        (*dst).desc.fields.height = h;
        (*dst).desc.fields.depth = d;
    }
}

/// # Safety
/// The caller owns the builder's storage fields. The pool is an opaque
/// borrowed pointer, checked by the host at initialization.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_tb_storage(dst: *mut Builder, pool: *const c_void, offset: i64) {
    // SAFETY: only these two fields need to be writable.
    unsafe {
        (*dst).pool = pool;
        (*dst).offset = offset;
    }
}

/// # Safety
/// The caller owns the builder and its packed word is initialized.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_tb_swizzle(dst: *mut Builder, r: u32, g: u32, b: u32, a: u32) -> u32 {
    let value = match crate::view::checked_swizzle([r, g, b, a]) {
        Ok(channels) => packed_swizzle(channels),
        Err(bad) => return bad,
    };
    // SAFETY: preserve the package byte and reserved bits in the checked word.
    unsafe { (*dst).desc.packed = ((*dst).desc.packed & !(0xfff << 8)) | value };
    0
}

/// # Safety
/// The host owns the builder, including its initialized packed word, and
/// checks the optional eight-byte layout for the duration of this call.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_tb_package(dst: *mut Builder, layout: *const [u8; 8]) {
    // SAFETY: copy the guest bytes before changing the destination. Removing a
    // layout clears its flag and the signed package byte but keeps the old copy.
    unsafe {
        let package = if layout.is_null() {
            0
        } else {
            let bytes = layout.read();
            (*dst).package = bytes;
            bytes[0].wrapping_add(1)
        };
        (*dst).has_layout = u8::from(!layout.is_null());
        (*dst).desc.packed = ((*dst).desc.packed & !0xff) | u32::from(package);
    }
}

// Size, alignment and initialization often ask about identical bytes. Reuse
// only their hash. The scene decision always belongs to the guest builder.
thread_local! {
    static LAST_KEY: RefCell<Option<([u8; 40], u32)>> = const { RefCell::new(None) };
    #[cfg(test)]
    static HASHES: Cell<usize> = const { Cell::new(0) };
}

fn description_key(bytes: &[u8; 40]) -> u32 {
    LAST_KEY.with_borrow_mut(|last| {
        if let Some((previous, hash)) = last.as_ref()
            && previous == bytes
        {
            return *hash;
        }
        #[cfg(test)]
        HASHES.set(HASHES.get() + 1);
        let hash = bytes.iter().fold(2_166_136_261u32, |h, &b| (h ^ u32::from(b)).wrapping_mul(16_777_619));
        *last = Some((*bytes, hash));
        hash
    })
}

/// # Safety
/// The caller checks the builder and owns its cached scene answer. The
/// description, including the packed word, is initialized guest storage.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_made_desc(src: *mut Builder, scene_on: extern "C" fn() -> i32) -> Description {
    // SAFETY: the C and Rust descriptions contain exactly ten four-byte
    // fields without padding. Hash every byte, including the packed word.
    unsafe {
        let mut desc = (*src).desc;
        let key = description_key(desc.bytes());
        if (*src).scene_set == 0 || (*src).scene_key != key {
            (*src).scene_set = 1;
            (*src).scene_key = key;
            (*src).scene_on = u8::from(scene_on() != 0);
        }
        desc.fields.apply_scene_format((*src).scene_on != 0, (*src).has_layout != 0 || (*src).package_data != 0);
        desc
    }
}

impl Object {
    /// # Safety
    /// The caller owns a cleared native texture with initialized display fields.
    #[allow(unsafe_code)]
    pub(crate) unsafe fn display_layout(dst: *mut Self) {
        // SAFETY: the display description and layout occupy disjoint fields.
        // There is no package byte or reserved swizzle data on a fresh object.
        unsafe {
            (*dst).desc.packed = packed_swizzle([2, 3, 4, 5]);
            (*dst).desc.fields.write_layout(0, &raw mut (*dst).layout);
        }
    }
}

impl TextureHost {
    /// # Safety
    /// The caller owns the guest object. Any previously live texture is
    /// readable until both synchronous retirement callbacks return.
    #[allow(unsafe_code)]
    pub(crate) unsafe fn begin(&self, dst: *mut Object) {
        const MAGIC: u32 = u32::from_le_bytes(*b"TEX\0");
        // SAFETY: check the old tag before its serial, then retire before
        // overwriting any bytes, including the padding used in snapshot keys.
        unsafe {
            if (*dst).magic == MAGIC && (*dst).serial != 0 {
                (self.remove)(dst);
                (self.released)(dst);
            }
            dst.write_bytes(0, 1);
            (*dst).magic = MAGIC;
        }
    }

    /// # Safety
    /// The caller owns the initialized texture. Each callback reads or copies
    /// the completed object synchronously, without retaining its address.
    #[allow(unsafe_code)]
    pub(crate) unsafe fn finish(&self, dst: *mut Object, publish: bool) {
        // SAFETY: publish the same serial to the live table and the renderer.
        unsafe {
            (*dst).serial = (self.serial)();
            if publish {
                (self.insert)(dst);
                (self.created)(dst);
            }
        }
    }
}

/// # Safety
/// The caller checks both guest spans and owns the output and builder during
/// this call. The host checks any stored pool pointer and package data span.
/// All callbacks borrow or copy their inputs before returning. The storage
/// callbacks return 1 for success or a host diagnostic code on failure.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_texture_init(
    dst: *mut Object,
    src: *mut Builder,
    preview: i32,
    host: &TextureHost,
) -> i32 {
    // SAFETY: no guest reference crosses the callbacks. Preserve the cached
    // scene format through the description call, then consume that decision.
    unsafe {
        host.begin(dst);
        (*dst).desc = hos_nvn_made_desc(src, host.scene_on);
        (*src).scene_set = 0;
        (*dst).pool = (*src).pool;
        (*dst).offset = (*src).offset;
        (*dst).has_layout = (*src).has_layout;
        // The layout bytes may be unset for non-packaged textures.
        core::ptr::copy(&raw const (*src).package, &raw mut (*dst).package, 1);
        let desc = (*dst).desc;
        // pkg_block_h is the signed low byte of the C description's packed word.
        desc.fields.write_layout(i32::from(desc.packed as i8), &raw mut (*dst).layout);
        let gpu = if (*dst).pool.is_null() {
            0
        } else {
            let mut base = 0;
            let status = (host.pool_base)((*dst).pool, &raw mut base);
            if status != 1 {
                return status;
            }
            base.wrapping_add_signed((*dst).offset)
        };
        (*dst).gpu = gpu;
        let data = (*src).package_data;
        if data != 0 {
            if gpu == 0 {
                return 0;
            }
            let status = (host.write_package)(gpu, data, (*dst).layout.size);
            if status != 1 {
                return status;
            }
        }
        // Preview construction assigns a serial. Publication waits for staging.
        host.finish(dst, preview == 0);
    }
    1
}

/// # Safety
/// The caller owns a checked texture through both synchronous callbacks.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_texture_finalize(dst: *mut Object, host: &TextureHost) {
    // SAFETY: finalization always notifies, with the original tag and serial.
    unsafe {
        (host.remove)(dst);
        (host.released)(dst);
        (*dst).magic = 0;
    }
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    // nvnTextureInitialize clears the whole object first. Preserve the initialized
    // representation through gpu, including packed descriptor fields and padding.
    bytes: [u8; 104],
    pool: *const c_void,
    offset: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Texture {
    key: Key,
    serial: u64,
}

const _: () = {
    assert!(size_of::<Texture>() == 128 && offset_of!(Texture, serial) == 120);
    assert!(offset_of!(Key, pool) == 104 && offset_of!(Key, offset) == 112);
};

// SAFETY: the pool pointer is an opaque identity, never dereferenced or freed by Rust.
// Only copies of the key cross threads. Ownership of guest pools stays with the host.
#[allow(unsafe_code)]
unsafe impl Sync for Key {}
// SAFETY: moving this identity does not move or access the pointed-to pool.
#[allow(unsafe_code)]
unsafe impl Send for Key {}

// Unlike a pinned snapshot, the live table copies a possibly padded object
// without reading its description. Only the serial is needed for removal.
#[repr(C)]
#[derive(Clone, Copy)]
struct LiveTexture {
    key: MaybeUninit<Key>,
    serial: u64,
}

mod registry;

#[repr(C)]
#[derive(Clone, Copy)]
struct TextureSlot {
    texture: LiveTexture,
    view: MaybeUninit<View>,
    has_view: u8,
    ok: u8,
    released: u8,
}

const _: () = {
    assert!(size_of::<TextureSlot>() == 152 && offset_of!(TextureSlot, view) == 128);
    assert!(offset_of!(TextureSlot, has_view) == 144);
};

// The renderer owns the slot and the serial index. Preserve the order in
// which release visits aliases, even when the descriptor has changed size.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_texture_store(
    slot: &mut TextureSlot,
    src: &LiveTexture,
    view: Option<&MaybeUninit<View>>,
    at_tail: i32,
) -> i32 {
    let reindex = at_tail == 0 || slot.ok == 0 || slot.texture.serial != src.serial;
    slot.texture = *src;
    slot.view = view.copied().unwrap_or_else(MaybeUninit::zeroed);
    slot.has_view = u8::from(view.is_some());
    slot.ok = 1;
    slot.released = 0;
    i32::from(reindex)
}

const SLOTS: usize = 1 << 16;
const PROBES: usize = 64;

#[repr(C, align(64))]
struct Live {
    addresses: [u64; SLOTS],
    textures: [LiveTexture; SLOTS],
}

const _: () = assert!(size_of::<LiveTexture>() == 128 && offset_of!(LiveTexture, serial) == 120);

static LIVE: RwLock<Live> = RwLock::new(Live {
    addresses: [0; SLOTS],
    textures: [LiveTexture { key: MaybeUninit::zeroed(), serial: 0 }; SLOTS],
});

fn home(gpu: u64) -> usize {
    ((gpu >> 9).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 48) as usize
}

fn probes(start: usize) -> impl Iterator<Item = usize> {
    (0..PROBES).map(move |k| (start + k) & (SLOTS - 1))
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_live_put(gpu: u64, texture: &LiveTexture) {
    let mut live = LIVE.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    let start = home(gpu);
    // The first hole wins even if a later entry has the same address.
    // A full probe run replaces its first entry.
    let i = probes(start).find(|&i| live.addresses[i] == 0 || live.addresses[i] == gpu).unwrap_or(start);
    live.addresses[i] = gpu;
    live.textures[i] = *texture;
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_live_del(gpu: u64, serial: u64) {
    let mut live = LIVE.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(i) = probes(home(gpu)).find(|&i| live.addresses[i] == gpu)
        && live.textures[i].serial == serial
    {
        live.addresses[i] = 0;
        live.textures[i].serial = 0;
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_live_at(gpu: u64, out: Option<&mut MaybeUninit<LiveTexture>>) -> i32 {
    let Some(out) = out else { return 0 };
    let live = LIVE.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    // A cleared address is a hole, not the end of the run. The public C
    // lookup also accepts zero and returns the first cleared slot's payload.
    let Some(i) = probes(home(gpu)).find(|&i| live.addresses[i] == gpu) else { return 0 };
    out.write(live.textures[i]);
    1
}

// Hash the description outside the lock. A guest can reinitialize the same transient
// target under a new serial every frame. Hash collisions still compare the entire key.
struct Pin<'a> {
    hash: u64,
    texture: &'a Texture,
}

impl PartialEq for Pin<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.texture.key == other.texture.key
    }
}
impl Eq for Pin<'_> {}

impl Hash for Pin<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash);
    }
}

// The producer and replay can keep these pointers to process exit. Like the original
// C table, this owns a permanent copy per distinct key, with no eviction or mutation.
static PINS: LazyLock<Mutex<HashSet<Pin<'static>>>> = LazyLock::new(Mutex::default);

/// # Safety
/// The guest range covers a texture, possibly copied to an odd address.
/// A nonzero serial identifies an initialized object, including its key bytes.
#[allow(unsafe_code)]
pub(crate) unsafe fn pin_target(source: *const u8, count: &AtomicUsize) -> Option<*const c_void> {
    let ptr = source.cast::<Texture>();
    // SAFETY: check the serial before borrowing any part of the key.
    if unsafe { (&raw const (*ptr).serial).read_unaligned() } == 0 {
        return None;
    }
    let copy;
    // SAFETY: only the aligned case can be borrowed directly. The pin table owns its copy.
    let texture = unsafe {
        if ptr.is_aligned() {
            &*ptr
        } else {
            copy = ptr.read_unaligned();
            &copy
        }
    };
    Some(hos_nvn_pin_texture(texture, count).cast())
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_pin_texture(source: &Texture, count: &AtomicUsize) -> *const Texture {
    let mut hasher = DefaultHasher::new();
    source.key.hash(&mut hasher);
    let hash = hasher.finish();
    let mut pins = PINS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(pin) = pins.get(&Pin { hash, texture: source }) {
        return pin.texture;
    }
    let pinned: &'static Texture = Box::leak(Box::new(*source));
    pins.insert(Pin { hash, texture: pinned });
    count.store(pins.len(), Ordering::Relaxed);
    pinned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_size_alignment_and_init_hash_once() {
        LAST_KEY.replace(None);
        HASHES.set(0);
        let mut bytes = [0; 40];
        for i in 0..1024_u32 {
            bytes[..4].copy_from_slice(&i.to_ne_bytes());
            let first = description_key(&bytes);
            assert_eq!(description_key(&bytes), first);
            assert_eq!(description_key(&bytes), first);
            bytes[39] ^= 0x80;
            let changed = description_key(&bytes);
            assert_ne!(changed, first);
            assert_eq!(description_key(&bytes), changed);
            assert_eq!(description_key(&bytes), changed);
        }
        assert_eq!(HASHES.get(), 2048);
    }

    #[test]
    fn full_probe_reads_at_most_nine_aligned_address_lines() {
        let live = LIVE.read().unwrap();
        let distinct =
            |start| probes(start).map(|i| (&raw const live.addresses[i]).addr() / 64).collect::<HashSet<_>>().len();
        assert_eq!(distinct(0), 8);
        assert_eq!(distinct(home(0x16a4000)), 9);
    }

    #[test]
    fn colliding_descriptions_remain_distinct() {
        let key = Key { bytes: [0; 104], pool: core::ptr::null(), offset: 7 };
        let a = Texture { key, serial: 1 };
        let b = Texture { key: Key { offset: 8, ..key }, serial: 1 };
        let mut pins = HashSet::new();
        assert!(pins.insert(Pin { hash: 0, texture: &a }));
        assert!(pins.insert(Pin { hash: 0, texture: &b }));
    }

    #[test]
    fn concurrent_pins_share_the_first_serial() {
        let count = AtomicUsize::new(0);
        let start = std::sync::Barrier::new(4);
        let pin = |serial| {
            let key = Key { bytes: [0; 104], pool: core::ptr::null(), offset: 7 };
            hos_nvn_pin_texture(&Texture { key, serial }, &count).addr()
        };
        let first = std::thread::scope(|scope| {
            let workers = [1, 2, 3, 4].map(|serial| {
                let (pin, start) = (&pin, &start);
                scope.spawn(move || {
                    start.wait();
                    pin(serial)
                })
            });
            let addresses = workers.map(|thread| thread.join().unwrap());
            assert_eq!(addresses, [addresses[0]; 4]);
            addresses[0]
        });
        assert_eq!(pin(5), first);
        assert_eq!(count.load(Ordering::Relaxed), 1);
    }
}
