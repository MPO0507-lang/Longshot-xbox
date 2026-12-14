//! NVN storage format to VkFormat. The Vulkan device owns capability queries.
//! The portable pipeline tests check these numeric IDs against the renderer's
//! named constants, including the formats that must remain unsupported.

use crate::layout::{Desc, Format, astc, format};
use core::mem::{MaybeUninit, offset_of};

#[repr(C)]
struct VkFormatInfo {
    vk: u32,
    decode: u8,
    width: u8,
    height: u8,
    pad: u8,
}

const _: () = assert!(size_of::<VkFormatInfo>() == 8);

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_format(
    id: i32,
    maintenance5: i32,
    astc_native: extern "C" fn() -> i32,
    r5g5b5a1_sampled: extern "C" fn() -> i32,
) -> VkFormatInfo {
    if let Some(block) = astc(id) {
        let srgb = id >= 0x87;
        let native = astc_native() != 0;
        let vk = if native {
            // Vulkan orders the 14 ASTC sizes in consecutive UNORM/sRGB pairs.
            157 + 2 * ((id as u32 - 0x79) % 14) + u32::from(srgb)
        } else if srgb {
            43 // R8G8B8A8_SRGB
        } else {
            37 // R8G8B8A8_UNORM
        };
        return VkFormatInfo {
            vk,
            decode: u8::from(!native),
            width: block.width as u8,
            height: block.height as u8,
            pad: 0,
        };
    }
    let vk = match id {
        // RGB5 and RGB5A1 have red in the low bits. The sampled view
        // swaps red and blue only without the matching maintenance5 format.
        0x3a | 0x3b if maintenance5 != 0 => 1_000_470_000, // A1B5G5R5_UNORM_PACK16
        0x98 if r5g5b5a1_sampled() != 0 => 6,              // A1BGR5 to R5G5B5A1_UNORM_PACK16
        _ => fixed_format(id),
    };
    // These dimensions describe ASTC decoding only. The storage layout
    // supplies the physical block dimensions of BC textures separately.
    VkFormatInfo { vk, decode: 0, width: 1, height: 1, pad: 0 }
}

#[derive(Default)]
#[repr(C)]
struct BufferView {
    size: u64,
    range: u64,
    vk: u32,
}

const _: () = assert!(size_of::<BufferView>() == 24 && offset_of!(BufferView, vk) == 16);

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_buffer_view(
    id: i32,
    width: u32,
    limit: u32,
    maintenance5: i32,
    astc_native: extern "C" fn() -> i32,
    r5g5b5a1_sampled: extern "C" fn() -> i32,
) -> BufferView {
    let image = hos_nvn_replay_format(id, maintenance5, astc_native, r5g5b5a1_sampled);
    if image.vk == 0 {
        return BufferView::default();
    }
    // Texel buffers use guest bytes, without RGB image widening. Storage
    // writes cover the full binding even when only a prefix is viewable.
    let bytes = u64::from(storage_block(id, &image).bytes);
    let width = width.max(1);
    BufferView { size: u64::from(width) * bytes, range: u64::from(width.min(limit)) * bytes, vk: image.vk }
}

fn storage_block(id: i32, image: &VkFormatInfo) -> Format {
    if image.width > 1 {
        Format { bytes: 16, width: image.width.into(), height: image.height.into() }
    } else {
        format(id)
    }
}

#[repr(C)]
struct StorageInput {
    gpu: u64,
    tile_h: u32,
    tile_d: u32,
    astc_native: extern "C" fn() -> i32,
    r5g5b5a1_sampled: extern "C" fn() -> i32,
}

#[repr(C)]
struct StorageKey {
    gpu: u64,
    target: u32,
    width: u32,
    height: u32,
    depth: u32,
    levels: u32,
    samples: u32,
    layout: u32,
    class: u32,
}

#[derive(Default)]
#[repr(C)]
struct StorageFormat {
    vk: u32,
    decode: u8,
    bw: u8,
    bh: u8,
    bpb: u8,
}

const _: () = {
    assert!(offset_of!(StorageInput, astc_native) == 16);
    assert!(size_of::<StorageKey>() == 40 && offset_of!(StorageKey, class) == 36);
    assert!(size_of::<StorageFormat>() == 8);
};

fn linear_twin(vk: u32) -> u32 {
    match vk {
        43 => 37,                              // RGBA8
        50 => 44,                              // BGRA8
        132 | 134 | 136 | 138 | 146 => vk - 1, // BC
        157..=184 => (vk - 1) | 1,             // ASTC, UNORM first
        _ => vk,
    }
}

fn depth_or_stencil(vk: u32) -> bool {
    matches!(vk, 124..=127 | 129 | 130)
}

#[repr(C)]
struct ViewDefaults {
    storage: [u8; 256],
    pack: [[u8; 6]; 5],
}

// Only after the device rejects storage images of the linear format.
// Compressed formats bind a block as one integer texel of matching size.
const fn storage_fallback(vk: u8) -> u8 {
    match vk {
        10 => 13,                               // R8_UINT
        17 | 71 => 74,                          // R16_UINT
        38 | 44 | 64 | 122 | 123 => 98,         // R32_UINT
        91 | 92 | 131 | 133 | 139 | 140 => 101, // RG32_UINT
        135 | 137 | 141..=145 => 107,           // RGBA32_UINT
        _ => vk,
    }
}

#[allow(unsafe_code)]
#[unsafe(export_name = "hos_nvn_replay_view_defaults")]
static VIEW_DEFAULTS: ViewDefaults = {
    assert!(size_of::<ViewDefaults>() == 286 && offset_of!(ViewDefaults, pack) == 256);
    let mut storage = [0; 256];
    let mut i = 0;
    while i < storage.len() {
        storage[i] = storage_fallback(i as u8);
        i += 1;
    }
    // The guest swizzle addresses ZERO, ONE, R, G, B, A in that order.
    // On the replacement's RGBA image, missing color reads zero, alpha one.
    let [zero, one, r, g, b, a] = [1, 2, 3, 4, 5, 6]; // VkComponentSwizzle
    let pack = [
        [zero, one, zero, zero, zero, one],
        [zero, one, r, zero, zero, one],
        [zero, one, r, g, zero, one],
        [zero, one, r, g, b, one],
        [zero, one, r, g, b, a],
    ];
    ViewDefaults { storage, pack }
};

// RGB images use the equivalent RGBA format. The original byte width
// determines whether a raw view can hold one block of a BC volume.
fn widened(vk: u32) -> (u32, u32) {
    match vk {
        23 | 24 | 27 | 28 => (vk + 14, 3),
        84 | 85 | 88..=90 => (vk + 7, 6),
        104..=106 => (vk + 3, 12),
        _ => (vk, 0),
    }
}

#[repr(C)]
struct ImageStorage {
    vk: u32,
    widened_from: u32,
    alpha: u32,
}

const _: () = {
    assert!(size_of::<ImageStorage>() == 12);
    assert!(offset_of!(ImageStorage, widened_from) == 4 && offset_of!(ImageStorage, alpha) == 8);
};

// The caller already resolved device-dependent NVN formats. Preserve the
// source type for alpha before converting RGB to its RGBA storage format.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_image_storage(source: u32, decoded_astc: i32) -> ImageStorage {
    let (vk, widened_from) = widened(source);
    let vk = if depth_or_stencil(vk) {
        vk
    } else if decoded_astc != 0 {
        37 // RGBA8_UNORM
    } else {
        linear_twin(vk)
    };
    // Alpha one in the original component encoding (#923). The uploader
    // appends the low one, two or four bytes to each widened texel.
    let alpha = match source {
        24 => 0x7f,                         // RGB8_SNORM
        27 | 28 | 88 | 89 | 104 | 105 => 1, // RGB integer
        84 => 0xffff,                       // RGB16_UNORM
        85 => 0x7fff,                       // RGB16_SNORM
        90 => 0x3c00,                       // RGB16_SFLOAT
        106 => 0x3f80_0000,                 // RGB32_SFLOAT
        _ => 0xff,                          // RGB8_UNORM, unused for other formats
    };
    ImageStorage { vk, widened_from, alpha }
}

#[repr(C)]
struct ViewSource {
    astc_native: extern "C" fn() -> i32,
    r5g5b5a1_sampled: extern "C" fn() -> i32,
    image: u32,
    texture: i32,
    decoded: u8,
    bc: u8,
    attachment: u8,
    storage: u8,
    pipeline: u8,
}

#[derive(Default)]
#[repr(C)]
struct ViewChoice {
    vk: u32,
    widened_from: u32,
}

const _: () = {
    assert!(size_of::<ViewSource>() == 32 && offset_of!(ViewSource, pipeline) == 28);
    assert!(size_of::<ViewChoice>() == 8);
};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_view_format(src: &ViewSource, view: i32, maintenance5: i32) -> ViewChoice {
    let resolve = |id| hos_nvn_replay_format(id, maintenance5, src.astc_native, src.r5g5b5a1_sampled);
    let (image, decoded, requested) = if src.pipeline != 0 {
        // HKSTATE2 stores NVN identifiers. Reconstruct the image on this
        // device and reuse the format decision for a matching view.
        let tex = resolve(src.texture);
        if tex.vk == 0 {
            return ViewChoice::default();
        }
        let requested = if src.texture == view { tex.vk } else { resolve(view).vk };
        (linear_twin(widened(tex.vk).0), tex.decode != 0, requested)
    } else {
        (src.image, src.decoded != 0, resolve(view).vk)
    };
    let (mut vk, widened_from) = widened(requested);
    if decoded {
        vk = if (0x87..=0x94).contains(&view) { 43 } else { 37 };
    } else if depth_or_stencil(image) || vk == 0 {
        vk = image;
    }
    if src.bc != 0 {
        // ASTC kept as BC is sampled only. Gray BC5 stores alpha in G.
        if src.attachment != 0 || src.storage != 0 {
            return ViewChoice::default();
        }
        let srgb = u32::from(vk == 43);
        vk = match linear_twin(image) {
            145 => 145 + srgb, // BC7
            133 => 133 + srgb, // BC1 RGBA
            141 => 141,        // BC5
            _ => 137 + srgb,   // BC3
        };
    }
    if src.attachment != 0 && matches!(vk, 131..=146 | 157..=184) {
        return ViewChoice::default();
    }
    ViewChoice { vk, widened_from }
}

// Keep linear and sRGB twins in one class, but never confuse a decoded
// ASTC texture with a native one or a ten-bit HDR window with RGBA8.
fn storage_class(id: i32, image: &VkFormatInfo, bytes: u32) -> u32 {
    if image.decode != 0 {
        return 0x30000 | ((id as u32 - 0x79) % 14);
    }
    let vk = image.vk;
    match vk {
        _ if depth_or_stencil(vk) => 0x10000 | vk,
        131..=146 | 157..=184 => 0x20000 | linear_twin(vk),
        64 => 0x40200 | bytes,                               // A2B10G10R10_UNORM_PACK32
        _ if matches!(bytes, 3 | 6 | 12) => 0x40100 | bytes, // widened RGB
        _ => 0x40000 | bytes,
    }
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_replay_texture_key(
    d: &Desc,
    src: &StorageInput,
    maintenance5: i32,
    out: &mut MaybeUninit<StorageKey>,
) -> StorageFormat {
    let image = hos_nvn_replay_format(d.format, maintenance5, src.astc_native, src.r5g5b5a1_sampled);
    if image.vk == 0 {
        return StorageFormat::default();
    }
    let block = storage_block(d.format, &image);
    let layout = if d.flags & 0x50 != 0 { 0x8000_0000 | d.pitch(block) } else { src.tile_h | (src.tile_d << 4) };
    // Cubes alias arrays of faces. A rectangle aliases a single 2D layer.
    // Multisampled targets retain their distinct type.
    let (target, depth) = match d.target {
        1 | 7 => (1, 1),
        8 => (4, 6),
        9 => (4, d.depth),
        _ => (d.target as u32, d.depth),
    };
    out.write(StorageKey {
        gpu: src.gpu,
        target,
        width: d.width,
        height: d.height,
        depth,
        levels: d.levels.max(1),
        samples: d.samples.max(1) as u32,
        layout,
        class: storage_class(d.format, &image, block.bytes),
    });
    StorageFormat {
        vk: image.vk,
        decode: image.decode,
        bw: block.width as u8,
        bh: block.height as u8,
        bpb: block.bytes as u8,
    }
}

fn fixed_format(id: i32) -> u32 {
    match id {
        0x01 => 9,             // R8 to R8_UNORM
        0x02 => 10,            // R8SN to R8_SNORM
        0x03 => 13,            // R8UI to R8_UINT
        0x04 => 14,            // R8I to R8_SINT
        0x05 => 76,            // R16F to R16_SFLOAT
        0x06 => 70,            // R16 to R16_UNORM
        0x07 => 71,            // R16SN to R16_SNORM
        0x08 => 74,            // R16UI to R16_UINT
        0x09 => 75,            // R16I to R16_SINT
        0x0a => 100,           // R32F to R32_SFLOAT
        0x0b => 98,            // R32UI to R32_UINT
        0x0c => 99,            // R32I to R32_SINT
        0x0d => 16,            // RG8 to R8G8_UNORM
        0x0e => 17,            // RG8SN to R8G8_SNORM
        0x0f => 20,            // RG8UI to R8G8_UINT
        0x10 => 21,            // RG8I to R8G8_SINT
        0x11 => 83,            // RG16F to R16G16_SFLOAT
        0x12 => 77,            // RG16 to R16G16_UNORM
        0x13 => 78,            // RG16SN to R16G16_SNORM
        0x14 => 81,            // RG16UI to R16G16_UINT
        0x15 => 82,            // RG16I to R16G16_SINT
        0x16 => 103,           // RG32F to R32G32_SFLOAT
        0x17 => 101,           // RG32UI to R32G32_UINT
        0x18 => 102,           // RG32I to R32G32_SINT
        0x19 => 23,            // RGB8 to R8G8B8_UNORM
        0x1a => 24,            // RGB8SN to R8G8B8_SNORM
        0x1b => 27,            // RGB8UI to R8G8B8_UINT
        0x1c => 28,            // RGB8I to R8G8B8_SINT
        0x22 => 106,           // RGB32F to R32G32B32_SFLOAT
        0x25 | 0x6d => 37,     // RGBA8 and RGBX8 to R8G8B8A8_UNORM
        0x26 | 0x6e => 38,     // RGBA8SN and RGBX8SN to R8G8B8A8_SNORM
        0x27 | 0x6f => 41,     // RGBA8UI and RGBX8UI to R8G8B8A8_UINT
        0x28 | 0x70 => 42,     // RGBA8I and RGBX8I to R8G8B8A8_SINT
        0x29 | 0x71 => 97,     // RGBA16F and RGBX16F to R16G16B16A16_SFLOAT
        0x2a | 0x72 => 91,     // RGBA16 and RGBX16 to R16G16B16A16_UNORM
        0x2b | 0x73 => 92,     // RGBA16SN and RGBX16SN to R16G16B16A16_SNORM
        0x2c | 0x74 => 95,     // RGBA16UI and RGBX16UI to R16G16B16A16_UINT
        0x2d | 0x75 => 96,     // RGBA16I and RGBX16I to R16G16B16A16_SINT
        0x2e | 0x76 => 109,    // RGBA32F and RGBX32F to R32G32B32A32_SFLOAT
        0x2f | 0x77 => 107,    // RGBA32UI and RGBX32UI to R32G32B32A32_UINT
        0x30 | 0x78 => 108,    // RGBA32I and RGBX32I to R32G32B32A32_SINT
        0x31 => 127,           // STENCIL8 to S8_UINT
        0x32 => 124,           // DEPTH16 to D16_UNORM
        0x33 => 125,           // DEPTH24 to X8_D24_UNORM_PACK32
        0x34 => 126,           // DEPTH32F to D32_SFLOAT
        0x35 => 129,           // DEPTH24_STENCIL8 to D24_UNORM_S8_UINT
        0x36 => 130,           // DEPTH32F_STENCIL8 to D32_SFLOAT_S8_UINT
        0x37 | 0x38 => 43,     // RGBX8_SRGB and RGBA8_SRGB to R8G8B8A8_SRGB
        0x39 => 1_000_340_001, // RGBA4 to A4B4G4R4_UNORM_PACK16
        0x3a | 0x3b => 8,      // RGB5 and RGB5A1 to A1R5G5B5_UNORM_PACK16
        0x3c => 5,             // RGB565 to B5G6R5_UNORM_PACK16
        0x3d => 64,            // RGB10A2 to A2B10G10R10_UNORM_PACK32
        0x3e => 68,            // RGB10A2UI to A2B10G10R10_UINT_PACK32
        0x3f => 122,           // R11G11B10F to B10G11R11_UFLOAT_PACK32
        0x40 => 123,           // RGB9E5F to E5B9G9R9_UFLOAT_PACK32
        0x42 => 133,           // RGBA_DXT1 to BC1_RGBA_UNORM_BLOCK
        0x43 => 135,           // RGBA_DXT3 to BC2_UNORM_BLOCK
        0x44 => 137,           // RGBA_DXT5 to BC3_UNORM_BLOCK
        0x46 => 134,           // RGBA_DXT1_SRGB to BC1_RGBA_SRGB_BLOCK
        0x47 => 136,           // RGBA_DXT3_SRGB to BC2_SRGB_BLOCK
        0x48 => 138,           // RGBA_DXT5_SRGB to BC3_SRGB_BLOCK
        0x49 => 139,           // RGTC1_UNORM to BC4_UNORM_BLOCK
        0x4a => 140,           // RGTC1_SNORM to BC4_SNORM_BLOCK
        0x4b => 141,           // RGTC2_UNORM to BC5_UNORM_BLOCK
        0x4c => 142,           // RGTC2_SNORM to BC5_SNORM_BLOCK
        0x4d => 145,           // BPTC_UNORM to BC7_UNORM_BLOCK
        0x4e => 146,           // BPTC_UNORM_SRGB to BC7_SRGB_BLOCK
        0x4f => 144,           // BPTC_SFLOAT to BC6H_SFLOAT_BLOCK
        0x50 => 143,           // BPTC_UFLOAT to BC6H_UFLOAT_BLOCK
        0x95 => 4,             // BGR565 to R5G6B5_UNORM_PACK16
        0x96 | 0x97 => 8,      // BGR5 and BGR5A1 to A1R5G5B5_UNORM_PACK16
        0x99 | 0x9a => 44,     // BGRX8 and BGRA8 to B8G8R8A8_UNORM
        0x9b | 0x9c => 50,     // BGRX8_SRGB and BGRA8_SRGB to B8G8R8A8_SRGB
        _ => 0,
    }
}
