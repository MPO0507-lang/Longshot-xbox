//! Shadow resolution (the hook site `shadow.cascadeSize`, after the game rounded this frame's cascade size to a
//! multiple of 8, before it stores it; x19 the shadow object) and steady sun shadows (`shadow.fitBasis`, x19 the
//! cascade, after the light basis main+0x713620; `shadow.fitBox`, x20 the cascade, where the box fit's modes meet,
//! main+0x713efc).
//!
//! The fields this mod reads and writes, its own (they were `game_core::layout`'s: the core names no mod), and the
//! addresses, by their named locations. The fields are build e0f3ccfa's; each step of the scene's chain checks the vtable
//! it reaches, so a build whose fields moved declines there.

use game_core::locations::Location;
use game_core::mem::Field;

/// The shadow object, at `shadow.cascadeSize`.
pub const SHADOW_REG: usize = 19;
/// The rounded size (w23).
pub const SIZE_REG: usize = 23;
/// The sun's shadow object's vtable (the named location shadows.sunClass; 0 in a build that names none).
pub fn sun_shadow_vtable() -> u64 {
    Location::shadows_sunClass.addr()
}
/// The largest of the game's running quality level's entries (the size it uses is 1600).
pub const SIZE_HIGH: u32 = 2200;
/// The game's highest level's size.
pub const SIZE_HIGHEST: u32 = 3072;

/// The sun's view, at `shadow.fitSplits` (the cascade fit's start, main+0x712f68).
pub const FIT_SPLITS_REG: usize = 19;
/// The view's cascades asked for (the fit clamps it to at least 1, main+0x712f6c).
pub const VIEW_CASCADES: Field<u32> = Field::new(0x250);
/// The cascades the view has (3 in Hyrule Field).
pub const VIEW_CASCADES_HELD: Field<u32> = Field::new(0x388);
/// The view's split array: the near plane, the splits, the far plane, one a cascade apart (the area's lighting's,
/// copied every frame).
pub const VIEW_SPLITS: Field<u64> = Field::new(0x330);
/// The view's overlap of each cascade with the next (a metre each in Hyrule Field).
pub const VIEW_OVERLAPS: Field<u64> = Field::new(0x378);

/// The cascade, at `shadow.fitBasis`.
pub const FIT_BASIS_REG: usize = 19;
/// The cascade, at `shadow.fitBox`.
pub const FIT_BOX_REG: usize = 20;
/// The slice's bounds at `shadow.fitBox`: min x (s5), max x (s4), min y (s2), max y (s3).
pub const FIT_BOX_VREGS: [usize; 4] = [5, 4, 2, 3];
/// The pointer to the scene (shadows.sceneSlot).
pub fn scene_slot() -> u64 {
    Location::shadows_sceneSlot.addr()
}
/// The scene's vtable (shadows.sceneClass).
pub fn scene_vtable() -> u64 {
    Location::shadows_sceneClass.addr()
}
/// The scene's renderer.
pub const SCENE_RENDERER: Field<u64> = Field::new(0x1e8);
/// The renderer's vtable (shadows.rendererClass).
pub fn renderer_vtable() -> u64 {
    Location::shadows_rendererClass.addr()
}
/// The renderer's sun shadow object (its vtable [`sun_shadow_vtable`]).
pub const RENDERER_SUN: Field<u64> = Field::new(0xb30);
/// The sun shadow's state.
pub const SUN_STATE: Field<u64> = Field::new(8);
/// The sun shadow's map size, texels a side.
pub const SUN_MAP_SIZE: Field<u32> = Field::new(0xe0);
/// The state's view.
pub const STATE_VIEW: Field<u64> = Field::new(0xd60);
/// The view's cascade 0.
pub const VIEW_CASCADE0: Field<u64> = Field::new(0x390);
/// The cascade's warp after the basis: a 4x4 float matrix, none but the depth axis's sign on the nearest.
pub const CASCADE_WARP: u64 = 0x188;
/// The cascade's light basis: three rows of four floats (row 2 the sun's direction, each row's last its origin).
pub const CASCADE_BASIS: u64 = 0x158;
/// The slice's near distance.
pub const CASCADE_NEAR: Field<f32> = Field::new(0x144);
/// The slice's far distance.
pub const CASCADE_FAR: Field<f32> = Field::new(0x154);
/// The view's projection: its across scale ...
pub const CASCADE_P00: Field<f32> = Field::new(0x318);
/// ... and its up scale.
pub const CASCADE_P11: Field<f32> = Field::new(0x318 + 0x14);
/// The camera's view: three rows of four floats, world to view.
pub const CASCADE_VIEW: u64 = 0x2e8;
