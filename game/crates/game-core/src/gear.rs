//! Native equipment slots used by the Equipment page. Assignment and clearing use its own operations.

use crate::call::{Caller, OwnThread};
use crate::flags::{GameData, hash};
use crate::locations::Location;
use crate::{items, mem, quick_select, travel};

const EQUIPMENT_LIST: u64 = 1;
const MASK_CATEGORY: u64 = 9;
const ADULT: u64 = 0;
const POUCH_LIVE_EQUIPMENT: u64 = 1136;
const LIVE_TUNIC_SLOT: u64 = 1;

/// A native slot supported by the equipment operations.
#[derive(Clone, Copy)]
pub enum Slot {
    /// The equipped sword.
    Weapon,
    /// The equipped shield.
    Shield,
    /// The equipped tunic.
    Tunic,
    /// The accessory assigned to D-pad Up.
    Accessory,
}

impl Slot {
    fn flag(self) -> u32 {
        hash(match self {
            Self::Weapon => b"PlayerStatus.EquipWeapon",
            Self::Shield => b"PlayerStatus.EquipShield",
            Self::Tunic => b"PlayerStatus.EquipArmor",
            Self::Accessory => b"PlayerStatus.EquipHeadArmor",
        })
    }

    fn matches(self, name: &str) -> bool {
        match self {
            Self::Weapon => name.starts_with("Weapon_Sword_"),
            Self::Shield => name.starts_with("Weapon_Shield_"),
            Self::Tunic => matches!(name, "Armor_Adult_Goron" | "Armor_Adult_Zora"),
            Self::Accessory => name.strip_prefix("Armor_Child_Mask_").is_some_and(|mask| {
                matches!(mask, "Keaton" | "Skull" | "Spooky" | "Bunny" | "Goron" | "Zora" | "Gerudo" | "Truth")
            }),
        }
    }
}

/// Whether this build has the native change and clear routines.
pub fn available() -> bool {
    quick_select::selection_available()
        && [Location::items_equipByName, Location::items_clearEquipment, Location::items_equipmentChanged]
            .into_iter()
            .all(|location| location.func().is_some())
}

/// Whether this build has the native accessory-wear operation.
pub fn wear_available() -> bool {
    available() && Location::items_setAccessoryWorn.func().is_some()
}

/// Whether the game's Equipment list allows this slot and actor now.
pub fn eligible(slot: Slot, actor: &str) -> Option<bool> {
    let context = quick_select::context()?;
    if !slot.matches(actor) {
        return Some(false);
    }
    if matches!(slot, Slot::Accessory) {
        // Category 9 masks share a pouch slot in the native equipment list. Both ages can use a carried mask.
        let owned = items::held(actor)? > 0;
        return if owned { Some(true) } else { Some(items::held(&travel::mask_alias(actor)?)? > 0) };
    }
    Some(quick_select::eligible_name(context, actor, EQUIPMENT_LIST)?.is_some())
}

fn name_frame(caller: &mut OwnThread, name: &str) -> Option<u64> {
    if name.len() >= 64 {
        return None;
    }
    let frame = caller.stack_pointer()?.checked_sub(80)? & !15;
    let mut text = [0; 80];
    text[..8].copy_from_slice(&(frame + 12).to_le_bytes());
    text[8..12].copy_from_slice(&64u32.to_le_bytes());
    text[12..12 + name.len()].copy_from_slice(name.as_bytes());
    mem::write_bytes(frame, 0, &text).then_some(frame)
}

fn apply_inner(slot: Slot, desired: Option<&str>) -> Option<()> {
    let context = quick_select::context()?;
    let current = GameData::current()?.text(slot.flag())?;
    let clear_live_tunic = desired.is_none() && matches!(slot, Slot::Tunic) && context.age == ADULT;
    let name = match desired {
        Some(name) if eligible(slot, name) == Some(true) => name,
        Some(_) => return None,
        None if current.is_empty() && clear_live_tunic => "",
        None if current.is_empty() => return Some(()),
        None if slot.matches(&current) => current.as_str(),
        None => return None,
    };
    if desired == Some(current.as_str()) {
        return Some(());
    }
    if quick_select::context()? != context {
        return None;
    }
    let mut caller = OwnThread;
    if desired.is_some() {
        let frame = name_frame(&mut caller, name)?;
        caller.call_at(Location::items_equipByName.func()?, frame, &[context.pouch, frame, 3, 0, 0]).ok()?;
        caller.call_at(Location::items_equipmentChanged.func()?, frame, &[context.pouch, frame, 1, 0, 0]).ok()?;
        return Some(());
    }

    let live_tunic = if clear_live_tunic {
        Some((Location::items_clearLiveEquipment.func()?, mem::read_ptr(context.pouch, POUCH_LIVE_EQUIPMENT)?))
    } else {
        None
    };
    if !name.is_empty() {
        let frame = name_frame(&mut caller, name)?;
        caller.call_at(Location::items_clearEquipment.func()?, frame, &[context.pouch, frame, 0, 0, 0]).ok()?;
    }
    if let Some((clear_live, equipment)) = live_tunic {
        // Selecting Armor_Adult_Normal in the game clears the adult tunic's live slot.
        let cleared = caller.call(clear_live, &[equipment, LIVE_TUNIC_SLOT, 0]).ok()?;
        if cleared & 1 == 0 {
            return None;
        }
    }
    Some(())
}

/// Apply an eligible native assignment or clear the selected slot.
pub fn apply(slot: Slot, desired: Option<&str>) -> bool {
    apply_inner(slot, desired).is_some()
}

fn set_worn_inner(worn: bool) -> Option<()> {
    let context = quick_select::context()?;
    let manager = GameData::current()?;
    let actor = manager.text(Slot::Accessory.flag())?;
    if !Slot::Accessory.matches(&actor) {
        return None;
    }
    if manager.bool(hash(b"PlayerStatus.IsActiveHeadArmor"))? == worn {
        return Some(());
    }
    if (worn && eligible(Slot::Accessory, &actor) != Some(true)) || quick_select::context()? != context {
        return None;
    }
    let mut caller = OwnThread;
    let frame = name_frame(&mut caller, &actor)?;
    let enabled = u64::from(worn);
    caller.call_at(Location::items_setAccessoryWorn.func()?, frame, &[context.pouch, MASK_CATEGORY, enabled]).ok()?;
    caller.call_at(Location::items_equipmentChanged.func()?, frame, &[context.pouch, frame, enabled]).ok()?;
    Some(())
}

/// Set the assigned accessory's worn state while preserving its assignment.
pub fn set_worn(worn: bool) -> bool {
    set_worn_inner(worn).is_some()
}
