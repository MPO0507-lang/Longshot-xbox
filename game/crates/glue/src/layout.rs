//! Entry addresses, arguments and physics layouts for build e0f3ccfa.

/// Box transform entry.
pub const BOX_TRANSFORM: u64 = 0x8082_5860;
/// First matrix-to-quaternion entry.
pub const MATRIX_QUAT: u64 = 0x801c_0d7c;
/// Second matrix-to-quaternion entry, with the same ABI.
pub const MATRIX_QUAT_COPY: u64 = 0x804f_8990;
/// QsTransform point entry.
pub const QS_POINT: u64 = 0x8017_1890;

// The routines' code, in bytes: the lift's function table (its gen/functions.txt, `<entry> <instructions> <unit>`)
// gives each entry's instruction count, four bytes each. Each routine is a leaf that calls nothing (the leaves' SPEC),
// so a piece's code is its routine alone.
/// The box transform's code (143 instructions).
pub const BOX_TRANSFORM_CODE: u64 = 143 * 4;
/// The first matrix-to-quaternion entry's code (67 instructions).
pub const MATRIX_QUAT_CODE: u64 = 67 * 4;
/// The second matrix-to-quaternion entry's code (67 instructions).
pub const MATRIX_QUAT_COPY_CODE: u64 = 67 * 4;
/// The QsTransform point entry's code (36 instructions).
pub const QS_POINT_CODE: u64 = 36 * 4;

pub const ARG_0: usize = 0;
pub const ARG_1: usize = 1;
pub const ARG_2: usize = 2;

/// Slot pointing to the game's vector constants.
pub const CONSTANTS_PTR: u64 = 0x84ca_4680;
/// Bias pair in the vector constants.
pub const BIAS: u64 = 0x50;
/// Half pair in the vector constants.
pub const HALF: u64 = 0x150;
/// Two binary32 values.
pub const PAIR_BYTES: u64 = 8;
/// A four-lane point or quaternion.
pub const VECTOR_BYTES: usize = 16;
/// A rotation matrix with three padded columns.
pub const MATRIX_BYTES: u64 = 48;
/// Translation, quaternion, and scale.
pub const QS_TRANSFORM_BYTES: u64 = 48;
/// Three columns, translation, and offset in the box transform.
pub const BOX_TRANSFORM_BYTES: u64 = 0x4c;
/// The minimum and maximum corners.
pub const BOX_BYTES: usize = 32;

/// The routine that files the world's bodies for the frame: its item walk and its pair loop (kit `loops`).
pub mod loops {
    /// The routine's entry.
    pub const FILE_BODIES: u64 = 0x806b_0e80;
    /// The routine's code (1,746 instructions in the lift's function table). The pair loop calls nothing; the whole
    /// routine is the piece's code, so a patch anywhere in it (its set-up of the loop's registers included) leaves the
    /// loop translated.
    pub const FILE_BODIES_CODE: u64 = 1746 * 4;

    // The registers at the pair loop's two heads.
    /// The world.
    pub const OWNER: usize = 19;
    /// The frame record: the current layer is kept below it.
    pub const FRAME_POINTER: usize = 29;
    /// The element list's cell of the element visited next.
    pub const CELL: usize = 8;
    /// The bytes of the cells left, this one included (8 a cell).
    pub const CELL_BYTES: usize = 9;
    /// The layer (selects the lane block while the current layer is below 4).
    pub const LAYER: usize = 7;
    /// The first value of a pair node's first double word.
    pub const PAIR_SEED: usize = 28;
    /// The one-count loop's lane count (signed: negative visits no lane).
    pub const LANE_COUNT: usize = 18;
    /// The other loop's first lane mask; lane `j`'s is the register after it by `j` (bit 0 clear: visited).
    pub const LANE_MASKS: usize = 10;
    /// Lanes in a lane block.
    pub const LANES: usize = 8;
    /// The current layer's double word, below the frame record.
    pub const CURRENT_LAYER_BELOW_FRAME: u64 = 0x30;
    /// A cell of the element list.
    pub const CELL_STRIDE: u64 = 8;

    // What the pair loop writes, for check mode's list of regions: the world's pool and its pair list.
    /// The world's pool cell: the address of a double word holding the pool's address.
    pub const POOL_CELL: u64 = 0x80;
    /// The pool's pair count (signed word); its capacity is the word after it.
    pub const PAIR_COUNT: u64 = 0x30;
    /// The pool's pair slot array's address.
    pub const PAIR_SLOTS: u64 = 0x38;
    /// The pool's first free pair node.
    pub const PAIR_FREE: u64 = 0x40;
    /// A pair node, and a pair slot.
    pub const PAIR_NODE: u64 = 8;

    // The registers at the item walk's head (the walk is unwired: no site row).
    /// The entry visited next.
    pub const ENTRY: usize = 16;
    /// The entries left, this one included.
    pub const COUNT: usize = 15;
    /// The first list header.
    pub const SLOTS: usize = 10;
    /// The bytes between list headers.
    pub const SLOT_STRIDE: usize = 26;
    /// The paired object's cell is this register plus 8 times [`OTHER_INDEX`].
    pub const OTHER_BASE: usize = 11;
    /// See [`OTHER_BASE`].
    pub const OTHER_INDEX: usize = 8;
    /// The id put second in the second pair.
    pub const SELF_ID: usize = 20;
    /// The id an idle record receives.
    pub const IDLE_ID: usize = 21;
    /// The style used for a record's style byte 0xff.
    pub const STYLE_DEFAULT: usize = 27;
    /// An item's code.
    pub const ITEM_CODE: usize = 25;
    /// The first value of an item's third double word.
    pub const ITEM_SEED: usize = 23;
    /// Bit 0 clear: each active record files the second pair too.
    pub const SECOND_PAIR: usize = 14;
}

pub mod damping {
    // Live registers at the site reached after the two power calls.
    pub const VELOCITY: usize = 19;
    pub const SETTINGS: usize = 20;
    pub const BLEND_MODE: usize = 21;
    pub const WEIGHT: usize = 22;
    pub const POSITION: usize = 23;
    pub const PREVIOUS: usize = 24;
    pub const COUNT: usize = 25;
    pub const FRAME_POINTER: usize = 29;
    pub const STACK: usize = 31;
    pub const POWER_A: usize = 8;
    pub const POWER_B: usize = 0;
    pub const TIME_EXPONENT: usize = 9;
    pub const RESTORED_ANCHOR_X: usize = 12;
    pub const ANCHOR_X: usize = 13;
    pub const ONE: usize = 15;
    pub const UNIT_BITS: u32 = 1.0_f32.to_bits();

    /// Mode bits selecting the blended damping computation.
    pub const BLEND: u32 = 0x60;
    /// The stride of all four particle arrays.
    pub const RECORD: u64 = 16;
    /// Reserved scratch for calls below the current frame.
    pub const SCRATCH_BELOW_FRAME: u64 = 4096;
    /// Current frame size, including the saved caller registers.
    pub const FRAME: usize = 400;
    /// The initial frame bytes containing the inputs to the damping kernel.
    pub const FRAME_VALUES: u64 = 32;
    pub const RADIUS_FLOOR: usize = 12;
    pub const INV_STEP: usize = 16;
    pub const NEG_STRENGTH: usize = 20;
    pub const ANCHOR_Z: usize = 24;
    pub const ANCHOR_Y: usize = 28;
    /// The range of settings read by the kernel begins here.
    pub const SETTINGS_FIRST: u64 = 28;
    /// The length of the settings range read by the kernel.
    pub const SETTINGS_BYTES: u64 = 52;
}
