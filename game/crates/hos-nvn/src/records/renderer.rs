//! NVN descriptor reuse and image shapes.

use crate::layout::Desc;

type Generations = [u64; 8];

const REBUILD: u32 = 0;
const UNIFORMS_ONLY: u32 = 1;
const MATCH: u32 = 2;

// C++ owns the translator's six lists. Only their totals and binding
// properties cross the ABI, once per complete program.
#[repr(C)]
struct DescriptorFacts {
    buffers: u64,
    images: u64,
    views: u64,
    stages: u64,
    stage_mask: u32,
    max_bank: u32,
    global_bounds: u8,
    writes: u8,
    miss_log: u8,
    sim_turf: u8,
    computed_handle: u8,
    storage_image: u8,
}

const _: () = {
    assert!(size_of::<DescriptorFacts>() == 48);
    assert!(core::mem::offset_of!(DescriptorFacts, stage_mask) == 32);
    assert!(core::mem::offset_of!(DescriptorFacts, storage_image) == 45);
};

// A uniform-only refresh cannot change a resource binding. C0 through C2
// are the driver banks. Higher indices can depend on the updated uniforms.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_desc_plan(f: &DescriptorFacts, packed: &mut u64) -> u32 {
    const GRAPHICS: u32 = 0xff & !(1 << 5);
    const LIMIT: u64 = 1 << 21;
    let safe = f.stages <= 8
        && f.stage_mask & !GRAPHICS == 0
        && f.max_bank < 3
        && f.global_bounds == 0
        && f.writes == 0
        && f.miss_log == 0
        && f.sim_turf == 0
        && f.computed_handle == 0
        && f.storage_image == 0;
    // The sentinel can also be the packed answer at three maximum counts.
    // Return safety independently so even uncached builds get the right answer.
    *packed = if (f.buffers | f.images | f.views) < LIMIT {
        f.buffers | (f.images << 21) | (f.views << 42) | (u64::from(safe) << 63)
    } else {
        u64::MAX
    };
    u32::from(safe)
}

// Only stages in the previous build matter. Compute cannot reuse the graphics
// bindings. Unknown uniform stamps still permit a refresh of every uniform.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_desc_stages(
    stage_mask: u32,
    old_tex: &Generations,
    old_ssbo: &Generations,
    old_ubo: &Generations,
    tex: &Generations,
    ssbo: &Generations,
    ubo: Option<&Generations>,
) -> u32 {
    let mut mask = stage_mask as u8;
    if mask & (1 << 5) != 0 {
        return REBUILD;
    }
    let mut uniforms = ubo;
    while mask != 0 {
        let stage = mask.trailing_zeros() as usize;
        if old_tex[stage] != tex[stage] || old_ssbo[stage] != ssbo[stage] {
            return REBUILD;
        }
        uniforms = uniforms.filter(|now| old_ubo[stage] == now[stage]);
        mask &= mask - 1;
    }
    if uniforms.is_some() { MATCH } else { UNIFORMS_ONLY }
}

#[repr(C)]
struct ImageShape {
    r#type: u32,
    width: u32,
    height: u32,
    depth: u32,
    layers: u32,
    levels: u32,
}

const _: () = assert!(size_of::<ImageShape>() == 24 && core::mem::offset_of!(ImageShape, levels) == 20);

// The storage layout already counts faces and interprets 1D array height
// as a layer count. Image creation also requires at least one complete cube.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_image_shape(d: &Desc) -> ImageShape {
    let (height, extent, layered) = d.shape();
    let width = d.width.max(1);
    let height = height.max(1);
    let depth = if layered { 1 } else { extent };
    let layers = match d.target {
        9 => extent.max(6),
        _ if layered => extent,
        _ => 1,
    };
    let r#type = match d.target {
        0 | 3 => 0, // VK_IMAGE_TYPE_1D
        2 => 2,     // VK_IMAGE_TYPE_3D
        _ => 1,     // VK_IMAGE_TYPE_2D
    };
    let max_levels = if d.flags & 0x50 != 0 { 1 } else { 1 + width.max(height).max(depth).ilog2() };
    let levels = d.levels.clamp(1, max_levels);
    ImageShape { r#type, width, height, depth, layers, levels }
}
