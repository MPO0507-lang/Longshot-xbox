//! The layout the title screen's skip reads (`crate::title`): the save list's caption records and the game data's
//! CaptionData, and the functions of the game's it calls (as #1577 and #2464 read them). The addresses are named
//! locations (`title.*`, `saves.manager`): a build that does not name one has no skip.

use guest::GameFn;

use crate::locations::Location;
use crate::mem::Field;

/// The game data flag the title's graph sets at its first node (`UI_Debug_IsOpenedTitle`).
pub const TITLE_OPENED: &str = "UI_Debug_IsOpenedTitle";
/// The pointer to the caption manager (the save list's records, one a slot): the save slots mod's `saves.manager`.
pub fn captions_holder() -> u64 {
    Location::saves_manager.addr()
}
/// The pointer to the game data's blackboard.
pub fn blackboard_holder() -> u64 {
    Location::title_blackboard.addr()
}
/// `CaptionMgr_Record(captions, &out, i)`: the i-th record into `out`, bit 0 of x0 when there is one.
pub fn record() -> GameFn {
    GameFn(Location::title_captionRecord.addr())
}
/// The blackboard's struct lookup by name (`blackboard, &out, hash`): bit 0 of x0 when found.
pub fn find_struct() -> GameFn {
    GameFn(Location::title_findStruct.addr())
}
/// The blackboard's int setter (`blackboard, value, &struct, field hash`).
pub fn set_int() -> GameFn {
    GameFn(Location::title_setInt.addr())
}
/// The manager's state byte: 4 once it and every record of both arrays are read (the save slots mod's
/// `MGR_STATE`/`MGR_READY`).
pub const MANAGER_STATE: u64 = 140;
/// The state of a manager whose records are read.
pub const MANAGER_READY: u8 = 4;
/// The manager's byte that says which array its records are read from: 1 in Master Quest mode.
pub const MANAGER_MQ: u64 = 145;
/// A record's state byte: 5 once the record is read (the save slots mod's `REC_STATE`/`REC_READY`).
pub const RECORD_READ: Field<u8> = Field::new(0);
/// The state of a record that is read.
pub const RECORD_READY: u8 = 5;
/// A record's slot number.
pub const RECORD_SLOT: Field<u32> = Field::new(4);
/// A record's state: bit 1 when its save is usable.
pub const RECORD_STATE: Field<u8> = Field::new(640);
/// The usable bit.
pub const RECORD_USABLE: u8 = 2;
/// A record's screenshot: all ones when it has none (as SaveCard_Fill asks).
pub const RECORD_SHOT: Field<u64> = Field::new(240);
/// The murmur3 of `CaptionData`, the struct the save list's pick writes.
pub const CAPTION_DATA: u32 = 0x4692_6d32;
/// The murmur3 of its `SelectedSavePathIndex`.
pub const SELECTED_SAVE: u32 = 0xd13d_898b;
/// The frame below the caller's stack: the struct handle at +0, the record's pointer at +0x40.
pub const FRAME: u64 = 0x100;
/// Where in the frame the record's pointer is written.
pub const FRAME_RECORD: u64 = 0x40;
