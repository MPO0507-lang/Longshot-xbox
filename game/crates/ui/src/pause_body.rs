//! The pause body frame, shared by every registered page.

use crate::draw::{self, DrawList, Quad, Texture, quad};
use crate::style::rgba8;

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct PauseBody {
    pub(crate) rect: [f32; 4],
    pub(crate) viewport: [f32; 4],
    pub(crate) density: f32,
    pub(crate) display: u64,
    pub(crate) input_page: Option<u64>,
}

impl PauseBody {
    fn border(self, scale: f32) -> [f32; 4] {
        [3.0 * scale * self.density; 4]
    }

    pub(crate) fn inner(self, scale: f32) -> [f32; 4] {
        draw::inset(self.rect, self.border(scale))
    }

    pub(crate) fn paint(self, scale: f32, alpha: f32) -> DrawList {
        let mut list = DrawList::new();
        if alpha > 0.0 {
            list.quad(
                Quad {
                    rect: self.rect,
                    kind: quad::SHAPE,
                    color: rgba8(16, 14, 13, 102).map(|c| c * alpha),
                    border_color: rgba8(234, 201, 139, 255).map(|c| c * alpha),
                    border: self.border(scale),
                    ..Quad::default()
                },
                Texture::None,
            );
        }
        list
    }
}
