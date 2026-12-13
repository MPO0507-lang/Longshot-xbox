//! Draws and dispatches. The host lends the initialized x0..x7 registers and an exclusive,
//! 8-byte-aligned cmd_alloc reservation for one record. Only addresses survive an indirect
//! call. The GPU can still change their contents before replay.

use super::Record;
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
#[derive(Default)]
struct Mesh {
    groups: [i32; 3],
    max: i32,
    stride: i32,
    kind: i32,
    indirect: u64,
    count_addr: u64,
}

const _: () = {
    assert!(size_of::<Record<Draw>>() == 32 && offset_of!(Draw, pad) == 20);
    assert!(size_of::<Record<Indexed>>() == 40 && offset_of!(Indexed, ibuf) == 24);
    assert!(size_of::<Record<Indirect>>() == 56 && offset_of!(Indirect, ibuf) == 24);
    assert!(size_of::<Record<Mesh>>() == 48 && offset_of!(Mesh, indirect) == 24);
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

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_draw_idx(
    dst: &mut MaybeUninit<Record<Indexed>>,
    x: &[u64; 8],
    base_vertex: i32,
    base_instance: i32,
    instances: i32,
) {
    dst.write(Record::new(
        DRAW_IDX,
        Indexed {
            prim: x[1] as i32,
            itype: x[2] as i32,
            count: x[3] as i32,
            base_vertex,
            base_instance,
            instances,
            ibuf: x[4],
        },
    ));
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
