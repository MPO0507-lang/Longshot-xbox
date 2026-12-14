//! What the save trace and the "is this Link" check read: build e0f3ccfa's addresses.
//!
//! Build 33fa6c2c (1.0.0): offsets not yet individually compared against 1.0.0's image.

use crate::mem::Field;

// ---- the save manager's request (save.request) ----

/// The return address (LR) of the save manager's queueing call the Transition autosave comes through: this far into
/// `saves.request`'s function (the same in each build).
pub const SAVE_QUEUE_CALLER_OFFSET: u64 = 0x34;
/// From the stack pointer at the site: where that caller keeps the address it was asked from.
pub const SAVE_PARENT: Field<u64> = Field::new(24);
/// The Transition autosave's request sites, each a named function, the return address's offset into it (the same in
/// each build) and its reason (x1). A crossing can queue both arrival requests as well as the transition's.
pub const TRANSITION_SITES: [(crate::locations::Location, u64, u32); 3] = [
    (crate::locations::Location::session_transitionAsk, 0x60, 6),
    (crate::locations::Location::session_arrivalAsk, 0x44, 2),
    (crate::locations::Location::session_arrivalAskOther, 0x1b44, 1),
];

// ---- Link ----

/// The vtable the player's record has (other actors share it: the resource name tells Link).
pub fn player_vtable() -> u64 {
    crate::locations::Location::rules_lifeVtable.addr()
}
/// The record's resource record.
pub const PLAYER_RESOURCE: Field<u64> = Field::new(16);
/// The resource's name, its first four bytes: "Play".
pub const RESOURCE_NAME_HEAD: Field<u32> = Field::new(88);
/// "Play" as a little-endian word.
pub const RESOURCE_NAME_HEAD_IS: u32 = 0x7961_6c50;
/// The name's next two bytes: "er".
pub const RESOURCE_NAME_TAIL: Field<u16> = Field::new(92);
/// "er" as a little-endian half-word.
pub const RESOURCE_NAME_TAIL_IS: u16 = 0x7265;
/// The name's end: its NUL ("Player" and nothing more).
pub const RESOURCE_NAME_END: Field<u8> = Field::new(94);

/// `Sequence_IsLoadingBanc`. (also layout::travel)
pub const SEQ_IS_LOADING_BANC: u32 = 0xef2b_60c2;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resource_name_spells_player() {
        let mut b = RESOURCE_NAME_HEAD_IS.to_le_bytes().to_vec();
        b.extend_from_slice(&RESOURCE_NAME_TAIL_IS.to_le_bytes());
        assert_eq!(b, b"Player");
        assert_eq!(RESOURCE_NAME_TAIL.offset(), RESOURCE_NAME_HEAD.offset() + 4);
        assert_eq!(RESOURCE_NAME_END.offset(), RESOURCE_NAME_TAIL.offset() + 2);
    }
}
