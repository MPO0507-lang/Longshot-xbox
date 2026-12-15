//! Position joined Arabic text after the game has measured and wrapped it.
//! The language loader supplies presentation forms before measurement. At this
//! point only the horizontal positions can change without invalidating layout.

mod bidi;

use crate::{layout::arabic as layout, mem};
use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

/// Set once at startup from the active mod language, before any boxes are drawn.
pub fn enable(active: bool) {
    ENABLED.store(active, Ordering::Relaxed);
}

/// Whether the active game language is Arabic.
#[must_use]
pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// A letter of the title fonts' second Arabic face: U+06xx at U+F1xx, Presentation Forms-B at U+F2xx. Place names
/// are stored with these codes, which the button prompts also give out for their icons.
#[must_use]
pub fn title_letter(code: u32) -> bool {
    bidi::title(code)
}

pub(crate) fn on_layout(cx: &mut game_sites::SiteCx<'_, '_>) -> i32 {
    if ENABLED.load(Ordering::Relaxed) {
        let g = cx.guest();
        let _ = position(g.x(layout::BOX_REG), g.sp());
    }
    0
}

struct Glyph {
    record: u64,
    line: i16,
    ch: char,
    start: f32,
    end: f32,
    lead: f32,
    x: f32,
}

fn position(pane: u64, sp: u64) -> Option<()> {
    let style = sp.checked_add(layout::STYLE)?;
    let object = pane.checked_add(layout::OBJECT)?;
    let flags = layout::FLAGS.read(style)?;
    let count = layout::COUNT.read(object)?;
    if flags & 0x18 != 0 || !(1..=16384).contains(&count) {
        return None; // vertical, along a path, empty or implausible
    }
    let compact = layout::COMPACT.read(object)? != 0;
    let format = if compact { layout::SMALL } else { layout::FULL };
    let pages = layout::PAGES.read_ptr(object)?;
    let mut glyphs = Vec::with_capacity(count as usize);
    let mut page = 0;
    for i in 0..count as u64 {
        let slot = i % layout::PER_PAGE;
        if slot == 0 {
            page = mem::read_ptr(pages, i / layout::PER_PAGE * 8)?;
        }
        let record = page.checked_add(slot * format.stride)?;
        let line = format.line.read(record)?;
        if line < 0 || (!compact && layout::RUBY.read(record)? >= 0) {
            continue;
        }
        let ch = bidi::character(format.code.read(record)?);
        let x = format.x.read(record)?;
        let scale = format.scale.read(record)?;
        let extra = if compact { 0.0 } else { layout::EXTRA.read(record)? };
        let advance = format.advance.read(record)?;
        let (offset, bearing) = if flags & (1 << 19) == 0 {
            (format.offset.read(record)?, format.bearing.read(record)?)
        } else {
            (0.0, 0.0)
        };
        let lead = scale * (extra + offset);
        let start = x - lead;
        let end = x + scale * (advance + bearing - offset);
        if !start.is_finite() || !end.is_finite() {
            return None;
        }
        glyphs.push(Glyph { record, line, ch, start, end, lead, x });
    }
    if !glyphs.iter().any(|g| bidi::arabic(g.ch)) {
        return None;
    }
    let width = layout::WIDTH.read(style)?;
    let height = layout::HEIGHT.read(style)?;
    let size = layout::FONT_SIZE.read(style)?;
    // Text-sized bubbles and icon labels follow their widest line. Choice buttons
    // and save dates are fixed panels even though their boxes are short.
    let bubble = height < 2.0 * size && !matches!((width, height), (612.0, 90.0) | (486.0, 60.0));
    let right = if bubble {
        glyphs.iter().map(|g| g.end).reduce(f32::max)
    } else if flags & 0x3000 == 0 && width > 1.0 && width < 100_000.0 && prose(&glyphs) {
        Some(width)
    } else {
        None
    };
    for line in glyphs.chunk_by_mut(|a, b| a.line == b.line) {
        reorder(line, right);
    }
    if glyphs.iter().all(|g| g.x.is_finite()) {
        for g in glyphs {
            format.x.write(g.record, g.x).then_some(())?;
        }
    }
    Some(())
}

fn prose(glyphs: &[Glyph]) -> bool {
    let mut words = 0;
    let mut word = false;
    let mut line = None;
    let (mut previous, mut last) = (' ', ' ');
    for g in glyphs {
        let c = g.ch;
        let letter = c.is_alphanumeric();
        if letter && !word {
            words += 1;
        }
        word = letter;
        if c.is_whitespace() || c.is_control() || c == '\u{200b}' {
            continue;
        }
        if words >= 5 || line.is_some_and(|l| l != g.line) {
            return true;
        }
        line = Some(g.line);
        if !"\"'()[]{}«»‘’“”‹›".contains(c) {
            (previous, last) = (last, c);
        }
    }
    words > 0 && (matches!(last, '!' | '?' | '؟' | '۔' | '‼' | '⁉') || (last == '.' && previous != '.'))
}

fn reorder(line: &mut [Glyph], right: Option<f32>) {
    let ltr = bidi::directions(line.iter().map(|g| g.ch));
    let mut pen = line[0].start + right.map_or(0.0, |r| r - line[line.len() - 1].end);
    let mut end = line.len();
    while end > 0 {
        let mut start = end - 1;
        if ltr[start] {
            while start > 0 && ltr[start - 1] {
                start -= 1;
            }
        }
        for k in start..end {
            // Keep the game's spacing between neighbours, including negative kerning.
            let gap = if k == 0 { 0.0 } else { line[k].start - line[k - 1].end };
            let g = &mut line[k];
            g.x = pen + (if ltr[k] { gap } else { 0.0 }) + g.lead;
            pen += g.end - g.start + gap;
        }
        end = start;
    }
}

#[cfg(test)]
mod tests;
