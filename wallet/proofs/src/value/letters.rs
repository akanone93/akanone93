// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which characters a name or a text may hold.
//!
//! The contract asks for the Unicode form NFC. The library has no table for normalising, so it
//! accepts only characters that no neighbour can change: each has the combining class 0, stands
//! for itself in NFC and never joins the character before it. A text of such characters is always
//! in NFC. A text that needs a combining mark cannot be judged here and is refused.
//!
//! Control characters, line breaks, invisible characters and characters that change the direction
//! of writing stand in no range.

use core::ops::RangeInclusive;

const PLAIN: &[RangeInclusive<char>] = &[
    // Latin, without the soft hyphen
    ' '..='~',
    '\u{a0}'..='\u{ac}',
    '\u{ae}'..='\u{2ff}',
    '\u{1e00}'..='\u{1eff}',
    '\u{2c60}'..='\u{2c7f}',
    '\u{a722}'..='\u{a787}',
    // Greek, Cyrillic, Armenian, Georgian
    '\u{370}'..='\u{373}',
    '\u{375}'..='\u{377}',
    '\u{37a}'..='\u{37d}',
    '\u{37f}'..='\u{37f}',
    '\u{384}'..='\u{386}',
    '\u{388}'..='\u{482}',
    '\u{48a}'..='\u{52f}',
    '\u{531}'..='\u{58a}',
    '\u{10a0}'..='\u{10ff}',
    // Hebrew, Arabic
    '\u{5d0}'..='\u{5ea}',
    '\u{620}'..='\u{64a}',
    '\u{660}'..='\u{66f}',
    '\u{671}'..='\u{6d5}',
    '\u{6ee}'..='\u{6ff}',
    // N'Ko, Ethiopic, Tifinagh, Vai
    '\u{7c0}'..='\u{7ea}',
    '\u{1200}'..='\u{135a}',
    '\u{1360}'..='\u{1399}',
    '\u{2d30}'..='\u{2d67}',
    '\u{2d80}'..='\u{2dde}',
    '\u{a500}'..='\u{a62b}',
    '\u{ab01}'..='\u{ab2e}',
    // Thai without its marks
    '\u{e01}'..='\u{e30}',
    '\u{e32}'..='\u{e33}',
    '\u{e40}'..='\u{e46}',
    '\u{e50}'..='\u{e59}',
    // Kana, Han, Hangul
    '\u{3001}'..='\u{3029}',
    '\u{3041}'..='\u{3096}',
    '\u{309b}'..='\u{30ff}',
    '\u{3400}'..='\u{4dbf}',
    '\u{4e00}'..='\u{9fff}',
    '\u{ac00}'..='\u{d7a3}',
    // Punctuation, signs of currencies, signs like letters
    '\u{2010}'..='\u{2027}',
    '\u{2030}'..='\u{205e}',
    '\u{20a0}'..='\u{20c0}',
    '\u{2116}'..='\u{2122}',
];

/// Whether a text has at most `most` characters, only plain ones, and at least one that can be
/// seen.
pub(crate) fn is_plain(text: &str, most: usize) -> bool {
    text.chars().count() <= most
        && text
            .chars()
            .all(|letter| PLAIN.iter().any(|range| range.contains(&letter)))
        && text.chars().any(|letter| !letter.is_whitespace())
}
