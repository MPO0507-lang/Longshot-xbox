//! The layout the core fixes read: the heaps of the OptimizeChangeBank thread, the job barriers' mask words, the
//! high-fps fixes' time object, bodies and registers, the texture heap's ask, the preload manager, the owned horse
//! manager, and the damaged textures' stand-ins.
//!
//! Everything here is of the supported build (e0f3ccfa). A hook site's register is named here too (a `usize`, the X or
//! vector register's number), as the site's table entry gives it.

/// The heap retry ([`crate::fixes::heap_retry`]): a sead heap of the model resources (vtable 0x84c172c8, the heap class
/// of these) and the GPU memory's request.
pub mod heap {
    use crate::mem::Field;

    /// A heap's name: a pointer to its text.
    pub const NAME: Field<u64> = Field::new(0x20);
    /// A heap's memory (its text read as a name when it has no name).
    pub const START: Field<u64> = Field::new(0x28);
    /// A heap's size in bytes.
    pub const SIZE: Field<u64> = Field::new(0x30);
    /// A heap's parent heap.
    pub const PARENT: Field<u64> = Field::new(0x38);
    /// A heap's vtable: its first word.
    pub const VTABLE: Field<u64> = Field::new(0);
    /// The vtable's `tryAlloc(size, alignment)`.
    pub const VT_TRY_ALLOC: Field<u64> = Field::new(0x30);
    /// The vtable's free size (ExpHeap: the free list summed, main+0x834916d0).
    pub const VT_FREE_SIZE: Field<u64> = Field::new(0x80);

    /// The GPU memory's request (f_80522050's x1): the count of blocks.
    pub const REQUEST_COUNT: Field<u64> = Field::new(0);
    /// ... the heap it is made in (0: the game's default, the thread's heap or the root).
    pub const REQUEST_HEAP: Field<u64> = Field::new(8);
    /// ... a pointer to the text of what it is for.
    pub const REQUEST_WHAT: Field<u64> = Field::new(0x20);

    /// The lowest address the retry reads at (the game's own memory starts here).
    pub const READABLE_FROM: u64 = 0x8000_0000;
    /// The address past the last the retry reads at: the guest space less a little room.
    pub const READABLE_TO: u64 = (1 << 39) - 0x100;

    /// The heaps' holder (four words of f_804558a0's on its stack, handed down to the build): the CPU heap the build's
    /// allocations name.
    pub const HOLDER_CPU_HEAP: u64 = 8;
    /// ... the GPU heap.
    pub const HOLDER_GPU_HEAP: u64 = 16;
    /// Where f_804566e0 keeps the holder (its second argument): sp + 56.
    pub const HOLDER_SP_OFFSET: u64 = 56;
    /// heap.objectAlloc's register holding the holder (f_8044f420).
    pub const OBJECT_HOLDER_REG: usize = 21;
    /// heap.objectBuffer*'s register holding the holder (f_8044ed60).
    pub const BUFFER_HOLDER_REG: usize = 22;

    /// `HOS_GPU_ALLOC_TEST_FILL`'s place when it names none: the 0x238-byte object's call (f_8044f420), its site.
    pub const FILL_DEFAULT_SITE: &str = "heap.objectAlloc";
    /// The largest heap `HOS_GPU_ALLOC_TEST_FILL` fills (a model's own, not a parent).
    pub const FILL_MAX_HEAP: u64 = 4 << 20;

    /// The free a parent must have beyond the block for the block to be tried there.
    pub const HEADROOM: u64 = 0x2000;
    /// The most parents tried, up from the full heap.
    pub const MAX_UP: usize = 8;

    /// heap.gpuAlloc's registers (replace `bl f_80522050`): the memory block.
    pub const GPU_BLOCK_REG: usize = 0;
    /// ... the request.
    pub const GPU_REQUEST_REG: usize = 1;
    /// ... the size of one block.
    pub const GPU_SIZE_REG: usize = 2;
    /// heap.cpuAlloc's registers (replace `blr x8`): the heap.
    pub const CPU_HEAP_REG: usize = 0;
    /// ... the size.
    pub const CPU_SIZE_REG: usize = 1;
    /// ... the alignment.
    pub const CPU_ALIGN_REG: usize = 2;
    /// ... the tryAlloc the game calls through.
    pub const CPU_FN_REG: usize = 8;
    /// The result register (x0): the block, or the GPU call's bit 0.
    pub const RESULT_REG: usize = 0;
    /// The link register.
    pub const LR_REG: usize = 30;
}

/// The job barriers ([`crate::fixes::barrier`]): what the five barrier loops of f_800998a0, f_800738e0 and f_8007e200
/// poll (their mask words' offsets in the job block, the same in every supported build) and where each keeps what the
/// pass saw and the full value. Registers are named by the sites' arguments (`block`, `seen`, `full`, ...: each
/// site's `args` in game/sites/sites.toml, a build's own registers in its `builds` entry), never numbered here.
pub mod barrier {
    /// Where a polled word's value as the pass saw it comes from.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Seen {
        /// The word itself, read at the site (the pass's own load, done again).
        Word,
        /// A W register: the site's argument of that name.
        Arg(&'static str),
    }

    /// Where the value at which the loop leaves comes from.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Full {
        /// A W register: the site's argument of that name.
        Arg(&'static str),
        /// A W register, inverted (the loop compares with its complement): the site's argument of that name.
        NotArg(&'static str),
        /// A 32-bit word at an X register (29: the frame; 31: SP) plus an offset.
        At(usize, i64),
        /// The site's argument of that name where the build names one (a build keeping the value in a register),
        /// else the word at an X register plus an offset, as [`Full::At`].
        ArgOr(&'static str, usize, i64),
    }

    /// One barrier loop's sleep: its one or two polled words (offset in the job block, and the value its pass saw)
    /// and its full value. The job block P is the site's argument [`BLOCK`].
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Sleep {
        /// The polled words (the same twice for one word).
        pub words: [(u32, Seen); 2],
        /// The value at which the loop leaves.
        pub full: Full,
    }

    /// The argument every barrier site names its job block P by.
    pub const BLOCK: &str = "block";
    /// The jobs' own sleep between two looks at their barrier (SleepThread of 20 us, as switches.def's
    /// HOS_GAME_BARRIER_WAIT row says), taken on the host when the build has no SleepThread to call.
    pub const GAME_SLEEP_US: u64 = 20;
    /// barrier.sleepClaim (f_800998a0's claim loop): words +500 and +508, full the word at x29 - 100 (the full
    /// mask's slot, written once at the function's +0x144: 1.1.1 compares a copy of it in w22, 1.0.0 one in w23).
    pub const SLEEP_CLAIM: Sleep = Sleep { words: [(500, Seen::Word), (508, Seen::Word)], full: Full::At(29, -100) };
    /// barrier.sleepGather: word +512 as `seen`, full the word at x29 - 100 (1.0.0 loads it again at each compare).
    pub const SLEEP_GATHER: Sleep =
        Sleep { words: [(512, Seen::Arg("seen")), (512, Seen::Arg("seen"))], full: Full::At(29, -100) };
    /// barrier.sleepDone: word +520 as `seen`, full the word at x29 - 100.
    pub const SLEEP_DONE: Sleep =
        Sleep { words: [(520, Seen::Arg("seen")), (520, Seen::Arg("seen"))], full: Full::At(29, -100) };
    /// barrier.sleepOther (f_800738e0): words +528 as `seen` and +536 as `seenSecond`, full `full` where the build
    /// names it (1.0.0 keeps it in w22), else the word at sp + 16 (1.1.1).
    pub const SLEEP_OTHER: Sleep =
        Sleep { words: [(528, Seen::Arg("seen")), (536, Seen::Arg("seenSecond"))], full: Full::ArgOr("full", 31, 16) };
    /// barrier.sleepThird (f_8007e200): word +544 as `seen`, full the complement of `notFull`.
    pub const SLEEP_THIRD: Sleep =
        Sleep { words: [(544, Seen::Arg("seen")), (544, Seen::Arg("seen"))], full: Full::NotArg("notFull") };
}

/// The high-fps fixes ([`crate::fixes::high_fps`]): the game's time object, the bodies, the music manager and the
/// registers their sites hand over. The time object's pointer is the named location `time.slot` (0x84c9e890 in
/// e0f3ccfa), the cloth's clock word `cloth.clock` (0x84d61fc8: the float f_83b6ea90 writes, the game's frame step).
pub mod high_fps {
    use crate::mem::Field;

    /// The game's time object: this frame's step (a float: 1 at 60 fps, 0.5 at 120).
    pub const TIME_STEP: Field<u32> = Field::new(0x10);
    /// f_80706be0's object (the value `frame.stepObject`): the game clock in 60ths, a double.
    pub const STEP_CLOCK: Field<f64> = Field::new(0xd58);

    /// A sound module's vtable: its first word.
    pub const MODULE_VTABLE: Field<u64> = Field::new(0);
    // (the sound modules' vtables and the engine's slot are named locations: sound.musicClass, sound.songNoteClass,
    // sound.eventCueClass, sound.engineSlot)
    /// The sound system's call count (f_8012f9c0 adds 1 at its end).
    pub const SOUND_COUNT: Field<u32> = Field::new(0x998);
    /// The music manager's change flags byte (x26 + 0x898; [[0x84c9dda0]]+0x4898 as the battle manager writes it).
    pub const BGM_FLAGS: u64 = 0x898;
    /// music.time: the time object's step beside the loaded seconds (x8 + 16).
    pub const MUSIC_TIME_STEP: Field<u32> = Field::new(16);

    /// A driven body's controller: its target, three floats.
    pub const DRIVE_TARGET: u64 = 0x3c;
    /// ... its flags; [`DRIVE_FLAGS_DRIVEN`] both set: the path for a body driven to a target that hands its
    /// velocity to the world.
    pub const DRIVE_FLAGS: Field<u64> = Field::new(0x100);
    /// The two flags bits (0x80 the game's gate to the path, 0x100 its gate to handing the velocity over).
    pub const DRIVE_FLAGS_DRIVEN: u64 = 0x180;
    /// A rigid body's position: x, y and z at these offsets.
    pub const BODY_POS: [u64; 3] = [0x8c, 0x9c, 0xac];
    /// The bytes from the first position field to past the last (what must be in guest memory for Link's body).
    pub const BODY_POS_SPAN: (u64, u64) = (0x8c, 0x24);

    /// Link's components (actor +624), walked to his rigid body: +0x50, +0x20, +0x10, +8 his physics character,
    /// whose +0x20 is the body.
    pub const LINK_BODY_WALK: [u64; 5] = [0x50, 0x20, 0x10, 8, 0x20];
    /// The guest heap's base: each pointer of the walk is at or above it.
    pub const HEAP_BASE: u64 = 0x10_0000_0000;

    /// A velocity or speed vector's vertical part (x, y, z).
    pub const VEC_Y: u64 = 4;
    /// A velocity vector's size in bytes.
    pub const VEC_SIZE: u64 = 12;

    /// cloth.solve: the result register (x0).
    pub const RESULT_REG: usize = 0;
    /// horse.jumpStep: the state machine's step (s10).
    pub const HORSE_STEP_VREG: usize = 10;
    /// physics.solverSteps: the game's count (w1).
    pub const SOLVER_COUNT_REG: usize = 1;
    /// ... the float it cut (s0).
    pub const SOLVER_SCALED_VREG: usize = 0;
    /// ... the steps of a 60 fps frame (s1).
    pub const SOLVER_PER_FRAME_VREG: usize = 1;
    /// sound.job: the job's phase (w2).
    pub const SOUND_PHASE_REG: usize = 2;
    /// sound.jobStep: the step handed to the sound engine (s0).
    pub const SOUND_STEP_VREG: usize = 0;
    /// sound.moduleUpdate*: the module (x0).
    pub const SOUND_MODULE_REG: usize = 0;
    /// sound.systemHeld: the system (x19).
    pub const SOUND_SYSTEM_REG: usize = 19;
    /// sound.systemHeld: its engine (x21).
    pub const SOUND_ENGINE_REG: usize = 21;
    /// sound.systemHeld: the epilogue's count before its add (w8).
    pub const SOUND_COUNT_REG: usize = 8;
    /// music.time: the step (s8).
    pub const MUSIC_STEP_VREG: usize = 8;
    /// ... the seconds (s9).
    pub const MUSIC_SECONDS_VREG: usize = 9;
    /// ... the time object (x8).
    pub const MUSIC_TIME_REG: usize = 8;
    /// music.changeFlags*: the byte read (w8).
    pub const MUSIC_FLAGS_REG: usize = 8;
    /// ... the manager (x26).
    pub const MUSIC_MANAGER_REG: usize = 26;
    /// physics.driveTarget*: the controller (x20).
    pub const DRIVE_CONTROLLER_REG: usize = 20;
    /// physics.driveTarget: the body (x23).
    pub const DRIVE_BODY_REG: usize = 23;
    /// physics.driveTargetOther: the body (x24).
    pub const DRIVE_BODY_OTHER_REG: usize = 24;
    /// cloth.time: the step context's time (d0, its low half).
    pub const CLOTH_TIME_VREG: usize = 0;
    /// physics.floorCarry*: the physics' 1/dt (s0).
    pub const FLOOR_INV_DT_VREG: usize = 0;
    /// song.noteCue*: the note flag's answer (x0).
    pub const SONG_CUE_REG: usize = 0;
    /// steer.rate*: the rate (s0).
    pub const STEER_RATE_VREG: usize = 0;
    /// ... the step (s8).
    pub const STEER_STEP_VREG: usize = 8;
    /// steer.rateLower (replace `fmul s1, s0, s1`): the destination and the other operand.
    pub const STEER_LOWER: (usize, usize) = (1, 1);
    /// steer.rateUpper (replace `fmul s0, s0, s8`).
    pub const STEER_UPPER: (usize, usize) = (0, 8);
    /// jump.takeoffSpeed: the speed vector (x19).
    pub const JUMP_VEC_REG: usize = 19;
    /// jump.takeoffVelocity: the body's object (x19).
    pub const TAKEOFF_OBJECT_REG: usize = 19;
    /// ... its linear velocity (x2).
    pub const TAKEOFF_VELOCITY_REG: usize = 2;
    /// navi.turnHeading: her heading (s0, s1, s2: x, y, z).
    pub const NAVI_HEADING_VREGS: [usize; 3] = [0, 1, 2];
    /// ... her up vector (s8, s9, s10).
    pub const NAVI_UP_VREGS: [usize; 3] = [8, 9, 10];
    /// camera.followSpeed: the distance Link moved since the camera's last update (s0).
    pub const FOLLOW_DIST_VREG: usize = 0;
}

/// The texture heap's compaction ([`crate::fixes::tex_compact`]).
pub mod tex_compact {
    /// texture.compactAsk (before `tbz w8, #1` past the ask): the manager's flags (w8).
    pub const FLAGS_REG: usize = 8;
    /// ... its bit: a round may be asked for.
    pub const FLAG_ASK: u64 = 1 << 1;
}

/// A box light of the light pool ([`crate::fixes::box_light`]), as the pool's acquire (f_831eaa90) hands it out.
pub mod box_light {
    use crate::mem::Field;

    /// light.boxAcquired (after the pool's acquire callback): the light (x20).
    pub const BOX_REG: usize = 20;
    /// Its vtable's field ...
    pub const VTABLE_FIELD: Field<u64> = Field::new(0);
    // (... a box light's vtable: the named location light.boxClass)
    /// Its parameters (rotation, half extents, the two blend vectors, the dimming), 32-bit words from here ...
    pub const PARAMS_FROM: u64 = 580;
    /// ... to here (not included).
    pub const PARAMS_TO: u64 = 632;
    /// The words of them the constructor sets to 1.0 (the first blend vector, the dimming).
    pub const ONES: &[u64] = &[592, 596, 600, 628];
    /// Its dirty bits: bit 0 makes the transform update make its matrices again.
    pub const DIRTY: Field<u8> = Field::new(632);
}

/// A module of the sound manager with a queue of sounds to stop ([`crate::fixes::sound_queue`]), as its update
/// (f_83330fc0) and its adder (f_833316a0) use it.
pub mod sound_queue {
    /// Its nn::os mutex, which the update and the module's other users hold around the queue.
    pub const MUTEX: u64 = 0x30;
}

/// The preload manager, OptimizeChangeBancMgr ([`crate::fixes::ocb_hold`]), as f_80d32c00 builds it and f_832b9880,
/// f_832ba540 and f_832ba400 read it.
pub mod ocb {
    use crate::locations::Location;

    /// The manager's vtable (the location `ocb.managerVtable`; 0 in a build that does not name it, where the hold is
    /// off). The fields below are the same in every build that names it (1.1.1 added a byte after the units only).
    #[must_use]
    pub fn vtable() -> u64 {
        Location::ocb_managerVtable.addr()
    }
    /// A direct request is in (bit 0 of this byte).
    pub const DIRECT: u64 = 0x28;
    /// The load's state (0 to [`STATE_MAX`]; 1 to 4 loading or loaded, 5 cancelled).
    pub const STATE: u64 = 0x2c;
    /// The current map's path: a pointer to [`CURRENT_BUF`].
    pub const CURRENT: u64 = 0x70;
    /// ... its length.
    pub const CURRENT_LEN: u64 = 0x78;
    /// ... its room.
    pub const CURRENT_CAP: u64 = 0x7c;
    /// ... its buffer, inside the manager.
    pub const CURRENT_BUF: u64 = 0x80;
    /// The next map's path: a pointer to [`PENDING_BUF`].
    pub const PENDING: u64 = 0x1e8;
    /// ... its room.
    pub const PENDING_CAP: u64 = 0x1f0;
    /// ... its buffer, inside the manager.
    pub const PENDING_BUF: u64 = 0x1f4;
    /// The units the current map lists.
    pub const SLOTS: u64 = 0x408;
    /// One unit's size (+0 in use, +1 asked for, +4 position, +0x10 the layout's path, +0x120 LoadRadius, +0x124
    /// priority).
    pub const SLOT_SIZE: u64 = 0x128;
    /// A unit's asked-for byte.
    pub const SLOT_ASKED: u64 = 0x1;
    /// A unit's layout path: a pointer to [`SLOT_BUF`].
    pub const SLOT_PATH: u64 = 0x10;
    /// ... its room.
    pub const SLOT_CAP: u64 = 0x18;
    /// ... its buffer, inside the unit.
    pub const SLOT_BUF: u64 = 0x1c;
    /// How many units.
    pub const UNITS: i32 = 16;
    /// Every path's room.
    pub const PATH_MAX: u64 = 0x100;
    /// The highest state the game has.
    pub const STATE_MAX: u64 = 7;

    /// preload.choice (before the update's `tbnz w21, #31`): the manager (x19).
    pub const MANAGER_REG: usize = 19;
    /// ... the unit chosen (w21; bit 31 set: none).
    pub const CHOSEN_REG: usize = 21;
}

/// The owned horse manager, OwnedHorseMgr ([`crate::fixes::owned_horse`]), as its register (f_832bd500), its
/// unregister (f_832bd820), its reset (f_832bbee0) and the scene load's wait for its horses (f_8102dd80) read it.
pub mod owned_horse {
    use crate::mem::Field;

    /// The manager's vtable: its first word, OwnedHorseMgr's (the location `actors.ownedHorseVtable`).
    pub const VTABLE_FIELD: Field<u64> = Field::new(0);
    /// The slot of the registered copy's actor handle (0: none); the wait polls it.
    pub const HANDLE_FIRST: u64 = 208;
    /// The second handle's slot, which the wait polls too.
    pub const HANDLE_SECOND: u64 = 216;
    /// The copy held (i32): -1 free, 0 and up held. The register sets it to 0, the unregister and the reset to -1.
    pub const HELD: Field<i32> = Field::new(368);
    /// [`HELD`]'s value for a free copy.
    pub const HELD_FREE: i32 = -1;

    /// An actor handle's first word: its state in the low 16 bits.
    pub const HANDLE_STATE: Field<u32> = Field::new(0);
    /// The state's bits of [`HANDLE_STATE`].
    pub const STATE_MASK: u32 = 0xffff;
    /// The states of a handle whose actor is gone, which the slot's release only lets go of (3 made, 4 in the map, 5
    /// and 6 running: layout::spawn). The release (f_80b4fa30, then f_80b4e2e0 under the handles' lock +968 and the
    /// handle's own +16) answers 8 with 1 and writes nothing to the handle: its actor was already cut off (the 7 to 8
    /// step clears the handle's +8), and f_80b4fa30 then clears the slot. It returns a handle in 9 to the handles' free
    /// list (state 0, +8 cleared). Left out: 7, where the release still drives the actor's teardown (f_806bf7d0,
    /// f_800c6490 on the actor), and 10 and 11, which it declines.
    pub const STATES_GONE: [u32; 2] = [8, 9];
    /// The release's second argument, as the reset and the unregister pass it.
    pub const RELEASE_ARG: u64 = 1;

    /// owned.horseWait (the wait's entry): the manager (x0).
    pub const MANAGER_REG: usize = 0;
}

/// The textures an incomplete dump damages ([`crate::fixes::damaged_files`]).
pub mod damaged {
    /// Each damaged texture (its path in the RomFS) and its stand-in in the game's Tex folder: the same kind of
    /// texture by the end of its name, then the longest common start. The builder's choice
    /// (builder/crates/game-files, romfs.rs stand_ins), so a game folder looks the same whichever fixed it;
    /// host/tests/fs/wiring.toml holds the two to each other.
    pub const STAND_INS: [(&str, &str); 3] = [
        (
            "Tex/CmnTex_Map_Soil_FairyFountain_Floor_D_Nrm.bntx.zs",
            "Tex/CmnTex_Map_Sand_FairyFountain_Sand_A_Nrm.bntx.zs",
        ),
        ("Tex/Rock_WaterTemple_Gate_M_01_Nrm.bntx.zs", "Tex/Rock_WaterTemple_Gate_P_01_Nrm.bntx.zs"),
        ("Tex/RBake_Scene_GanonStage_G_2_1_d0_t0.bntx.zs", "Tex/RBake_Scene_GanonStage_G_2_2_d0_t0.bntx.zs"),
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ocb_buffers_sit_inside_the_manager_and_its_units() {
        const { assert!(ocb::CURRENT_BUF + ocb::PATH_MAX <= ocb::PENDING) }
        const { assert!(ocb::PENDING_BUF + ocb::PATH_MAX <= ocb::SLOTS) }
        const { assert!(ocb::SLOT_BUF + ocb::PATH_MAX <= ocb::SLOT_SIZE) }
    }

    #[test]
    fn each_stand_in_is_another_texture_of_the_tex_folder() {
        for (damaged, stand_in) in damaged::STAND_INS {
            assert!(damaged.starts_with("Tex/") && stand_in.starts_with("Tex/"));
            assert_ne!(damaged, stand_in);
            assert!(damaged.ends_with(".bntx.zs") && stand_in.ends_with(".bntx.zs"));
        }
    }

    #[test]
    fn the_body_span_covers_every_position_field() {
        let (from, len) = high_fps::BODY_POS_SPAN;
        for at in high_fps::BODY_POS {
            assert!(at >= from && at + 4 <= from + len);
        }
    }
}
