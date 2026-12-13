//! Visual overrides of the four shortcut pictures in the player's D-pad layout.
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

use game_sites::{Handler, SiteCx, SiteId};

use crate::mem::{self, Field};

const DRAW: &str = "hud.dpadIcon";
const PANE_LAYOUT: Field<u64> = Field::new(0x18);
const PANE_POS: [Field<f32>; 2] = [Field::new(0x4c), Field::new(0x50)];
const PANE_SIZE: u64 = 0xb0;
const LAYOUT_PANES: Field<u64> = Field::new(0x100);
const LAYOUT_COUNT: Field<u16> = Field::new(0x13c);
const LAYOUT_RESOURCE: Field<u64> = Field::new(0xf8);
const RESOURCE_NAME: Field<u64> = Field::new(0x18);
const RESOURCE_NAMES: Field<u64> = Field::new(0x20);
const GUIDE: &[u8] = b"PaGuideCross_00\0";
const VISIBLE: u32 = 1;

/// A position around the gameplay D-pad.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Direction {
    /// Headgear.
    Up,
    /// Boots.
    Down,
    /// Ocarina.
    Left,
    /// Navi.
    Right,
}

impl Direction {
    const ALL: [Self; 4] = [Self::Up, Self::Down, Self::Left, Self::Right];
    const fn pane(self) -> &'static [u8] {
        match self {
            Self::Up => b"N_Up_00\0",
            Self::Down => b"N_Down_00\0",
            Self::Left => b"N_Ocarina_00\0",
            Self::Right => b"N_Navi_00\0",
        }
    }

    // The top and bottom parts are offset inside their animation groups. Navi's visible drawing is also
    // offset inside its group. The ocarina group's origin is centred on its artwork.
    const fn picture(self) -> (u64, &'static [u8]) {
        match self {
            Self::Up => (1, b"Pa_Up_00\0"),
            Self::Down => (1, b"Pa_Down_00\0"),
            Self::Left => (0, self.pane()),
            Self::Right => (3, b"P_Navi_01\0"),
        }
    }

    /// Find a direction by its public HUD element name.
    pub const fn parse(name: &str) -> Option<Self> {
        match name.as_bytes() {
            b"dpadUp" => Some(Self::Up),
            b"dpadDown" => Some(Self::Down),
            b"dpadLeft" => Some(Self::Left),
            b"dpadRight" => Some(Self::Right),
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    xy: [f32; 2],
    drawn_ns: i64,
}

// Main-thread handles publish the hidden slots. Render workers only read the mask and publish anchors.
static HIDDEN: AtomicU8 = AtomicU8::new(0);
static ANCHORS: Mutex<[Option<Anchor>; 4]> = Mutex::new([None; 4]);
static PROJECTION: AtomicU64 = AtomicU64::new(0x3f80_0000_3f80_0000);

/// Whether the game's build places the draw hook.
pub fn available() -> bool {
    game_sites::placed(DRAW)
}

/// Publish the newest request for this direction. Install the hot site's owner only while an icon is hidden.
pub fn visible(direction: Direction, visible: bool) {
    let bit = 1 << (direction as u8);
    let old = if visible { HIDDEN.fetch_and(!bit, Ordering::Relaxed) } else { HIDDEN.fetch_or(bit, Ordering::Relaxed) };
    let new = if visible { old & !bit } else { old | bit };
    if (old == 0) != (new == 0)
        && let Some(site) = SiteId::by_name(DRAW)
    {
        let _ = game_sites::chain::set_owner(site, (new != 0).then_some(Handler::Fn(on_draw)));
    }
    if visible {
        ANCHORS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)[direction as usize] = None;
    }
}

/// The gameplay HUD projection the last present set up, as multiples of the game's stock scale.
pub fn projection(x: f32, y: f32) {
    let scale = |v| if v > 0.0 { v } else { 1.0 };
    let packed = u64::from(scale(x).to_bits()) | (u64::from(scale(y).to_bits()) << 32);
    PROJECTION.store(packed, Ordering::Relaxed);
}

/// The last drawn anchor, in the same virtual pixels as a mod HUD. The inactive HUD has no anchor.
pub fn anchor(direction: Direction, w: f32, h: f32) -> Option<[f32; 2]> {
    if HIDDEN.load(Ordering::Relaxed) & (1 << direction as u8) == 0 || crate::pause::hud_hidden() {
        return None;
    }
    let a = ANCHORS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)[direction as usize]?;
    if host_sys::time::now_ns().saturating_sub(a.drawn_ns) > 100_000_000 {
        return None;
    }
    let packed = PROJECTION.load(Ordering::Relaxed);
    let qx = f32::from_bits(packed as u32);
    let qy = f32::from_bits((packed >> 32) as u32);
    Some([(0.5 + a.xy[0] * qx / 3840.0) * w, (0.5 - a.xy[1] * qy / 2160.0) * h])
}

fn name_is(ptr: u64, name: &[u8]) -> bool {
    let mut bytes = [0; GUIDE.len()];
    let bytes = &mut bytes[..name.len()];
    mem::read_bytes(ptr, 0, bytes) && bytes == name
}

fn shortcut_at(pane: u64, mask: u8) -> Option<(Direction, Option<u64>)> {
    let layout = PANE_LAYOUT.read_ptr(pane)?;
    let resource = LAYOUT_RESOURCE.read_ptr(layout)?;
    if !name_is(RESOURCE_NAME.read_ptr(resource)?, GUIDE) {
        return None;
    }
    let panes = LAYOUT_PANES.read_ptr(layout)?;
    let offset = pane.checked_sub(panes)?;
    let index = offset / PANE_SIZE;
    let count = u64::from(LAYOUT_COUNT.read(layout)?);
    if offset % PANE_SIZE != 0 || index >= count {
        return None;
    }
    let names = RESOURCE_NAMES.read_ptr(resource)?;
    let name = mem::read_ptr(names, index * 8)?;
    let direction = Direction::ALL.into_iter().find(|&d| mask & (1 << d as u8) != 0 && name_is(name, d.pane()))?;
    let (after, picture) = direction.picture();
    let at = index + after;
    let anchor = (at < count)
        .then(|| mem::read_ptr(names, at * 8))
        .flatten()
        .filter(|&ptr| name_is(ptr, picture))
        .map(|_| panes + at * PANE_SIZE);
    Some((direction, anchor))
}

/// The native draw iterator will skip an invisible pane's entire subtree. Change the tested register alone, so
/// releasing a request reveals the current native state, including changes made while the picture was hidden.
fn on_draw(cx: &mut SiteCx<'_, '_>) -> i32 {
    let mask = HIDDEN.load(Ordering::Relaxed);
    let g = cx.guest();
    let pane = g.x(0);
    if mask != 0
        && let Some((direction, picture)) = shortcut_at(pane, mask)
    {
        if let Some(picture) = picture
            && let [Some(x), Some(y)] = PANE_POS.map(|position| position.read(picture))
            && x.is_finite()
            && y.is_finite()
        {
            ANCHORS.lock().unwrap_or_else(std::sync::PoisonError::into_inner)[direction as usize] =
                Some(Anchor { xy: [x, y], drawn_ns: host_sys::time::now_ns() });
        }
        g.set_w(8, g.w(8) & !VISIBLE);
    }
    cx.next()
}

#[cfg(test)]
mod tests {
    use super::*;
    use host_sys::fake;

    #[test]
    fn hud_dpad_only_hides_the_requested_pane_of_the_shortcut_layout() {
        let layout = 0x9106_0000;
        fake::map(layout, 0x5000);
        let resource = layout + 0x1000;
        let names = layout + 0x2000;
        let panes = layout + 0x3000;
        let layout_name = layout + 0x4000;
        fake::write(layout_name, GUIDE);
        assert!(LAYOUT_PANES.write(layout, panes));
        assert!(LAYOUT_COUNT.write(layout, 5));
        assert!(LAYOUT_RESOURCE.write(layout, resource));
        assert!(RESOURCE_NAME.write(resource, layout_name));
        assert!(RESOURCE_NAMES.write(resource, names));
        for (index, direction) in Direction::ALL.into_iter().enumerate() {
            let i = index as u64;
            let name = layout_name + 0x100 + 32 * i;
            let pane = panes + PANE_SIZE * i;
            fake::write(name, direction.pane());
            fake::write_u64(names + i * 8, name);
            assert!(PANE_LAYOUT.write(pane, layout));
            let bit = 1 << (direction as u8);
            assert_eq!(shortcut_at(pane, bit).map(|(direction, _)| direction), Some(direction));
            assert_eq!(shortcut_at(pane, !bit), None);
        }
        let glyph = panes + PANE_SIZE * 4;
        let glyph_name = layout_name + 0x200;
        assert!(PANE_LAYOUT.write(glyph, layout));
        fake::write(glyph_name, b"T_ShortCutUD_00\0");
        fake::write_u64(names + 4 * 8, glyph_name);
        assert_eq!(shortcut_at(glyph, 0xf), None);
        fake::write(glyph_name, Direction::Right.picture().1);
        assert!(LAYOUT_COUNT.write(layout, 7));
        fake::write_u64(names + 6 * 8, glyph_name);
        let right = panes + PANE_SIZE * 3;
        assert_eq!(shortcut_at(right, 0xf), Some((Direction::Right, Some(panes + PANE_SIZE * 6))));
        fake::write(layout_name, b"AnotherLayout_0\0");
        assert_eq!(shortcut_at(panes, 0xf), None);
    }
}
