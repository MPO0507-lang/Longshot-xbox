//! Build e0f3ccfa's addresses and the guest fields the hooks read (docs/dev/reference/hooks.md: a callback naming an
//! address belongs to the build whose table names its site; a second build's table brings its own values for these).
//! The wired pieces are native rows located in that build alone (`builds.e0f3ccfa`): the lift writes their wrappers in
//! no other build. Their adapters' copy of the values they use is `kernels/physics_native.c`'s, held to these by the
//! tests.
//! Each routine takes its arguments in the AArch64 calling convention's registers (x0 up, s0, the stack); the fields
//! are those the kits' interfaces name by meaning (docs/dev/reference/native-physics/).

// ---- the routines, run whole from their callbacks in check mode ----

/// The convex vertex set's box: `physics.vertexBox`'s function.
pub(crate) const VBOX_FN: u64 = 0x8174_6440;
/// The oriented box's world box (with the transform composition `f_8170341c` it calls): `physics.worldBox`'s.
#[cfg(test)]
pub(crate) const WORLDBOX_FN: u64 = 0x81a0_40bc;
/// The body box update of the solver's last substep: `physics.bodyBox`'s.
#[cfg(test)]
pub(crate) const BODYBOX_FN: u64 = 0x817d_9d80;
/// The contact set-up: `physics.contact`'s.
#[cfg(test)]
pub(crate) const CONTACT_FN: u64 = 0x8177_9980;
/// The EPA points' box: `physics.epaBox`'s.
pub(crate) const EPABOX_FN: u64 = 0x8170_a4e0;
/// The small convex shape's support point: `physics.support`'s.
#[cfg(test)]
pub(crate) const SUPPORT_FN: u64 = 0x8174_72e0;
/// The relative placement of two transforms: `physics.relXf`'s.
#[cfg(test)]
pub(crate) const RELXF_FN: u64 = 0x8170_36a0;
/// The triangle set-up of the narrow phase: `physics.triangle`'s.
#[cfg(test)]
pub(crate) const TRIANGLE_FN: u64 = 0x8017_1a90;
/// The EPA plane set-up (with the plane step `f_8173a830` it calls, which its kernel absorbs): `physics.epaSetup`'s.
pub(crate) const EPASETUP_FN: u64 = 0x8173_a5c0;

// ---- the module's data the kernels are given (read at each call, never pinned) ----

/// The shared initial bound (four singles): the vertex box's and the EPA box's initial corners, the body box's
/// convex vertex bound (its first three).
pub(crate) const INITIAL_BOUND: u64 = 0x83eb_0c20;
/// The cell holding the physics constants block's address (the world box's, the body box's, the support point's
/// padding block).
#[cfg(test)]
pub(crate) const CONSTANTS_CELL: u64 = 0x84ca_4680;
/// The cell holding the shape registry's table's address (the body box's shape routine by type).
#[cfg(test)]
pub(crate) const SHAPE_TABLE_CELL: u64 = 0x84ca_78c8;
/// The support point's grouping policy (four bytes, by the count's low two bits), its initial labels (16 bytes), its
/// triangle choices (8 signed bytes) and the cell holding its round block's address.
#[cfg(test)]
pub(crate) const SUPPORT_GROUPING: u64 = 0x83eb_4560;
#[cfg(test)]
pub(crate) const SUPPORT_LABELS: u64 = 0x83eb_0910;
#[cfg(test)]
pub(crate) const SUPPORT_THREE_WAY: u64 = 0x83eb_09b0;
#[cfg(test)]
pub(crate) const SUPPORT_ROUND_CELL: u64 = 0x84cb_8120;
/// The triangle set-up's unit pair (two singles, read-only data).
#[cfg(test)]
pub(crate) const TRIANGLE_UNIT: u64 = 0x83eb_0a30;
/// The EPA plane set-up's constant table (its single-precision plane's scale and factor, read-only data) and the cell
/// holding the second table's address (its double-precision plane's scale).
pub(crate) const EPASETUP_TABLE: u64 = 0x83eb_33a0;
pub(crate) const EPASETUP_TABLE_CELL: u64 = 0x84cb_e428;

/// The body box's three shape box routines, by what the registry's row names for the shape's type.
#[cfg(test)]
pub(crate) const CONVEX_BOX_FN: u64 = 0x8173_e2ac;
#[cfg(test)]
pub(crate) const SEGMENT_BOX_FN: u64 = 0x8174_bb00;

// ---- the box results (the vertex box, the world box, the EPA box): two corners of four singles ----

pub(crate) const BOX_BYTES: usize = 32;

// ---- the vertex box's arguments ----

pub(crate) const VBOX_DESCRIPTOR_X: usize = 0;
pub(crate) const VBOX_TRANSFORM_X: usize = 1;
pub(crate) const VBOX_BOX_X: usize = 2;

// ---- the world box's ----

#[cfg(test)]
pub(crate) const WORLDBOX_SHAPE_X: usize = 0;
#[cfg(test)]
pub(crate) const WORLDBOX_TRANSFORM_X: usize = 1;
#[cfg(test)]
pub(crate) const WORLDBOX_BOX_X: usize = 2;

// ---- the body box update's ----

#[cfg(test)]
pub(crate) const BODY_CONTEXT_X: usize = 0;
#[cfg(test)]
pub(crate) const BODY_MOTION_X: usize = 1;
#[cfg(test)]
pub(crate) const BODY_RECORD_X: usize = 2;
#[cfg(test)]
pub(crate) const BODY_PREVIOUS_X: usize = 3;
#[cfg(test)]
pub(crate) const BODY_BODY_X: usize = 4;
#[cfg(test)]
pub(crate) const BODY_STATE_X: usize = 5;
/// The body's bytes (all of them the routine may write).
#[cfg(test)]
pub(crate) const BODY_BYTES: usize = 192;
/// The body's flag byte (bit 3: the box inline) and its shape's address.
#[cfg(test)]
pub(crate) const BODY_INLINE: u64 = 140;
#[cfg(test)]
pub(crate) const INLINE_BIT: u8 = 1 << 3;
#[cfg(test)]
pub(crate) const BODY_SHAPE: u64 = 120;
/// The shape's type byte; the registry's row of a type (bytes) and its box routine's word in the row.
#[cfg(test)]
pub(crate) const SHAPE_TYPE: u64 = 24;
#[cfg(test)]
pub(crate) const SHAPE_ROW: u64 = 512;
#[cfg(test)]
pub(crate) const ROW_BOX_FN: u64 = 24;
/// The thread context's first stream block, the second stream's holder (its signed index byte) and entries (80 bytes
/// each; an entry's writer, whose first word is the block).
#[cfg(test)]
pub(crate) const CTX_FIRST_BLOCK: u64 = 1568;
#[cfg(test)]
pub(crate) const CTX_HOLDER: u64 = 1888;
#[cfg(test)]
pub(crate) const CTX_ENTRIES: u64 = 1896;
#[cfg(test)]
pub(crate) const HOLDER_INDEX: u64 = 677;
#[cfg(test)]
pub(crate) const ENTRY_BYTES: u64 = 80;
#[cfg(test)]
pub(crate) const ENTRY_WRITER: u64 = 32;
/// A stream block's header (32 bits: the bytes used in its low 16) and where its records start; an append's slot
/// (a call appends at most two to one block).
#[cfg(test)]
pub(crate) const BLOCK_HEADER: usize = 4;
#[cfg(test)]
pub(crate) const BLOCK_RECORDS: u64 = 32;
#[cfg(test)]
pub(crate) const APPEND_SLOT: usize = 16;

// ---- the contact set-up's ----

/// x0 bit 0: only body A moves.
#[cfg(test)]
pub(crate) const CONTACT_ONE_BODY_X: usize = 0;
#[cfg(test)]
pub(crate) const CONTACT_STEP_X: usize = 1;
#[cfg(test)]
pub(crate) const CONTACT_MANIFOLD_X: usize = 2;
#[cfg(test)]
pub(crate) const CONTACT_PAIR_X: usize = 3;
#[cfg(test)]
pub(crate) const CONTACT_MASSES_X: usize = 4;
/// w5 bits 0 and 1.
#[cfg(test)]
pub(crate) const CONTACT_SOLVER_BITS_X: usize = 5;
#[cfg(test)]
pub(crate) const CONTACT_BODY_A_X: usize = 6;
#[cfg(test)]
pub(crate) const CONTACT_BODY_B_X: usize = 7;
/// The impulse sum (s0).
#[cfg(test)]
pub(crate) const CONTACT_IMPULSE_V: usize = 0;
/// The stack arguments at entry: four bytes (8 apart), the record's size (32 bits), the record's address; their span.
#[cfg(test)]
pub(crate) const STACK_RECORD_FLAG: usize = 0x00;
#[cfg(test)]
pub(crate) const STACK_EXTRAS: usize = 0x08;
#[cfg(test)]
pub(crate) const STACK_FRICTION: usize = 0x10;
#[cfg(test)]
pub(crate) const STACK_FLAG_12: usize = 0x18;
#[cfg(test)]
pub(crate) const STACK_BLOCK_SIZE: usize = 0x20;
#[cfg(test)]
pub(crate) const STACK_OUT: usize = 0x28;
#[cfg(test)]
pub(crate) const STACK_ARGS: u64 = 0x30;
/// The manifold's point count (signed 32 bits) and its property record's address.
#[cfg(test)]
pub(crate) const MANIFOLD_COUNT: u64 = 0x58;
#[cfg(test)]
pub(crate) const MANIFOLD_REF: u64 = 0xa0;
/// The masses block's cache address; the cache rows the call writes (from +0x10: C0, C1, C2).
#[cfg(test)]
pub(crate) const MASSES_CACHE: u64 = 0x20;
#[cfg(test)]
pub(crate) const CACHE_ROWS: u64 = 0x10;
#[cfg(test)]
pub(crate) const CACHE_ROWS_BYTES: usize = 0x30;
/// One cache row's bytes (C2, written only with friction, is the last).
#[cfg(test)]
pub(crate) const CACHE_ROW: usize = 0x10;
/// The property record's flag byte.
#[cfg(test)]
pub(crate) const REF_FLAG: u64 = 0x2c;
/// The record: its header, a row per point, the friction rows, the extras block's head and its records by bit
/// (bits 0 to 4), the 8-byte tail when the extras byte is 0x20 or more.
#[cfg(test)]
pub(crate) const RECORD_HEADER: usize = 0x40;
#[cfg(test)]
pub(crate) const RECORD_ROW: usize = 0x20;
#[cfg(test)]
pub(crate) const RECORD_FRICTION: usize = 0x80;
#[cfg(test)]
pub(crate) const EXTRAS_HEAD: usize = 16;
#[cfg(test)]
pub(crate) const EXTRAS_RECORD: [usize; 5] = [16, 16, 32, 32, 32];
#[cfg(test)]
pub(crate) const EXTRAS_TAIL: usize = 8;

// ---- the EPA box's ----

pub(crate) const EPA_POINTS_X: usize = 0;
/// The point count (w1, signed).
pub(crate) const EPA_COUNT_X: usize = 1;
pub(crate) const EPA_TRANSFORM_X: usize = 2;
pub(crate) const EPA_BOX_X: usize = 3;

// ---- the support point's ----

#[cfg(test)]
pub(crate) const SUPPORT_DESCRIPTOR_X: usize = 0;
#[cfg(test)]
pub(crate) const SUPPORT_DIRECTION_X: usize = 1;
#[cfg(test)]
pub(crate) const SUPPORT_RESULT_X: usize = 2;
#[cfg(test)]
pub(crate) const SUPPORT_RESULT_BYTES: usize = 16;

// ---- the relative placement's ----

#[cfg(test)]
pub(crate) const RELXF_RESULT_X: usize = 0;
#[cfg(test)]
pub(crate) const RELXF_REFERENCE_X: usize = 1;
#[cfg(test)]
pub(crate) const RELXF_SUBJECT_X: usize = 2;
#[cfg(test)]
pub(crate) const RELXF_RESULT_BYTES: usize = 80;

// ---- the triangle set-up's ----

#[cfg(test)]
pub(crate) const TRIANGLE_WORK_X: usize = 0;
#[cfg(test)]
pub(crate) const TRIANGLE_SHAPE_X: usize = 1;
/// The shape's array displacement fields (signed 32 bits, from the field's own address): vertices, planes, marks.
#[cfg(test)]
pub(crate) const SHAPE_VERTICES: u64 = 56;
#[cfg(test)]
pub(crate) const SHAPE_PLANES: u64 = 64;
#[cfg(test)]
pub(crate) const SHAPE_MARKS: u64 = 80;
/// The arrays' bytes the call writes: four vertices, four planes, the marks from mark array +3 (bytes 3 and 7).
#[cfg(test)]
pub(crate) const VERTICES_BYTES: usize = 48;
#[cfg(test)]
pub(crate) const PLANES_BYTES: usize = 64;
#[cfg(test)]
pub(crate) const MARKS_FROM: u64 = 3;
#[cfg(test)]
pub(crate) const MARKS_BYTES: usize = 5;
/// The shape's fields the call writes: the flags, the tag, the count, the extra word (offset, bytes).
#[cfg(test)]
pub(crate) const SHAPE_WRITTEN: [(u64, u64); 4] = [(26, 2), (48, 8), (60, 4), (104, 4)];
/// The mark bytes the call writes (from the mark array).
#[cfg(test)]
pub(crate) const MARK_BYTES_WRITTEN: [u64; 2] = [3, 7];
/// The shape's fields span the call reads and writes (flags at +26 to the extra word's end at +108).
#[cfg(test)]
pub(crate) const SHAPE_FIELDS: u64 = 26;
#[cfg(test)]
pub(crate) const SHAPE_FIELDS_BYTES: usize = 82;

// ---- the EPA plane set-up's: the solver state (x0), the span of it a call reads and writes, and the fields its
// stores go to (the kit's SPEC.md section 1; offsets from the state) ----

pub(crate) const EPASETUP_STATE_X: usize = 0;
/// The span: from the threshold to the spare count's end.
pub(crate) const EPASETUP_SPAN_START: u64 = 0x68;
pub(crate) const EPASETUP_SPAN_END: u64 = 0x4de8;
/// The first face slot never used, and the face records (16 bytes, four entries of four: the link in bytes 0 and 1,
/// the vertex in byte 2).
pub(crate) const EPA_MARK: u64 = 0xd58;
pub(crate) const EPA_RECORDS: u64 = 0xd60;
/// A face's rows: its anchor and normal (16 bytes), its inverse length, distance and tolerance (singles), its path
/// byte, its snapped normal and residual (four doubles, on the double-precision path only).
pub(crate) const EPA_ANCHORS: u64 = 0x1560;
pub(crate) const EPA_NORMALS: u64 = 0x1d60;
pub(crate) const EPA_INVERSE: u64 = 0x2560;
pub(crate) const EPA_DISTANCE: u64 = 0x2760;
pub(crate) const EPA_TOLERANCE: u64 = 0x2960;
pub(crate) const EPA_PATH: u64 = 0x2b60;
pub(crate) const EPA_SNAPPED: u64 = 0x2be0;
pub(crate) const EPA_RESIDUAL: u64 = 0x3be0;
/// The spare list's head, the next list (a word a face), the spare count.
pub(crate) const EPA_HEAD: u64 = 0x4be0;
pub(crate) const EPA_NEXT: u64 = 0x4be4;
pub(crate) const EPA_SPARE: u64 = 0x4de4;
/// A retired face's distance (a very large negative single, the face no longer part of the polytope).
pub(crate) const EPA_RETIRED_DISTANCE: u32 = 0xff7f_ffee;

// ---- the stack below the stack pointer at entry the routines and their callees use (their frames, written before
// their inputs are read) ----

/// The body box update's own frame (304 bytes) and the deepest it absorbs below it, the world box's (112 bytes).
#[cfg(test)]
pub(crate) const BODYBOX_FRAME: u64 = 304 + 112;
/// The EPA plane set-up's frame (96 bytes: its saved registers); the plane step it calls has none.
pub(crate) const EPASETUP_FRAME: u64 = 0x60;
