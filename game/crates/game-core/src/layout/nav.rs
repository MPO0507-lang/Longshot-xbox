//! The layout of the navmesh's closest-point request, as the game's own callers build it on their stack (the AI node
//! QueryGetClosestNavMeshPoint's f_80545ca0, the movement code's f_80855f80, f_8041dc20) for the call
//! `Location::nav_closest` (f_80542dc0: x0 the navmesh manager, x1 the request, x2 the point out, x3 0).
//!
//! Offsets read from those callers and from f_80542dc0, which copies them into the query it hands the manager's query
//! object (docs/dev/reference/nav.md). The request is [`REQ_SIZE`] bytes; the point out, three floats.

/// The request's size (its last field is a 16-bit word at [`REQ_FLAGS`]).
pub const REQ_SIZE: u64 = 0x30;
/// Bytes left free between the caller's stack pointer and the request and the point (the call runs below them).
pub const STACK_GAP: u64 = 0x40;

/// The asker's character type, a signed 32-bit index into the map's character types (an actor's path-finding
/// component's `+0xc0`): its radius and the materials it may stand on.
pub const REQ_TYPE: u64 = 0x00;
/// The position: three floats.
pub const REQ_POS: u64 = 0x04;
/// How far to look, in metres, along the ground and up and down alike: a float.
pub const REQ_RADIUS: u64 = 0x10;
/// A face filter: 0 for the game's default (the call puts its own, `0x84eaeea0`, in its place).
pub const REQ_FILTER: u64 = 0x18;
/// The asker's own navmesh object, whose cuts the query passes over: 0 for none.
pub const REQ_OBJECT: u64 = 0x20;
/// 16 bits of flags, 0 as the AI node gives them.
pub const REQ_FLAGS: u64 = 0x28;

/// The point out's size: three floats (the call writes 12 bytes).
pub const OUT_SIZE: u64 = 0x10;

const _: () = assert!(REQ_FLAGS + 2 <= REQ_SIZE && REQ_POS + 12 == REQ_RADIUS);

// ---- the path search (hkaiPathfindingUtil::findPath, `Location::nav_findPath`) ----
//
// Read of build e0f3ccfa: the navigator's request (f_81f0ec80) and the world's request processing (f_81f336c0), which
// make an input by its constructor (f_81e9a9e4), set its start and goals, allocate an output (0x90 bytes, Havok's
// allocator) made by its constructor (f_81ea1278), call findPath(collection, input, output) and take the output's path.

/// In the navmesh manager's world (`[manager]`, the hkaiWorld its update steps): its streaming collection, what the
/// search walks (the world's request processing, f_81f32e60, hands findPath `[world + 0x158]`).
pub const WORLD_COLLECTION: u64 = 0x158;
/// The input's size (FindPathInput: the navigator allocates 0x120 bytes).
pub const INPUT_SIZE: u64 = 0x120;
/// In the input: the start point ([`POINT_SIZE`] bytes; its up vector, at [`POINT_UP`], the constructor's default).
pub const INPUT_START: u64 = 0x20;
/// In the input: the goals, a Havok array (its data pointer, its size (i32), its capacity and flags (u32)).
pub const INPUT_GOALS: u64 = 0x60;
/// In the input: how far from a start or goal its face is looked for, across and up and down (two floats; the
/// navigator writes its agent's; the constructor 2 and 2).
pub const INPUT_SEARCH: u64 = 0x70;
/// In the input: the most nodes the search opens (an i32; the constructor 100000, the navigator 10000).
pub const INPUT_ITERATIONS: u64 = 0x7c;

/// A point of the input (start or goal): its position (a 16-byte vector), its face's key (-1: looked for by the
/// search, as the navigator leaves it), its up vector, a flag byte.
pub const POINT_SIZE: u64 = 0x40;
/// In a point: its face's packed key (u64, -1 for none).
pub const POINT_KEY: u64 = 0x10;
/// In a point: its up vector (16 bytes).
pub const POINT_UP: u64 = 0x20;
/// The up vector a point is given: the game's world is Y-up (the navigator's own up, `[navigator + 16]`; the input's
/// constructor leaves its start's zero, and no face is found along a zero up).
pub const UP: [f32; 4] = [0.0, 1.0, 0.0, 0.0];
/// In a point: a flag byte the navigator clears (set, the point's key is taken as its face, not looked for).
pub const POINT_FLAG: u64 = 0x30;

/// A Havok array's capacity word's flag: its data is not the array's to free.
pub const ARRAY_DONT_FREE: u32 = 0x8000_0000;

/// The output's size (FindPathOutput: the request allocates 0x90 bytes).
pub const OUTPUT_SIZE: u64 = 0x90;
/// In the output: the path, a Havok array of [`PATH_POINT`]-byte points, the start first (the arrays at `+0x40`: the
/// goal reached; `+0x70`: empty in every run; `+0x80`: the edges passed).
pub const OUTPUT_PATH: u64 = 0x50;
/// In the output: the search's results the constructor sets (iterations, path length, status), logged as read.
pub const OUTPUT_RESULTS: u64 = 0x60;
/// A path point's size (hkaiPath::PathPoint: its position, its normal, its edge's data, its section, its flags).
pub const PATH_POINT: u64 = 0x30;

/// The frame the path search runs below: the input, a goal, the size's word, the stack the calls run on.
pub const PATH_FRAME: u64 = INPUT_SIZE + POINT_SIZE + 0x10 + 0x400;

const _: () = assert!(INPUT_START + POINT_SIZE <= INPUT_GOALS && INPUT_ITERATIONS + 4 <= INPUT_SIZE);
