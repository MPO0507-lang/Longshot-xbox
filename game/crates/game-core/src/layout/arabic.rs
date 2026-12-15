//! Horizontal text records on e0f3ccfa. At text.boxLaidOut the call just made took
//! x19 + 0x10 (object) and sp + 0x58 (style). Each page holds 1024 glyphs.
//! The compact form omits the ruby link and the extra leading adjustment.

use crate::mem::Field;

/// The register holding the text box pane.
pub const BOX_REG: usize = 19;
/// Text object in the pane.
pub const OBJECT: u64 = 0x10;
/// Style on the guest stack.
pub const STYLE: u64 = 0x58;
/// Array of glyph page pointers.
pub const PAGES: Field<u64> = Field::new(0x20);
/// Signed glyph count.
pub const COUNT: Field<i32> = Field::new(0x9c);
/// Whether records use the short form.
pub const COMPACT: Field<u8> = Field::new(0xc5);
/// Writing mode, alignment and bearing flags.
pub const FLAGS: Field<u32> = Field::new(0x84);
/// Nominal font size.
pub const FONT_SIZE: Field<f32> = Field::new(0x50);
/// Layout width.
pub const WIDTH: Field<f32> = Field::new(0x58);
/// Layout height.
pub const HEIGHT: Field<f32> = Field::new(0x5c);
/// A nonnegative index links ruby text.
pub const RUBY: Field<i32> = Field::new(0x3c);
/// Extra leading adjustment.
pub const EXTRA: Field<f32> = Field::new(0x78);
/// Records per page.
pub const PER_PAGE: u64 = 1024;

/// Glyph metrics for one storage format.
pub struct Record {
    /// Distance between adjacent records.
    pub stride: u64,
    /// Character as measured.
    pub code: Field<u32>,
    /// Trailing bearing.
    pub bearing: Field<f32>,
    /// Horizontal offset.
    pub offset: Field<f32>,
    /// Advance width.
    pub advance: Field<f32>,
    /// Draw position.
    pub x: Field<f32>,
    /// Horizontal scale.
    pub scale: Field<f32>,
    /// Line number, negative for hidden glyphs.
    pub line: Field<i16>,
}

/// Standard records.
pub const FULL: Record = Record {
    stride: 0xa0,
    code: Field::new(8),
    bearing: Field::new(0x10),
    offset: Field::new(0x14),
    advance: Field::new(0x18),
    x: Field::new(0x7c),
    scale: Field::new(0x84),
    line: Field::new(0x8e),
};

/// Compact records.
pub const SMALL: Record = Record {
    stride: 0x48,
    code: Field::new(0),
    bearing: Field::new(8),
    offset: Field::new(0xc),
    advance: Field::new(0x10),
    x: Field::new(0x24),
    scale: Field::new(0x2c),
    line: Field::new(0x36),
};
