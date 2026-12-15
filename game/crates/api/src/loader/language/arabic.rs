//! Join the Arabic alphabet before measuring it. The game's font lookup takes
//! one code point per glyph. Presentation Forms-B are consecutive in isolated,
//! final, initial, medial order for dual joiners, isolated and final otherwise.
//! Tags, digits and already joined spans pass through unchanged.

fn forms(c: char) -> Option<(u32, bool)> {
    let (base, dual) = match c {
        'آ' => (0xfe81, false),
        'أ' => (0xfe83, false),
        'ؤ' => (0xfe85, false),
        'إ' => (0xfe87, false),
        'ئ' => (0xfe89, true),
        'ا' => (0xfe8d, false),
        'ب' => (0xfe8f, true),
        'ة' => (0xfe93, false),
        'ت'..='خ' => (0xfe95 + 4 * (c as u32 - 0x62a), true),
        'د'..='ز' => (0xfea9 + 2 * (c as u32 - 0x62f), false),
        'س'..='غ' => (0xfeb1 + 4 * (c as u32 - 0x633), true),
        'ـ' => (0x640, true),
        'ف'..='ه' => (0xfed1 + 4 * (c as u32 - 0x641), true),
        'و' => (0xfeed, false),
        'ى' => (0xfeef, false),
        'ي' => (0xfef1, true),
        _ => return None,
    };
    Some((base, dual))
}

pub(super) fn join(text: &str) -> String {
    let mut chars = text.chars().peekable();
    let mut out = String::with_capacity(text.len());
    let mut previous = false;
    while let Some(c) = chars.next() {
        let Some((mut base, mut dual)) = forms(c) else {
            out.push(if c == 'ء' { 'ﺀ' } else { c });
            previous = false;
            continue;
        };
        let next = chars.clone().find(|c| !matches!(c, 'ً'..='ٟ' | 'ٰ'));
        if c == 'ل'
            && let Some(alef @ ('آ' | 'أ' | 'إ' | 'ا')) = chars.peek().copied()
        {
            base = match alef {
                'آ' => 0xfef5,
                'أ' => 0xfef7,
                'إ' => 0xfef9,
                _ => 0xfefb,
            };
            dual = false;
            chars.next();
        }
        let following = dual && next.and_then(forms).is_some();
        let code = base + u32::from(previous) + 2 * u32::from(following);
        out.push(if c == 'ـ' { c } else { char::from_u32(code).unwrap_or(c) });
        while let Some(mark @ ('ً'..='ٟ' | 'ٰ')) = chars.peek().copied() {
            out.push(mark);
            chars.next();
        }
        previous = following;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::join;
    #[test]
    fn join_before_measuring_and_keep_tags_and_prejoined_text() {
        assert_eq!(join("ببت"), "ﺑﺒﺖ");
        assert_eq!(join("لا بلا"), "ﻻ ﺑﻼ");
        assert_eq!(join("بَت"), "ﺑَﺖ");
        let text = "{tag:1.2:00}ﺑﻼ 42{/tag:1.2}\nABC";
        assert_eq!(join(text), text);
    }
}
