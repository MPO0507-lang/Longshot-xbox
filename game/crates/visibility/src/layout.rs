/// The box-against-view test's entry in build e0f3ccfa, for running the lift in check mode. A harness that places
/// the site in another build must check that the site resolved to this address first.
pub(crate) const BOX_TEST: u64 = 0x8002_9240;

#[cfg(feature = "fake")]
pub(crate) const VOLUME_ARG: usize = 0;
#[cfg(feature = "fake")]
pub(crate) const BOX_ARG: usize = 1;
#[cfg(feature = "fake")]
pub(crate) const VISIBLE_RESULT: usize = 0;

/// Callers keep values in v16 through v19 across this leaf. Check mode compares both halves.
#[cfg(feature = "fake")]
pub(crate) const CARRIED_VECTORS: u32 = 0b1111 << 16;

/// One corner of a box, four floats: the volume's `Vmin` at its start and `Vmax` after it; the model's `Bmin`, then
/// `Bmax`.
#[cfg(feature = "fake")]
pub(crate) const CORNER_BYTES: usize = 0x10;
#[cfg(feature = "fake")]
pub(crate) const FIRST_PLANE: u64 = 0x20;
#[cfg(feature = "fake")]
pub(crate) const FIRST_PLANE_END: u64 = 0x34;
#[cfg(feature = "fake")]
pub(crate) const PLANE_STRIDE: u64 = 0x20;
#[cfg(feature = "fake")]
pub(crate) const PLANE_COUNT: usize = 0xe0;
/// Nonzero when the volume's box is tested.
#[cfg(feature = "fake")]
pub(crate) const BOX_WORD: usize = 0xe4;
#[cfg(feature = "fake")]
pub(crate) const VOLUME_BYTES: u64 = 0xe8;
#[cfg(feature = "fake")]
pub(crate) const BOX_BYTES: u64 = 0x20;

/// The most planes the hook takes. A call with more runs lifted from the plane past this one.
#[cfg(feature = "fake")]
pub(crate) const MAX_PLANES: u64 = 64;

// ---- the per-model visibility job's occlusion stretches (build e0f3ccfa; the `visibility.occ*` rows of
// game/sites/sites.toml) ----

/// The per-model visibility job's entry.
pub(crate) const OCC_JOB: u64 = 0x8009_bb80;
/// The box loop's code, from its way in to its way out (the job's offsets), and the box test it calls, whose work its
/// kernel absorbs: a patch of any of it makes the hook stand aside.
pub(crate) const OCC_BOXES_CODE: [(u64, u64); 2] = [(OCC_JOB + 0x4db0, 0x5eec - 0x4db0), (BOX_TEST, BOX_TEST_BYTES)];
/// The frame records' code, from their way in to their way out.
pub(crate) const OCC_RECORDS_CODE: [(u64, u64); 1] = [(OCC_JOB + 0x104, 0x1bc - 0x104)];
/// The box test's length.
pub(crate) const BOX_TEST_BYTES: u64 = 0xa8;

/// The box loop's registers at its way in: the view, the box count (16 bits), the culling volume, the first box, and
/// the box index (0 when the loop starts). The half factor is the low 32 bits of a vector register.
pub(crate) const OCC_VIEW: usize = 21;
pub(crate) const OCC_COUNT: usize = 22;
pub(crate) const OCC_VOLUME: usize = 25;
pub(crate) const OCC_INDEX: usize = 26;
pub(crate) const OCC_BOXES: usize = 27;
pub(crate) const OCC_HALF: usize = 9;
/// At the box loop's way out: the register the loop leaves its frame word in (reloaded from [`OCC_RELOAD`] at the
/// end of every box's turn).
pub(crate) const OCC_RELOAD_REG: usize = 6;
/// What the job reads after the box loop that lives through it unchanged: x19, x24, x29, SP, and the low halves of
/// v8 and v9 (check mode compares them with x6).
pub(crate) const OCC_BOXES_LIVE_X: u32 = 1 << 6 | 1 << 19 | 1 << 24 | 1 << 29 | 1 << 31;
pub(crate) const OCC_BOXES_LIVE_V: u32 = 1 << 8 | 1 << 9;

/// The job's frame slots the box loop reads (offsets from SP): the projection pair's address (the view's
/// [`VIEW_PROJECTION`]), the run records' tag (its low 16 bits), the cursor (where the next run record goes), the
/// frame word the loop reloads, the flag table's cell, and the culling volume. Its slots lie in
/// [`OCC_SLOTS`, `OCC_SLOTS_END`).
pub(crate) const OCC_PROJECTION: u64 = 0x78;
pub(crate) const OCC_TAG: u64 = 0xa8;
pub(crate) const OCC_CURSOR: u64 = 0xd0;
pub(crate) const OCC_RELOAD: u64 = 0x160;
pub(crate) const OCC_FLAGS_CELL: u64 = 0x170;
pub(crate) const OCC_VOLUME_SLOT: u64 = 0x178;
pub(crate) const OCC_SLOTS: u64 = OCC_PROJECTION;
pub(crate) const OCC_SLOTS_END: u64 = 0x180;
/// The view's projection pair (the scale pair), which the set-up's frame slot points at.
pub(crate) const VIEW_PROJECTION: u64 = 0x5d4;

/// The frame records: 33 of 56 bytes from SP + 0x188; of each, the bytes `[0, 45)` and `[48, 52)` are set, the rest
/// keep what the frame held. The register the records' loop counts in, 0 when it ends.
pub(crate) const OCC_RECORDS_AT: u64 = 0x188;
pub(crate) const OCC_RECORDS: usize = 33;
pub(crate) const OCC_RECORD_BYTES: usize = 56;
pub(crate) const OCC_RECORD_SPANS: [(usize, usize); 2] = [(0, 45), (48, 52)];
pub(crate) const OCC_RECORDS_COUNTER: usize = 8;
/// The registers the records' loop leaves that the job writes again before it reads them: x9 to x13. Check mode
/// compares every other x register (x8 the counter's 0 among them) and every v register whole.
pub(crate) const OCC_RECORDS_SCRATCH_X: u32 = 0b1_1111 << 9;
