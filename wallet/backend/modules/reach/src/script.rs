// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of another direction in a text (`RCH-011`), the glyphs of the fonts (`RCH-012`) and
//! the comparison of names (`RCH-014`).

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use crate::texts::{Kind, places};
use crate::{ReachDirection, ReachError};

/// Whether a character overrides direction, controls or breaks a line, or hides.
fn removed(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{feff}'
            | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}')
}

/// A letter or mark of a script that is written from right to left.
fn right_to_left(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}'
        | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
}

/// A value that somebody has typed, without control and direction characters.
#[must_use]
pub fn clean(value: &str) -> String {
    value.chars().filter(|c| !removed(*c)).collect()
}

/// A value as it is put into a text of this direction: cleaned, and between isolates where it
/// could be read in another direction or change how the text around it reads. In a text from
/// right to left everything but letters of that direction is such a value.
#[must_use]
pub fn isolate(value: &str, direction: ReachDirection) -> String {
    let value = clean(value);
    let foreign = match direction {
        ReachDirection::LeftToRight => value.chars().any(right_to_left),
        ReachDirection::RightToLeft => !value
            .chars()
            .all(|c| c.is_whitespace() || (right_to_left(c) && !c.is_numeric())),
    };
    if foreign {
        format!("\u{2068}{value}\u{2069}")
    } else {
        value
    }
}

/// Puts values into the places of a text, each cleaned and isolated, in one pass: a value can
/// bring no place of its own. Choices are formatted by the runtime, not here.
///
/// # Errors
/// `TextIncomplete` for a text with a choice, a quoted brace or a place without a value.
pub fn fill(
    text: &str,
    direction: ReachDirection,
    values: &BTreeMap<String, String>,
) -> Result<String, ReachError> {
    let plain = places(text)?.iter().all(|(_, kind)| *kind == Kind::Plain);
    if !plain || text.contains("'{") || text.contains("'}") {
        return Err(ReachError::TextIncomplete);
    }
    let text = text.replace("''", "'");
    let mut parts = text.split('{');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let (name, rest) = part.split_once('}').ok_or(ReachError::TextIncomplete)?;
        let value = values.get(name.trim()).ok_or(ReachError::TextIncomplete)?;
        out.push_str(&isolate(value, direction));
        out.push_str(rest);
    }
    Ok(out)
}

/// The characters of a text that none of the included fonts has; the build fails on one.
#[must_use]
pub fn missing_glyphs(text: &str, fonts: &[RangeInclusive<char>]) -> BTreeSet<char> {
    let shown = |c: &char| !(c.is_whitespace() || removed(*c) || matches!(c, '{' | '}'));
    let without = |c: &char| !fonts.iter().any(|range| range.contains(c));
    text.chars().filter(shown).filter(without).collect()
}
