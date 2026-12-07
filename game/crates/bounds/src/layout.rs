//! Guest layout used by the bounds hooks, build e0f3ccfa.
pub const WINDOW: u64 = 1 << 39;
pub const BOX: u64 = 0x80ba_37a0;
pub const BOUNDING_SPHERE: u64 = 0x800a_8400;
pub const SHAPE_FN: u64 = 0x835b_a2e0;
pub const MESH_BOX_FN: u64 = 0x835b_6f90;

// Spans occupied by the replaced code and the class and matrix routines which a box can absorb.
pub const BOX_CODE: &[(u64, u64)] = &[(BOX, 0x35d4), (SHAPE_FN, 12), (MESH_BOX_FN, 0x1148), (0x80ba_6d80, 0x5c)];
pub const BOUNDING_SPHERE_CODE: &[(u64, u64)] = &[(BOUNDING_SPHERE, 0x364)];

pub const DESCRIPTOR: usize = 0;
pub const RECORD: usize = 56;
pub const PALETTE: usize = 32;
pub const INDICES: usize = 32;
pub const SPHERES: usize = 64;
pub const SINGLE_INDEX: usize = 84;
pub const COUNT: usize = 88;
pub const SEVERAL: usize = 90;
pub const FRAME: u64 = 144;
pub const STACK_RESIDUE: u64 = 28;
pub const RECORD_SIZE: usize = 32;
pub const MATRIX_SIZE: usize = 64;
pub const SPHERE_SIZE: usize = 16;
pub const BOX_MODEL_BYTES: usize = 0x300;
pub const BOX_FRAME: usize = 0x300;
pub const MODEL_SHIFT_FLAG: usize = 0x2fc;
pub const MODEL_SHIFT: usize = 0x2d0;
pub const HOLDER_BYTES: usize = 0x28;
pub const MESH_RECORD_BYTES: usize = 0x5c;
pub const MESH_FLAGS: usize = 4;
pub const MESH_SELECTED: usize = 0x5b;
pub const MESH_SELECTOR: usize = 0x18;
pub const SELECTOR_INDEX: usize = 0x34;
pub const MESH_BONES: usize = 0x20;
pub const MESH_SINGLE: usize = 0x54;
pub const MODEL_MESH_COUNT: usize = 36;
pub const CLASS_SHAPE: u64 = 0x1f8;
pub const CLASS_MESH_BOX: u64 = 0x2f8;
pub const MODEL_HOLDER: u64 = 0xf8;
pub const MESH_LOCAL_BOXES: u64 = 0x38;
pub const MODEL_INDICES: usize = 0x30;
pub const MODEL_ENTRIES: usize = 0x100;
pub const MODEL_SHAPES: usize = 0x158;
pub const SHAPE_KEY: usize = 0x18;
pub const MESH_ENTRY_SIZE: usize = 0x70;
pub const MESH_MULTI: usize = 0x5a;
pub const MESH_BONE_COUNT: usize = 0x58;
// Distances below the model-box call's incoming stack top (specification 4.1).
pub const BOX_ARGUMENTS: u64 = 0x258;
pub const BOX_LOCAL: u64 = 0x98;
pub const BOX_ENTRY: u64 = 0x1f8;
pub const BOX_FINISHED: u64 = 0x1e8;
pub const BOX_CORNERS: u64 = 0x180;
pub const BOX_MODEL_KEY: u64 = 0xb8;
pub const BOX_SAVED: u64 = 96;
pub const SPHERE_SAVED: u64 = 16;
pub const LAST_PROJECTION: u64 = 48;
pub const BOX_SIZE: usize = 24;
#[cfg(feature = "fake")]
pub const ROTATION_CODE: &[(u64, u64)] = &[(0x8002_1ca0 + 0x14bc, 0x1bf0 - 0x14bc)];

#[cfg(feature = "fake")]
pub mod rotation {
    pub const THRESHOLDS: [(usize, u32); 2] = [(8, 0.005f32.to_bits()), (9, 0.03f32.to_bits())];
    pub const ROT_EPSILON: u64 = 0x83ca_3340;
    pub const ROT_EPSILON_PAGE: u64 = ROT_EPSILON & !0xfff;
    pub const ROT_PREVIOUS: usize = 0x80;
    pub const ROT_LATEST: usize = 0xb0;
    pub const ROT_OBJECT_WORD: usize = 0xdc;
    pub const ROT_FRAME_WORD: usize = 0x10c;
    /// Frame offsets and source lanes of the three words saved by the rotation step.
    pub const ROT_SPILLS: [(usize, usize); 3] = [(0x104, 8), (0xe8, 11), (0xec, 10)];
}

/// The object's bounding sphere: one stretch of the bounds update's object pass (kit `rotloops`), from the store of the
/// object's new state word to the viewer walk, and the fast paths of the three settings readers the stretch calls.
pub const OBJECT_SPHERE_CODE: &[(u64, u64)] =
    &[(0x8002_1ca0 + 0xb04, 0xeac - 0xb04), (0x8002_9010, 0x5c), (0x8002_1be0, 0x5c), (0x8002_90d0, 0x5c)];

pub mod object_sphere {
    /// The image cell holding the address of the listener method the pass expects.
    pub const LISTENER_CELL: u64 = 0x84ca_82f0;
    /// Registers at the way in: the new state word, the object record, the system record, the viewer list's end marker.
    pub const STATE: usize = 8;
    pub const OBJECT: usize = 20;
    pub const SYSTEM: usize = 21;
    pub const VIEWERS_END: usize = 23;
    /// Registers at the way out: the first viewer, and the walk's three counters with their starting values.
    pub const FIRST_VIEWER: usize = 19;
    pub const WALK: [(usize, u64); 3] = [(26, 0), (27, 1), (28, 0x7fc0_0000)];
    /// Vector registers at the way out (each written whole, the upper 96 bits zero).
    pub const RADIUS: usize = 8;
    pub const HEIGHT_REACH: usize = 10;
    pub const MARGIN: usize = 11;
    pub const ZERO: usize = 14;
    pub const CENTER_X: usize = 29;
    pub const CENTER_Z: usize = 30;
    pub const CENTER_Y: usize = 31;
    /// The x registers the rest of the routine reads after the stretch: the ones above, the record pointers that pass
    /// through it, and SP.
    pub const LIVE_X: u32 =
        1 << FIRST_VIEWER | 1 << OBJECT | 1 << SYSTEM | 1 << 22 | 1 << VIEWERS_END | 0b111 << 26 | 1 << 31;
    /// Check mode compares those and the callee-saved registers the stretch passes through untouched (x24, x25, the
    /// frame pointer).
    pub const CHECKED_X: u32 = LIVE_X | 1 << 24 | 1 << 25 | 1 << 29;
    /// The vector registers the rest of the routine reads after the stretch (compared whole).
    pub const LIVE_V: u32 =
        1 << RADIUS | 1 << HEIGHT_REACH | 1 << MARGIN | 1 << ZERO | 1 << CENTER_X | 1 << CENTER_Z | 1 << CENTER_Y;
    /// The object record's two words the pass stores.
    pub const OBJECT_STATE: u64 = 0xb8;
    pub const OBJECT_MARKS: u64 = 0x6c;
    /// The routine's frame from SP, which no record may share, and the span of it the pass stores in.
    pub const FRAME: u64 = 0x9a0;
    pub const FRAME_FIRST: usize = 0x88;
    pub const FRAME_END: usize = 0x998;
    /// The frame's working copies (offsets from SP).
    pub const HALF_HEIGHT: usize = 0x88;
    pub const ZERO_WORDS: [usize; 3] = [0x98, 0xc8, 0x12c];
    /// The centre and radius as four lanes, in three lane orders: y z r x, x y z r, z r x y.
    pub const SPHERE_YZRX: usize = 0xa0;
    pub const SPHERE_XYZR: usize = 0xb0;
    pub const SPHERE_ZRXY: usize = 0xd0;
    pub const FAR_REACH_SQ: usize = 0xe4;
    pub const BIAS: usize = 0xe8;
    pub const GROUND_REACH: usize = 0xec;
    pub const CENTER_Z_WORD: usize = 0x104;
    pub const ONE_WORD: usize = 0x120;
    /// Each centre coordinate four times: z, y, x.
    pub const SPLAT_ZYX: usize = 0x130;
    /// Each centre coordinate followed by twelve zero bytes: x, y, z.
    pub const SINGLE_XYZ: usize = 0x170;
    /// The centre, the radius, then the centre's x and y again.
    pub const SPHERE_SIX: usize = 0x980;
}
