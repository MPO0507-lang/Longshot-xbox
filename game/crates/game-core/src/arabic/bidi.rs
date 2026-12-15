//! Bidirectional runs within one already wrapped line. The base level is right to left.
//! The game has already chosen the glyphs. Their logical indices, including the indices
//! of icons and characters not yet revealed by the typewriter, must never change.

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Right,
    Left,
    Number,
    Separator,
    Sign,
    Currency,
    Neutral,
}
use Class::{Currency, Left, Neutral, Number, Right, Separator, Sign};

// Title fonts can put their second Arabic face in two private-use blocks.
pub(super) fn title(code: u32) -> bool {
    matches!(code, 0xf100..=0xf2ff)
}

pub(super) fn character(code: u32) -> char {
    char::from_u32(match code {
        0xf100..=0xf1ff => code - 0xf100 + 0x600,
        0xf200..=0xf2ff => code - 0xf200 + 0xfe00,
        _ => code,
    })
    .unwrap_or(char::REPLACEMENT_CHARACTER)
}

pub(super) fn arabic(c: char) -> bool {
    matches!(c, '\u{600}'..='\u{6ff}' | '\u{750}'..='\u{77f}' | '\u{8a0}'..='\u{8ff}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}')
}

fn class(c: char) -> Class {
    match c {
        '0'..='9' | '٠'..='٩' | '۰'..='۹' | '０'..='９' => Number,
        '+' | '-' => Sign,
        '#' | '$' | '%' => Currency,
        ',' | '.' | '/' | ':' | '،' | '\u{a0}' => Separator,
        _ if arabic(c) => Right,
        '\u{e000}'..='\u{f8ff}' => Left, // button icons
        _ if c.is_alphabetic() => Left,
        _ => Neutral,
    }
}

// The weak and neutral rules needed here (UAX #9 W4-W7, N1-N2). Numbers after
// Arabic run left to right but act as right-to-left neighbours of punctuation.
pub(super) fn directions(chars: impl Iterator<Item = char>) -> Vec<bool> {
    let mut kinds: Vec<_> = chars.map(class).collect();
    let n = kinds.len();
    for i in 1..n.saturating_sub(1) {
        if matches!(kinds[i], Separator | Sign) && kinds[i - 1] == Number && kinds[i + 1] == Number {
            kinds[i] = Number;
        }
    }
    let mut i = 0;
    while i < n {
        if kinds[i] != Currency {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && kinds[i] == Currency {
            i += 1;
        }
        if (start > 0 && kinds[start - 1] == Number) || kinds.get(i) == Some(&Number) {
            kinds[start..i].fill(Number);
        }
    }
    let mut strong = Right;
    for k in &mut kinds {
        match *k {
            Left | Right => strong = *k,
            Number if strong == Left => *k = Left,
            Currency | Sign | Separator => *k = Neutral,
            _ => {}
        }
    }
    i = 0;
    while i < n {
        if kinds[i] != Neutral {
            i += 1;
            continue;
        }
        let start = i;
        while i < n && kinds[i] == Neutral {
            i += 1;
        }
        let left = start > 0 && kinds[start - 1] == Left && kinds.get(i) == Some(&Left);
        kinds[start..i].fill(if left { Left } else { Right });
    }
    kinds.into_iter().map(|k| k != Right).collect()
}
