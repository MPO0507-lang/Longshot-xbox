//! What the core's callbacks on the rendering sites read (crate::render): the registers each site's instruction left
//! its values in, and the 3D's resolution object's fields (`f_831f3200`'s object).

/// `render.sceneFormat` (in place of `mov w9, #0x1a`) and `dynres.fixedScale` (in place of `mov w9, #0x3f800000`):
/// the value the instruction set is w9.
pub const PICKED_REG: usize = 9;
/// `render.fixedScaleApply` and `render.fixedScaleFlags`: the 3D's resolution object is x20.
pub const RES_OBJECT_REG: usize = 20;
/// `render.fixedScaleApply`: the recompute asked for (w8, ORed into the flags, +0xe2c in 1.1.1), and `render.fixedScaleFlags`: the
/// override flags loaded from +0xe20 (x8).
pub const RES_FLAGS_REG: usize = 8;

/// The scene buffer's formats `f_80672260` picks from: RGBA16F (44) and the shipped R11G11B10F (26).
pub const SCENE_RGBA16F: u64 = 0x2c;
/// R11G11B10F: the format the site's `mov` sets.
pub const SCENE_R11G11B10F: u64 = 0x1a;

/// The recompute bit of w8 (the flags' bit 3): the 3D's scale is made again (now = scale * factor / base).
pub const RECOMPUTE: u64 = 1 << 3;
/// The override flags' bits 3 and 4 (+0xe20): a hardcoded 0.75 and 0.5 in place of the scale.
pub const HARDCODED_SCALES: u64 = 0x18;

/// `render.fixedScaleApply`'s fields (its row's `fields`, by name; 1.1.1's offsets in brackets): the 3D's scale the
/// object holds now (+0xe5c), a float.
pub const SCALE_NOW: &str = "scaleNow";
/// The divisor of the recompute (+0xe50), a float.
pub const SCALE_BASE: &str = "scaleBase";
/// The factor of the recompute (+0xe58), a float.
pub const SCALE_FACTOR: &str = "scaleFactor";
