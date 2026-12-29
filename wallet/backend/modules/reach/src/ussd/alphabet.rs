// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The two character sets of a page and how long a page may be in each (`RCH-051`).

/// The character set in which the network sends a page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Alphabet {
    /// The default alphabet of GSM, 7 bits.
    Gsm7,
    /// 16 bits, for every other text.
    Ucs2,
}

impl Alphabet {
    /// The most units of one page, navigation included.
    #[must_use]
    pub const fn limit(self) -> usize {
        match self {
            Self::Gsm7 => 182,
            Self::Ucs2 => 70,
        }
    }
}

const BASIC: &str = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?\
                     ¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";

/// These are sent as two units in GSM-7.
const EXTENDED: &str = "^{}\\[~]|€\u{c}";

/// The set that the whole text needs: one character outside GSM-7 makes it UCS-2.
#[must_use]
pub fn alphabet(text: &str) -> Alphabet {
    let in_gsm = |c| BASIC.contains(c) || EXTENDED.contains(c);
    if text.chars().all(in_gsm) {
        Alphabet::Gsm7
    } else {
        Alphabet::Ucs2
    }
}

/// How many units the text takes in this set.
#[must_use]
pub fn units(text: &str, set: Alphabet) -> usize {
    match set {
        Alphabet::Gsm7 => text.chars().fold(0, |sum, c| {
            sum.saturating_add(if EXTENDED.contains(c) { 2 } else { 1 })
        }),
        Alphabet::Ucs2 => text.encode_utf16().count(),
    }
}

/// Whether the text fits on one page.
#[must_use]
pub fn fits(text: &str) -> bool {
    let set = alphabet(text);
    units(text, set) <= set.limit()
}

/// Whether the text holds no character that is not seen or that moves or turns other text:
/// line breaks and other controls, direction marks, joiners of no width. Such a character in a
/// name of another person could forge a line of a menu or of a confirmation.
#[must_use]
pub fn is_clean(text: &str) -> bool {
    !text.chars().any(|c| {
        c.is_control()
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{feff}')
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}')
            || matches!(c, '\u{2060}'..='\u{206f}')
    })
}
