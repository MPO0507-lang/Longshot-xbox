//! Draws and dispatches. The host lends the initialized x0..x7 registers and an exclusive,
//! 8-byte-aligned reservation for one record. Only addresses survive an indirect
//! call. The GPU can still change their contents before replay.

use super::{END, Header, Record, pool, record, recording, replay::read_payload, state::BARRIER};
use core::mem::{MaybeUninit, offset_of};

const DRAW: u32 = 25;
const DRAW_IDX: u32 = 26;
const DISPATCH: u32 = 27;
const DRAW_INDIRECT: u32 = 45;
const DISPATCH_INDIRECT: u32 = 46;
const DRAW_MESH: u32 = 47;

#[repr(C)]
struct Draw {
    prim: i32,
    first: i32,
    count: i32,
    base_instance: i32,
    instances: i32,
    pad: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Indexed {
    prim: i32,
    itype: i32,
    count: i32,
    base_vertex: i32,
    base_instance: i32,
    instances: i32,
    ibuf: u64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Indirect {
    indexed: i32,
    prim: i32,
    itype: i32,
    max: i32,
    stride: i32,
    pad: i32,
    ibuf: u64,
    indirect: u64,
    count_addr: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Mesh {
    groups: [i32; 3],
    max: i32,
    stride: i32,
    kind: i32,
    indirect: u64,
    count_addr: u64,
}

#[repr(C)]
struct MeshItem {
    op: *const u8,
    indirect: u64,
    max: i32,
    stride: i32,
}

#[repr(C)]
struct MeshScan {
    at: *const u8,
    stop_op: u32,
    count: u16,
    why: u8,
    pad: u8,
}

const _: () = {
    assert!(size_of::<MeshItem>() == 24 && offset_of!(MeshItem, indirect) == 8);
    assert!(size_of::<MeshScan>() == 16 && offset_of!(MeshScan, why) == 14);
};

/// # Safety
/// Replay lends a retained stream with initialized headers and mesh fields.
/// A finite limit bounds the segment. An unbounded handle ends with END.
/// The lookup table is immutable and the 256 output slots are exclusive.
/// Command pointers in the answer are identities within this recording.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_mesh_scan(
    stream: *const u8,
    limit: usize,
    kinds: &[u8; 256],
    items: &mut [MaybeUninit<MeshItem>; 256],
    mut most_bytes: u64,
) -> MeshScan {
    const STOP_END: u8 = 0;
    const STOP_BARRIER: u8 = 1;
    const STOP_OP: u8 = 2;
    const STOP_FULL: u8 = 3;
    const PASS: u8 = 1;
    const DRAW: u8 = 2;
    let mut scan = MeshScan { at: stream, stop_op: 0, count: 0, why: STOP_END, pad: 0 };
    let mut remaining = limit;
    while remaining >= size_of::<Header>() {
        // SAFETY: bounded segments have a full header left, handles have a sentinel.
        let h = unsafe { scan.at.cast::<Header>().read_unaligned() };
        if h.op == END {
            break;
        }
        if h.op == BARRIER {
            scan.why = STOP_BARRIER;
            break;
        }
        let n = h.size as usize;
        if n < size_of::<Header>() || n > remaining {
            break;
        }
        match kinds.get(h.op as usize).copied() {
            Some(PASS) => {}
            Some(DRAW) if n > size_of::<Header>() + offset_of!(Mesh, indirect) => {
                // SAFETY: the indirect field has at least one byte. Zero extend a partial address.
                let payload = unsafe { scan.at.add(size_of::<Header>()) };
                let indirect: u64 = unsafe {
                    read_payload(
                        payload.add(offset_of!(Mesh, indirect)),
                        (n - size_of::<Header>() - offset_of!(Mesh, indirect)) as u32,
                    )
                };
                if indirect != 0 {
                    // SAFETY: max and stride precede the address, so both fit.
                    let [max, stride] =
                        unsafe { payload.add(offset_of!(Mesh, max)).cast::<[i32; 2]>().read_unaligned() };
                    // Four 12-byte records per 48-byte slot keep every x word aligned.
                    let bytes = (max.clamp(1, 4096) as u64).div_ceil(4) * 48;
                    if bytes > most_bytes || usize::from(scan.count) >= items.len() {
                        scan.why = STOP_FULL;
                        break;
                    }
                    most_bytes -= bytes;
                    items[usize::from(scan.count)].write(MeshItem { op: scan.at, indirect, max, stride });
                    scan.count += 1;
                }
            }
            Some(DRAW) => {} // No address bytes means a direct draw.
            _ => {
                scan.why = STOP_OP;
                scan.stop_op = h.op;
                break;
            }
        }
        // SAFETY: advance by the complete record, at most to the segment end.
        scan.at = unsafe { scan.at.add(n) };
        remaining -= n;
    }
    scan
}

/// # Safety
/// Replay lends the initialized prefix of Mesh. Missing address bytes are zero.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_mesh_direct(payload: *const u8, bytes: u32) -> i32 {
    let end = (bytes as usize).min(size_of::<Mesh>());
    let start = offset_of!(Mesh, indirect);
    if end <= start {
        return 1;
    }
    // SAFETY: only the two address fields inside the borrowed prefix are read.
    let addresses = unsafe { core::slice::from_raw_parts(payload.add(start), end - start) };
    if let Some(pair) = addresses.first_chunk::<16>() {
        return i32::from(*pair == [0; 16]);
    }
    i32::from(addresses.iter().all(|&b| b == 0))
}

/// # Safety
/// The renderer lends count exclusive, aligned VkBufferCopy slots (three u64s
/// each). The GPU reads the counts later. Leave the prefilled y and z alone.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_mesh_copies(
    out: *mut MaybeUninit<[u64; 3]>,
    count: u32,
    src: u64,
    dst: u64,
    stride: u32,
    word: u32,
) {
    if count == 0 {
        return;
    }
    // SAFETY: the caller checked the layout and grew the list before lending it.
    let regions = unsafe { core::slice::from_raw_parts_mut(out, count as usize) };
    let first = src.wrapping_add(u64::from(word) * 4);
    for (i, region) in regions.iter_mut().enumerate() {
        let i = i as u64;
        region.write([first.wrapping_add(i * u64::from(stride)), dst.wrapping_add(i * 12), 4]);
    }
}

const _: () = {
    assert!(size_of::<Record<Draw>>() == 32 && offset_of!(Draw, pad) == 20);
    assert!(size_of::<Record<Indexed>>() == 40 && offset_of!(Indexed, ibuf) == 24);
    assert!(size_of::<Record<Indirect>>() == 56 && offset_of!(Indirect, ibuf) == 24);
    assert!(size_of::<Record<Mesh>>() == 48 && offset_of!(Mesh, indirect) == 24);
    assert!(offset_of!(Mesh, max) == 12 && offset_of!(Mesh, stride) == 16);
    assert!(size_of::<Record<[i32; 4]>>() == 24 && size_of::<Record<u64>>() == 16);
};

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_draw(dst: &mut MaybeUninit<Record<Draw>>, x: &[u64; 8], instanced: i32) {
    let (base_instance, instances) = if instanced != 0 { (x[4] as i32, x[5] as i32) } else { (0, 1) };
    dst.write(Record::new(
        DRAW,
        Draw { prim: x[1] as i32, first: x[2] as i32, count: x[3] as i32, base_instance, instances, pad: 0 },
    ));
}

/// # Safety
/// The host lends the checked command counters and one disjoint, uncharged indexed draw.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_draw_indexed(
    dst: &mut MaybeUninit<Record<Indexed>>,
    cmd: *mut super::recording::Command,
    x: &[u64; 8],
    argc: u32,
) {
    let (base_vertex, base_instance, instances, charge) = match argc {
        5 => (0, 0, 1, 48),
        6 => (x[5] as i32, 0, 1, 44),
        _ => (x[5] as i32, x[6] as i32, x[7] as i32, 44),
    };
    let draw = Indexed {
        prim: x[1] as i32,
        itype: x[2] as i32,
        count: x[3] as i32,
        base_vertex,
        base_instance,
        instances,
        ibuf: x[4],
    };
    // SAFETY: cmd_space reserved a single record after the instance count check and draw watch.
    unsafe { Record::new(DRAW_IDX, draw).emit(dst, cmd, charge) };
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_dispatch(dst: &mut MaybeUninit<Record<[i32; 4]>>, x: &[u64; 8]) {
    dst.write(Record::new(DISPATCH, [x[1] as i32, x[2] as i32, x[3] as i32, 0]));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_dispatch_indirect(dst: &mut MaybeUninit<Record<u64>>, addr: u64) {
    dst.write(Record::new(DISPATCH_INDIRECT, addr));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_draw_indirect(dst: &mut MaybeUninit<Record<Indirect>>, x: &[u64; 8], indexed: i32, multi: i32) {
    // The indexed form inserts the element type and index buffer before the indirect address.
    let (base, itype, ibuf, stride) = if indexed != 0 { (4, x[2] as i32, x[3], 20) } else { (2, 0, 0, 16) };
    let (count_addr, max, stride) =
        if multi != 0 { (x[base + 1], x[base + 2] as i32, x[base + 3] as i32) } else { (0, 1, stride) };
    dst.write(Record::new(
        DRAW_INDIRECT,
        Indirect { indexed, prim: x[1] as i32, itype, max, stride, pad: 0, ibuf, indirect: x[base], count_addr },
    ));
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_draw_mesh(dst: &mut MaybeUninit<Record<Mesh>>, x: &[u64; 8], kind: i32) {
    let mut mesh = Mesh { kind, ..Mesh::default() };
    match kind {
        0 => mesh.groups = [x[1] as i32, x[2] as i32, x[3] as i32],
        1 => {
            mesh.indirect = x[1];
            mesh.max = 1;
        }
        _ => {
            mesh.indirect = x[1];
            mesh.count_addr = x[2];
            mesh.max = x[3] as i32;
            mesh.stride = x[4] as i32;
        }
    }
    dst.write(Record::new(DRAW_MESH, mesh));
}

/// # Safety
/// The caller supplies the slot and counters as for record, after skipping
/// any draw with a nonpositive instance count.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_draw(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    x: &[u64; 8],
    instanced: i32,
    grow: pool::Grow,
) {
    // SAFETY: the array draw uses the stored size for both counters.
    unsafe { record(slot, cmd, grow, |dst| hos_nvn_draw(dst, x, instanced)) };
}

/// # Safety
/// The caller has checked the instance count and run the draw watch,
/// and supplies the slot and counters as for record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_indexed(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    x: &[u64; 8],
    argc: u32,
    grow: pool::Grow,
) {
    // SAFETY: the writer accounts for the 40-byte record and the separate
    // 44- or 48-byte hardware charge. Do not charge during reservation.
    unsafe { record(slot, core::ptr::null_mut(), grow, |dst| hos_nvn_draw_indexed(dst, cmd, x, argc)) };
}

/// # Safety
/// The caller supplies the slot and counters as for record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_dispatch(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    x: &[u64; 8],
    indirect: i32,
    grow: pool::Grow,
) {
    // SAFETY: each typed writer determines its own reservation size.
    unsafe {
        if indirect == 0 {
            record(slot, cmd, grow, |dst| hos_nvn_dispatch(dst, x));
        } else {
            record(slot, cmd, grow, |dst| hos_nvn_dispatch_indirect(dst, x[1]));
        }
    }
}

/// # Safety
/// The caller supplies the slot and counters as for record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_indirect(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    x: &[u64; 8],
    indexed: i32,
    multi: i32,
    grow: pool::Grow,
) {
    // SAFETY: the indirect writer copies addresses without reading guest data.
    unsafe { record(slot, cmd, grow, |dst| hos_nvn_draw_indirect(dst, x, indexed, multi)) };
}

/// # Safety
/// The caller supplies the slot and counters as for record.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_record_mesh(
    slot: *mut pool::Slot,
    cmd: *mut recording::Command,
    x: &[u64; 8],
    kind: i32,
    grow: pool::Grow,
) {
    // SAFETY: all three mesh variants have the same record layout.
    unsafe { record(slot, cmd, grow, |dst| hos_nvn_draw_mesh(dst, x, kind)) };
}

// VkPrimitiveTopology in NVN draw order. Quads expand to triangle lists
// and polygons use fans. Reject line loops, quad strips and unknown values.
#[allow(unsafe_code)]
#[unsafe(export_name = "hos_nvn_replay_topology")]
static TOPOLOGY: [i8; 16] = [0, 1, -1, 2, 3, 4, 5, 3, -1, 5, 6, 7, 8, 9, 10, -1];

#[repr(C)]
struct DrawMaps {
    factor: [u8; 128],
    op: [u8; 8],
    compare: [u8; 16],
    stencil: [u8; 16],
    cull: [u8; 4],
    front: [u8; 2],
    polygon: [u8; 4],
    restart: [u8; 11],
}

const _: () = {
    assert!(size_of::<DrawMaps>() == 189 && offset_of!(DrawMaps, compare) == 136);
    assert!(offset_of!(DrawMaps, cull) == 168 && offset_of!(DrawMaps, restart) == 178);
};

// Index by the packed NVN fields. Unknown values fall back to Vulkan's
// ONE, ADD, ALWAYS and KEEP respectively. No bitfield padding crosses FFI.
#[allow(unsafe_code)]
#[unsafe(export_name = "hos_nvn_replay_draw_maps_v2")]
static DRAW_MAPS: DrawMaps = {
    let mut factor = [1; 128];
    // ZERO, ONE, source color, source alpha, destination alpha, destination
    // color (each color/alpha with its inverse), then SRC_ALPHA_SATURATE.
    let primary = [0, 1, 2, 3, 6, 7, 8, 9, 4, 5, 14];
    let mut i = 0;
    while i < primary.len() {
        factor[1 + i] = primary[i];
        i += 1;
    }
    i = 0;
    while i < 4 {
        factor[0x10 + i] = 15 + i as u8; // SRC1 color and alpha pairs
        factor[0x61 + i] = 10 + i as u8; // constant color and alpha pairs
        i += 1;
    }
    DrawMaps {
        factor,
        op: [0, 0, 1, 2, 3, 4, 0, 0],
        compare: [7, 0, 1, 2, 3, 4, 5, 6, 7, 7, 7, 7, 7, 7, 7, 7],
        stencil: [0, 0, 1, 2, 3, 4, 5, 6, 7, 0, 0, 0, 0, 0, 0, 0],
        cull: [0, 1, 2, 3],
        // The flipped viewport preserves NVN's winding. Vulkan numbers CCW first.
        front: [1, 0],
        polygon: [2, 1, 0, 0], // point, line, fill, unknown
        // Indexed by VkPrimitiveTopology after any mesh fallback. Preserve
        // the existing adjacency behavior. Points, lines, triangles and
        // patches with topology 0, 1, 3 and 10 disable restart.
        restart: [0, 0, 1, 0, 1, 1, 1, 1, 1, 1, 0],
    }
};

const MAX_U8_INDICES: u32 = 1 << 24;

/// # Safety
/// The renderer lends the submitted VkDrawIndexedIndirectCommand snapshot,
/// ending immediately after the last 20-byte command. Stride can include
/// padding. The renderer copies these same records to the GPU stream.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_u8_extent(src: *const u8, records: u32, stride: u32) -> u32 {
    if src.is_null() || records == 0 || stride < 20 {
        return 0;
    }
    let bytes = u64::from(records - 1) * u64::from(stride) + 20;
    if bytes > 16 << 20 {
        return 0;
    }
    // SAFETY: u8_records read exactly this many bytes into thread-local scratch.
    let snapshot = unsafe { core::slice::from_raw_parts(src, bytes as usize) };
    let mut end = 0;
    for record in snapshot.chunks(stride as usize) {
        let ([count, instances, first, ..], _) = record.as_chunks::<4>() else { return 0 };
        let count = u32::from_ne_bytes(*count);
        if count != 0 && u32::from_ne_bytes(*instances) != 0 {
            let reach = u64::from(u32::from_ne_bytes(*first)) + u64::from(count);
            if reach > u64::from(MAX_U8_INDICES) {
                return 0;
            }
            end = end.max(reach as u32);
        }
    }
    end
}

/// # Safety
/// The renderer lends count submitted bytes and an exclusive, disjoint
/// stream reservation for count aligned u16 indices. Never read the stream.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_u8_widen(out: *mut MaybeUninit<u16>, src: *const u8, count: u32, restart: u32) {
    if out.is_null() || src.is_null() || count == 0 || count > MAX_U8_INDICES {
        return;
    }
    // SAFETY: the snapshot read and 16-byte-aligned stream allocation
    // succeeded before this call. Both ranges live until return.
    let (dst, indices) = unsafe {
        (core::slice::from_raw_parts_mut(out, count as usize), core::slice::from_raw_parts(src, count as usize))
    };
    widen_indices(dst, indices, restart != 0);
}

fn widen_indices(dst: &mut [MaybeUninit<u16>], indices: &[u8], restart: bool) {
    for (slot, &index) in dst.iter_mut().zip(indices) {
        slot.write(if restart && index == u8::MAX { u16::MAX } else { u16::from(index) });
    }
}

type Triangles = MaybeUninit<[u32; 6]>;

fn indexed_quads<const N: usize>(out: &mut [Triangles], bytes: &[u8], index: impl Fn([u8; N]) -> u32 + Copy) {
    let (indices, _) = bytes.as_chunks::<N>();
    let (quads, _) = indices.as_chunks::<4>();
    for (dst, quad) in out.iter_mut().zip(quads) {
        let [a, b, c, d] = quad.map(index);
        dst.write([a, b, c, a, c, d]);
    }
}

/// # Safety
/// Replay lends six exclusive aligned u32 slots per quad. A non-null raw
/// pointer names a separate submitted snapshot of four indices per quad.
/// The renderer owns the stream and applies the base vertex at draw time.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_quad_indices(
    out: *mut Triangles,
    raw: *const u8,
    quads: u32,
    unit: u32,
    first: u32,
) {
    if quads == 0 || quads > 1 << 22 || out.is_null() || !matches!(unit, 1 | 2 | 4) {
        return;
    }
    // SAFETY: stream_alloc reserved this complete range with 16-byte alignment.
    let out = unsafe { core::slice::from_raw_parts_mut(out, quads as usize) };
    if raw.is_null() {
        let mut a = first;
        for dst in out {
            let c = a.wrapping_add(2);
            dst.write([a, a.wrapping_add(1), c, a, c, a.wrapping_add(3)]);
            a = a.wrapping_add(4);
        }
        return;
    }
    // SAFETY: the snapshot read succeeded before stream allocation. No
    // alignment is required of the original 8-, 16- or 32-bit indices.
    let bytes = unsafe { core::slice::from_raw_parts(raw, (quads * 4 * unit) as usize) };
    match unit {
        1 => indexed_quads(out, bytes, |[v]| u32::from(v)),
        2 => indexed_quads(out, bytes, |v| u32::from(u16::from_le_bytes(v))),
        _ => indexed_quads(out, bytes, u32::from_le_bytes),
    }
}

/// Prefix of vk_draw.h's initialized DrawArgs. Query and command pointers
/// follow this region and belong to the renderer.
#[repr(C)]
struct DrawArgs {
    prim: i32,
    indexed: bool,
    itype: i32,
    count: i32,
    first: i32,
    base_vertex: i32,
    base_instance: i32,
    instances: i32,
    ibuf: u64,
    indirect: u64,
    count_addr: u64,
    max: i32,
    stride: i32,
    mesh: bool,
    groups: [i32; 3],
    first_task: u32,
}

const _: () = {
    assert!(offset_of!(DrawArgs, indexed) == 4 && offset_of!(DrawArgs, itype) == 8);
    assert!(offset_of!(DrawArgs, ibuf) == 32 && offset_of!(DrawArgs, max) == 56);
    assert!(offset_of!(DrawArgs, mesh) == 64 && offset_of!(DrawArgs, groups) == 68);
    assert!(offset_of!(DrawArgs, first_task) == 80 && size_of::<DrawArgs>() == 88);
};

/// # Safety
/// Replay lends a dispatch record and a separate output grid. Leave an
/// indirect address unresolved until the renderer reads submitted memory.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_dispatch(groups: &mut [u32; 3], op: u32, payload: *const u8, len: u32) -> u64 {
    if op == DISPATCH_INDIRECT {
        *groups = [1; 3];
        // SAFETY: the indirect record holds one address.
        unsafe { read_payload(payload, len) }
    } else {
        // SAFETY: direct counts are three integer words, followed by padding.
        *groups = unsafe { read_payload(payload, len) };
        0
    }
}

/// # Safety
/// Replay lends a fresh DrawArgs prefix and the initialized bytes of one
/// draw. The renderer retains the command and resolves indirect addresses.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
unsafe extern "C" fn hos_nvn_replay_draw(dst: &mut DrawArgs, op: u32, payload: *const u8, len: u32) {
    // SAFETY: each opcode selects its integer payload, including the direct
    // draw's five words without the producer's trailing alignment word.
    match op {
        DRAW => {
            let [prim, first, count, base_instance, instances] = unsafe { read_payload::<[i32; 5]>(payload, len) };
            dst.prim = prim;
            dst.first = first;
            dst.count = count;
            dst.base_instance = base_instance;
            dst.instances = instances;
        }
        DRAW_IDX => {
            let d: Indexed = unsafe { read_payload(payload, len) };
            dst.prim = d.prim;
            dst.indexed = true;
            dst.itype = d.itype;
            dst.count = d.count;
            dst.base_vertex = d.base_vertex;
            dst.base_instance = d.base_instance;
            dst.instances = d.instances;
            dst.ibuf = d.ibuf;
        }
        DRAW_INDIRECT => {
            let d: Indirect = unsafe { read_payload(payload, len) };
            dst.prim = d.prim;
            dst.indexed = d.indexed != 0;
            dst.itype = d.itype;
            dst.indirect = d.indirect;
            dst.count_addr = d.count_addr;
            dst.max = d.max;
            dst.stride = d.stride;
            dst.ibuf = d.ibuf;
        }
        DRAW_MESH => {
            let d: Mesh = unsafe { read_payload(payload, len) };
            dst.mesh = true;
            // DrawMeshTasks(first, count) dispatches count groups in X.
            // The task program adds first. Indirect draws supply their own.
            dst.groups[0] = d.groups[1];
            if d.kind == 0 {
                dst.first_task = d.groups[0] as u32;
            }
            dst.indirect = d.indirect;
            dst.count_addr = d.count_addr;
            dst.max = d.max;
            dst.stride = d.stride;
        }
        _ => {}
    }
}
