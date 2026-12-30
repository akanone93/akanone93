// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Values of another direction, glyphs and names.

use std::collections::BTreeMap;

use reach::names::{finds, fold};
use reach::script::{clean, fill, isolate, missing_glyphs};
use reach::{ReachDirection, ReachError};

const LTR: ReachDirection = ReachDirection::LeftToRight;
const RTL: ReachDirection = ReachDirection::RightToLeft;

// Verifies: RCH-011.
// Example: RCH-011/a.
#[test]
fn a_name_cannot_change_how_an_amount_reads() {
    let name = "Ada\u{202e}001 \u{2067}\n\u{200f}";
    assert_eq!(clean(name), "Ada001 ");
    let values = BTreeMap::from([
        ("name".to_owned(), "سلام\u{202e}".to_owned()),
        ("amount".to_owned(), "ETB 1,000".to_owned()),
    ]);
    let written = fill("You sent {amount} to {name}.", LTR, &values).unwrap();
    assert_eq!(written, "You sent ETB 1,000 to \u{2068}سلام\u{2069}.");
    let written = fill("{name} {amount}", RTL, &values).unwrap();
    assert_eq!(written, "سلام \u{2068}ETB 1,000\u{2069}");
    for foreign in ["Ada", "1,000", "+251 911", "سلام ٣"] {
        assert!(isolate(foreign, RTL).starts_with('\u{2068}'), "{foreign}");
    }
    assert_eq!(isolate("Ada", LTR), "Ada");
    // A value brings no place of its own.
    let forged = BTreeMap::from([("name".to_owned(), "{amount}".to_owned())]);
    assert_eq!(fill("To {name}", LTR, &forged).unwrap(), "To {amount}");
    for text in ["{fee}", "{n, plural, other {#}}", "'{'x'}'", "{open"] {
        assert_eq!(
            fill(text, LTR, &values),
            Err(ReachError::TextIncomplete),
            "{text}"
        );
    }
}

// Verifies: RCH-012.
#[test]
fn a_glyph_that_no_font_has_is_found() {
    let fonts = [' '..='~', '\u{1200}'..='\u{137f}'];
    assert!(missing_glyphs("Sent አበበ {amount}\n", &fonts).is_empty());
    let missing = missing_glyphs("Sent म é", &fonts);
    assert_eq!(missing.into_iter().collect::<String>(), "é\u{92e}");
    assert_eq!(missing_glyphs("a", &[]).len(), 1);
}

// Verifies: RCH-014.
#[test]
fn a_name_is_found_in_both_scripts() {
    assert_eq!(fold("  José   MÜLLER "), "jose muller");
    assert_eq!(fold("أَحْمَد"), "احمد");
    for (typed, name) in [
        ("jose", "José Müller"),
        ("Mohammed", "محمد علي"),
        ("Ahmed", "أحمد"),
        ("Abebe Kebede", "አበበ ከበደ"),
        ("Ramesh", "रमेश"),
        ("محمد", "Mohammed Ali"),
    ] {
        assert!(finds(typed, name), "{typed} {name}");
    }
    for (typed, name) in [
        ("", "Ada"),
        ("a", "አበበ"),
        ("Kebede", "محمد"),
        ("adam", "Ada Eve"),
    ] {
        assert!(!finds(typed, name), "{typed} {name}");
    }
}
