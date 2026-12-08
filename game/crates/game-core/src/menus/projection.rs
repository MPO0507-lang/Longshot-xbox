//! The fitted native pause canvas, shared by mouse navigation and pause-page overlays.

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use super::Rect;

pub(super) fn pause_picture_aspect() -> f32 {
    let (out_w, out_h) = host_sys::info::wide_out();
    if out_w > 0 && out_h > 0 { out_w as f32 / out_h as f32 } else { 16.0 / 9.0 }
}

/// The projection applied to the pause canvas by the Widescreen mod, before the picture is fitted.
static PAUSE_PROJECTION: AtomicU64 = AtomicU64::new(0x3f80_0000_3f80_0000);

/// Publish the pause screen's current projection for native and mod hit testing.
pub fn set_pause_projection(x: f32, y: f32, extra: f32, right_extra: f32, fit: f32) {
    PAUSE_PROJECTION.store(u64::from(x.to_bits()) << 32 | u64::from(y.to_bits()), Ordering::Relaxed);
    PAUSE_EXTENSION.store(extra.to_bits(), Ordering::Relaxed);
    PAUSE_LAYOUT_FIT.store(u64::from(right_extra.to_bits()) << 32 | u64::from(fit.to_bits()), Ordering::Relaxed);
}

static PAUSE_EXTENSION: AtomicU32 = AtomicU32::new(0);
static PAUSE_LAYOUT_FIT: AtomicU64 = AtomicU64::new(0x0000_0000_3f80_0000);

pub(crate) fn pause_extension() -> f32 {
    f32::from_bits(PAUSE_EXTENSION.load(Ordering::Relaxed))
}

pub(crate) fn pause_layout_fit() -> (f32, f32) {
    let layout = PAUSE_LAYOUT_FIT.load(Ordering::Relaxed);
    #[allow(clippy::cast_possible_truncation, reason = "the low half holds the sublayout fit")]
    (f32::from_bits((layout >> 32) as u32), f32::from_bits(layout as u32))
}

pub(super) fn pause_viewport(width: f32, height: f32) -> PauseViewport {
    let projection = PAUSE_PROJECTION.load(Ordering::Relaxed);
    let x = f32::from_bits((projection >> 32) as u32);
    #[allow(clippy::cast_possible_truncation, reason = "the low half is the y scale")]
    let y = f32::from_bits(projection as u32);
    PauseViewport::new(width, height, pause_picture_aspect(), [x, y])
}

/// The fitted game picture in window pixels and the scale of native pause panes within it.
#[derive(Clone, Copy)]
pub(super) struct PauseViewport {
    origin: [f32; 2],
    size: [f32; 2],
    pub(super) pixels_per_unit: [f32; 2],
}

impl PauseViewport {
    pub(super) fn new(width: f32, height: f32, aspect: f32, projection: [f32; 2]) -> Self {
        let size = pause_picture_size(width, height, aspect);
        Self {
            origin: [((width - size[0]) * 0.5).floor(), ((height - size[1]) * 0.5).floor()],
            size,
            pixels_per_unit: [size[0] * projection[0] / 3840.0, size[1] * projection[1] / 2160.0],
        }
    }

    pub(super) fn contains(self, x: f32, y: f32) -> bool {
        (self.origin[0]..self.origin[0] + self.size[0]).contains(&x)
            && (self.origin[1]..self.origin[1] + self.size[1]).contains(&y)
    }

    fn center(self) -> [f32; 2] {
        [self.origin[0] + self.size[0] * 0.5, self.origin[1] + self.size[1] * 0.5]
    }

    pub(super) fn layout_point(self, x: f32, y: f32) -> (f32, f32) {
        let [cx, cy] = self.center();
        ((x - cx) / self.pixels_per_unit[0], (cy - y) / self.pixels_per_unit[1])
    }

    pub(super) fn tab_point(self, x: f32, y: f32) -> (f32, f32) {
        let [cx, cy] = self.center();
        let scale = 2160.0 / pause_header_height(self.size);
        ((x - cx) * scale, (cy - y) * scale)
    }

    /// Project a visible native pane. A hidden pane can still hold its offscreen parking transform
    /// until the game next lays it out.
    pub(super) fn project_visible_rect(self, rect: Rect, scale: f32) -> Option<[f32; 4]> {
        let projected = self.project_rect(rect, scale);
        let [left, top, width, height] = projected;
        let [picture_left, picture_top] = self.origin.map(|unit| unit / scale);
        let [picture_width, picture_height] = self.size.map(|unit| unit / scale);
        (projected.into_iter().all(f32::is_finite)
            && width > 0.0
            && height > 0.0
            && left < picture_left + picture_width
            && left + width > picture_left
            && top < picture_top + picture_height
            && top + height > picture_top)
            .then_some(projected)
    }

    pub(super) fn project_rect(self, rect: Rect, scale: f32) -> [f32; 4] {
        let [cx, cy] = self.center();
        let [x, y] = self.pixels_per_unit;
        [
            (cx + rect.x0 * x) / scale,
            (cy - rect.y1 * y) / scale,
            (rect.x1 - rect.x0) * x / scale,
            (rect.y1 - rect.y0) * y / scale,
        ]
    }
}

pub(super) fn pause_picture_size(width: f32, height: f32, aspect: f32) -> [f32; 2] {
    [width.min((height * aspect).round()), height.min((width / aspect).round())]
}

/// The fitted picture's bounds for a HUD panel aligned with the game's menus, in window pixels.
pub fn game_hud_bounds(width: f32, height: f32, centred: bool) -> [f32; 4] {
    let view = PauseViewport::new(width, height, pause_picture_aspect(), [1.0, 1.0]);
    let [picture_w, picture_h] = view.size;
    let menu_w = if centred { picture_w.min(picture_h * (16.0 / 9.0)) } else { picture_w };
    [view.origin[0] + (picture_w - menu_w) * 0.5, view.origin[1], menu_w, picture_h]
}

pub(super) fn pause_header_height([picture_w, picture_h]: [f32; 2]) -> f32 {
    // The category strip's controls stay in the middle 16:9 canvas.
    picture_h.min(picture_w * (9.0 / 16.0))
}
