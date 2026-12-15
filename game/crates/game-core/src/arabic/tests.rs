use super::*;
use host_sys::fake;

fn visual(text: &str) -> String {
    let mut line: Vec<_> = text
        .chars()
        .enumerate()
        .map(|(i, ch)| Glyph { record: 0, line: 0, ch, start: i as f32, end: (i + 1) as f32, lead: 0.0, x: i as f32 })
        .collect();
    reorder(&mut line, None);
    line.sort_by(|a, b| a.x.total_cmp(&b.x));
    line.into_iter().map(|g| g.ch).collect()
}

#[test]
fn mixed_runs_keep_digits_latin_and_icons_in_order() {
    assert_eq!(visual("ب 12:34% ت"), "ت 12:34% ب");
    assert_eq!(visual("ب ABC 15 ت"), "ت ABC 15 ب");
    assert_eq!(visual("ب \u{e000}\u{e001} ت"), "ت \u{e000}\u{e001} ب");
    assert_eq!(visual("ب ٣.٥ ت"), "ت ٣.٥ ب");
    assert_eq!(bidi::character(0xf28f), 'ﺏ');
    assert_eq!(bidi::character(0xf128), 'ب');
}

#[test]
fn the_two_record_sizes_move_only_visible_horizontal_arabic() {
    for compact in [false, true] {
        fake::reset();
        let pane = 0x10_0000;
        let sp = pane + 0x400;
        let pages = pane + 0x800;
        let page = pane + 0x1000;
        fake::map(pane, 0x4000);
        let obj = pane + layout::OBJECT;
        let style = sp + layout::STYLE;
        let f = if compact { layout::SMALL } else { layout::FULL };
        assert!(layout::PAGES.write(obj, pages));
        fake::write_u64(pages, page);
        assert!(layout::COUNT.write(obj, 5));
        assert!(layout::COMPACT.write(obj, u8::from(compact)));
        assert!(layout::WIDTH.write(style, 100.0));
        let at = |i: u64| page + i * f.stride;
        for i in 0..5 {
            let r = at(i);
            if !compact {
                assert!(layout::RUBY.write(r, -1));
            }
            assert!(f.code.write(r, 'a' as u32));
            assert!(f.scale.write(r, 1.0));
            assert!(f.advance.write(r, 10.0));
            assert!(f.line.write(r, (i / 2) as i16));
            assert!(f.x.write(r, (i % 2) as f32 * 10.0));
        }
        assert!(f.line.write(at(4), -1));
        assert!(position(pane, sp).is_none());
        assert_eq!(f.x.read(page), Some(0.0));
        assert!(f.code.write(page, 0xf28f));
        assert!(layout::FLAGS.write(style, 0x18));
        assert!(position(pane, sp).is_none());
        assert_eq!(f.x.read(page), Some(0.0));
        assert!(layout::FLAGS.write(style, 0));
        position(pane, sp).unwrap();
        assert_eq!(f.x.read(page), Some(90.0));
        assert_eq!(f.x.read(at(1)), Some(80.0));
        assert_eq!(f.x.read(at(2)), Some(80.0));
        assert_eq!(f.x.read(at(3)), Some(90.0));
        assert_eq!(f.x.read(at(4)), Some(0.0));
        assert_eq!(f.code.read(page), Some(0xf28f));
        assert!(layout::COUNT.write(obj, i32::MAX));
        assert!(position(pane, sp).is_none());
    }
}

#[test]
fn non_arabic_layout_keeps_every_record_byte() {
    for f in [layout::SMALL, layout::FULL] {
        fake::reset();
        let pane = 0x10_0000;
        let sp = pane + 0x400;
        let pages = pane + 0x800;
        let page = pane + 0x1000;
        let text = "Next Épée 次へ 42 \u{e000}";
        fake::map(pane, 0x4000);
        let obj = pane + layout::OBJECT;
        assert!(layout::PAGES.write(obj, pages));
        fake::write_u64(pages, page);
        assert!(layout::COUNT.write(obj, text.chars().count() as i32));
        let compact = f.stride == layout::SMALL.stride;
        assert!(layout::COMPACT.write(obj, u8::from(compact)));
        for (i, ch) in text.chars().enumerate() {
            let r = page + i as u64 * f.stride;
            if !compact {
                assert!(layout::RUBY.write(r, -1));
            }
            assert!(f.code.write(r, ch as u32));
            assert!(f.x.write(r, 7.5 * i as f32));
            assert!(f.scale.write(r, 1.0));
            assert!(f.advance.write(r, 7.5));
        }
        let before = fake::read(pane, 0x4000);
        assert!(position(pane, sp).is_none());
        assert_eq!(fake::read(pane, before.len()), before);
    }
}

#[test]
fn a_line_crossing_pages_preserves_the_bearings_and_skips_ruby() {
    fake::reset();
    let pane = 0x10_0000;
    let obj = pane + layout::OBJECT;
    let sp = pane + 0x400;
    let style = sp + layout::STYLE;
    let pages = pane + 0x800;
    let first = pane + 0x1000;
    let second = pane + 0x30000;
    let f = layout::FULL;
    let last = first + (layout::PER_PAGE - 1) * f.stride;
    fake::map(pane, 0x31000);
    assert!(layout::PAGES.write(obj, pages));
    assert!(layout::COUNT.write(obj, 1025));
    fake::write_u64(pages, first);
    assert!(layout::WIDTH.write(style, 500.0));
    assert!(layout::HEIGHT.write(style, 40.0));
    assert!(layout::FONT_SIZE.write(style, 30.0));
    // Zero-initialized full records have a ruby link, so only these two are visible.
    for (r, x) in [(last, 7.0), (second, 21.0)] {
        assert!(layout::RUBY.write(r, -1));
        assert!(f.x.write(r, x));
        assert!(f.scale.write(r, 1.0));
        assert!(f.advance.write(r, 10.0));
        assert!(f.offset.write(r, 2.0));
        assert!(f.code.write(r, 'ب' as u32));
    }
    // A missing second page must not leave the first page half changed.
    assert!(position(pane, sp).is_none());
    assert_eq!(f.x.read(last), Some(7.0));
    fake::write_u64(pages + 8, second);
    position(pane, sp).unwrap();
    assert_eq!(f.x.read(last), Some(21.0));
    assert_eq!(f.x.read(second), Some(7.0));
    assert_eq!(f.x.read(first), Some(0.0));
}

#[test]
fn title_letters_are_the_two_private_use_blocks() {
    for code in [0xf100, 0xf128, 0xf28f, 0xf2fc, 0xf2ff] {
        assert!(title_letter(code), "U+{code:04X}");
    }
    for code in [0xe040, 0xf0ff, 0xf300, 0xf700, 0x628, 0xfe8f] {
        assert!(!title_letter(code), "U+{code:04X}");
    }
}
