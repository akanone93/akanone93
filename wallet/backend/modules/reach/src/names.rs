// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Comparison of names (`RCH-014`): differences that a language treats as equal are ignored, and
//! a name typed in Latin letters finds its form in Ethiopic, Arabic or Devanagari letters and
//! the reverse, by the consonants of both.

use crate::script::clean;

const LATIN: [(&str, char); 14] = [
    ("àáâãäåāăą", 'a'),
    ("çćĉċč", 'c'),
    ("ďđ", 'd'),
    ("èéêëēĕėęě", 'e'),
    ("ĝğġģ", 'g'),
    ("ìíîïĩīĭįı", 'i'),
    ("ñńņňŋ", 'n'),
    ("òóôõöøōŏő", 'o'),
    ("ŕŗř", 'r'),
    ("śŝşšș", 's'),
    ("ţťŧț", 't'),
    ("ùúûüũūŭůűų", 'u'),
    ("ýÿŷ", 'y'),
    ("źżž", 'z'),
];

/// The consonants of the rows of eight of the Ethiopic block, from U+1200.
const ETHIOPIC: [&str; 43] = [
    "h", "l", "h", "m", "s", "r", "s", "sh", "q", "q", "q", "q", "b", "v", "t", "ch", "h", "h",
    "n", "ny", "", "k", "k", "h", "h", "w", "", "z", "zh", "y", "d", "d", "j", "g", "g", "g", "t",
    "ch", "p", "ts", "ts", "f", "p",
];

const ARABIC: &str = "بتثجحخدذرزسشصضطظغفقكلمنهوي";
const ARABIC_LATIN: [&str; 25] = [
    "b", "t", "th", "j", "h", "kh", "d", "dh", "r", "z", "s", "sh", "s", "d", "t", "z", "gh", "f",
    "q", "k", "l", "m", "n", "h", "w",
];
const DEVANAGARI: [&str; 37] = [
    "k", "kh", "g", "gh", "n", "ch", "ch", "j", "jh", "n", "t", "th", "d", "dh", "n", "t", "th",
    "d", "dh", "n", "n", "p", "f", "b", "bh", "m", "y", "r", "r", "l", "l", "l", "v", "sh", "sh",
    "s", "h",
];

/// The form in which two names of one script are compared and sorted: small letters, no accents
/// or vowel marks, the forms of one Arabic letter as one, single spaces.
#[must_use]
pub fn fold(name: &str) -> String {
    let lower = clean(name).to_lowercase();
    let mut out = String::new();
    for c in lower.chars() {
        let c = match c {
            '\u{0300}'..='\u{036f}'
            | '\u{064b}'..='\u{065f}'
            | '\u{0670}'
            | '\u{0640}'
            | '\u{093c}'
            | '\u{200c}'
            | '\u{200d}' => continue,
            'أ' | 'إ' | 'آ' | 'ٱ' => 'ا',
            'ى' => 'ي',
            'ة' => 'ه',
            '\u{0901}' => '\u{0902}',
            other => LATIN
                .iter()
                .find(|(accented, _)| accented.contains(other))
                .map_or(other, |(_, plain)| *plain),
        };
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The Latin consonants that one letter stands for; the letter itself for a Latin one.
fn latin(c: char) -> String {
    let at = |start: u32| {
        u32::from(c)
            .checked_sub(start)
            .and_then(|n| usize::try_from(n).ok())
    };
    let ethiopic = at(0x1200).and_then(|n| ETHIOPIC.get(n / 8));
    let devanagari = at(0x0915).and_then(|n| DEVANAGARI.get(n));
    let arabic = || {
        let n = ARABIC.chars().position(|a| a == c)?;
        ARABIC_LATIN.get(n)
    };
    match ethiopic.or(devanagari).or_else(arabic) {
        Some(found) => (*found).to_owned(),
        None if c.is_ascii_alphabetic() => c.to_string(),
        None => String::new(),
    }
}

/// The consonants of one word. A letter written twice in a row in Latin letters counts once;
/// the other scripts write each consonant that is spoken.
fn skeleton(word: &str) -> String {
    let mut written: Vec<char> = word.chars().collect();
    if word.is_ascii() {
        written.dedup();
    }
    let latin: String = written.into_iter().map(latin).collect();
    let latin = latin.replace("ph", "f").replace('q', "k");
    latin.chars().filter(|c| !"aeiou".contains(*c)).collect()
}

fn latin_only(name: &str) -> bool {
    name.chars().all(|c| !c.is_alphabetic() || c.is_ascii())
}

/// Whether a typed search finds a name. Between Latin and another script each typed word needs
/// two consonants at least that begin a word of the name.
#[must_use]
pub fn finds(typed: &str, name: &str) -> bool {
    let (typed, name) = (fold(typed), fold(name));
    if typed.is_empty() {
        return false;
    }
    if name.contains(&typed) {
        return true;
    }
    if latin_only(&typed) == latin_only(&name) {
        return false;
    }
    let words: Vec<_> = name.split(' ').map(skeleton).collect();
    typed
        .split(' ')
        .map(skeleton)
        .all(|wanted| wanted.len() >= 2 && words.iter().any(|word| word.starts_with(&wanted)))
}
