//! One renderer owns the registry. Its registration lock protects all slot
//! borrows, including the interval between a reservation and the v2 store.

use super::{LiveTexture, TextureSlot};
use crate::sampler::SamplerSlot;
use core::mem::MaybeUninit;
use std::collections::HashMap;

const NONE: i32 = -1;

// Links are slot IDs, so growing the table cannot invalidate them. A serial
// keeps its registration order without shifting a vector on each replacement.
#[derive(Clone, Copy)]
struct Entry {
    slot: TextureSlot,
    prev: i32,
    next: i32,
}

impl Entry {
    const EMPTY: Self = Self {
        slot: TextureSlot {
            texture: LiveTexture { key: MaybeUninit::zeroed(), serial: 0 },
            view: MaybeUninit::zeroed(),
            has_view: 0,
            ok: 0,
            released: 0,
        },
        prev: NONE,
        next: NONE,
    };
}

struct Aliases {
    first: i32,
    last: i32,
}

impl Aliases {
    fn remove(&mut self, slots: &mut [Entry], id: i32) {
        let Entry { prev, next, .. } = slots[id as usize];
        if prev == NONE {
            self.first = next;
        } else {
            slots[prev as usize].next = next;
        }
        if next == NONE {
            self.last = prev;
        } else {
            slots[next as usize].prev = prev;
        }
    }

    fn append(&mut self, slots: &mut [Entry], id: i32) {
        slots[id as usize].prev = self.last;
        slots[id as usize].next = NONE;
        if self.last == NONE {
            self.first = id;
        } else {
            slots[self.last as usize].next = id;
        }
        self.last = id;
    }
}

#[derive(Default)]
struct Registry {
    textures: Vec<Entry>,
    samplers: Vec<SamplerSlot>,
    aliases: HashMap<u64, Aliases>,
}

impl Registry {
    fn reserve(&mut self, id: i32, serial: u64) {
        let slots = &mut self.textures;
        let index = id as usize;
        if index >= slots.len() {
            slots.resize(index + 1024, Entry::EMPTY);
        }
        let entry = &slots[index];
        if entry.slot.ok != 0 {
            let old = entry.slot.texture.serial;
            if old == serial && entry.next == NONE {
                return;
            }
            if entry.prev == NONE && entry.next == NONE {
                // The old serial is losing its only slot. Remove the key
                // directly instead of looking it up twice.
                self.aliases.remove(&old);
            } else {
                let list = self.aliases.get_mut(&old).expect("registered texture has an alias list");
                list.remove(slots, id);
                if old == serial {
                    list.append(slots, id);
                    return;
                }
            }
        }
        self.aliases.entry(serial).or_insert(Aliases { first: NONE, last: NONE }).append(slots, id);
    }
}

// The renderer returns the same owning pointer exactly once at shutdown.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_registry_create() -> Box<Registry> {
    Box::default()
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_registry_destroy(_registry: Box<Registry>) {}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_registry_texture<'a>(
    registry: &'a mut Registry,
    id: i32,
    serial: Option<&u64>,
) -> Option<&'a mut TextureSlot> {
    if !(0..1 << 20).contains(&id) {
        return None;
    }
    if let Some(&serial) = serial {
        registry.reserve(id, serial);
    }
    let slot = &mut registry.textures.get_mut(id as usize)?.slot;
    (serial.is_some() || slot.ok != 0).then_some(slot)
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_registry_sampler(registry: &mut Registry, id: i32, reserve: i32) -> Option<&mut SamplerSlot> {
    if !(0..1 << 12).contains(&id) {
        return None;
    }
    let index = id as usize;
    if reserve != 0 && index >= registry.samplers.len() {
        registry.samplers.resize_with(index + 256, || SamplerSlot::EMPTY);
    }
    registry.samplers.get_mut(index)
}

// Release does not unlink or invalidate the snapshot. Repeated releases
// publish every alias in order. The caller publishes the generation last.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
extern "C" fn hos_nvn_registry_release(registry: &mut Registry, serial: u64, publish: extern "C" fn(i32)) -> i32 {
    let Some(list) = registry.aliases.get(&serial) else { return 0 };
    let mut id = list.first;
    while id != NONE {
        let entry = &mut registry.textures[id as usize];
        entry.slot.released = 1;
        publish(id);
        id = entry.next;
    }
    1
}
