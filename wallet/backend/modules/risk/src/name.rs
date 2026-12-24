// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Names compared after normalising (`risk.md` §4.7): case, marks, punctuation, titles and
//! the order of the parts do not count, and a script is compared with its transliteration.
//! Names are only compared here: they are never stored or logged.

use std::collections::BTreeSet;

const TITLES: &[&str] = &[
    "mr", "mrs", "ms", "dr", "prof", "sir", "hon", "rev", "mme", "mlle",
];

/// Letters with their Latin form: marks of Latin, then Cyrillic, Greek and Arabic.
const LETTERS: &[(&str, &str)] = &[
    ("àáâãäåāăą", "a"),
    ("çćĉċč", "c"),
    ("ďđ", "d"),
    ("èéêëēĕėęě", "e"),
    ("ĝğġģ", "g"),
    ("ĥħ", "h"),
    ("ìíîïĩīĭįı", "i"),
    ("ĵ", "j"),
    ("ķ", "k"),
    ("ĺļľŀł", "l"),
    ("ñńņňŋ", "n"),
    ("òóôõöøōŏő", "o"),
    ("ŕŗř", "r"),
    ("śŝşš", "s"),
    ("ţťŧ", "t"),
    ("ùúûüũūŭůűų", "u"),
    ("ŵ", "w"),
    ("ýÿŷ", "y"),
    ("źżž", "z"),
    ("ß", "ss"),
    ("æ", "ae"),
    ("œ", "oe"),
    ("а", "a"),
    ("б", "b"),
    ("в", "v"),
    ("гґ", "g"),
    ("д", "d"),
    ("еёэє", "e"),
    ("ж", "zh"),
    ("з", "z"),
    ("иійї", "i"),
    ("к", "k"),
    ("л", "l"),
    ("м", "m"),
    ("н", "n"),
    ("о", "o"),
    ("п", "p"),
    ("р", "r"),
    ("с", "s"),
    ("т", "t"),
    ("у", "u"),
    ("ф", "f"),
    ("х", "kh"),
    ("ц", "ts"),
    ("ч", "ch"),
    ("ш", "sh"),
    ("щ", "shch"),
    ("ы", "y"),
    ("ю", "yu"),
    ("я", "ya"),
    ("ъь", ""),
    ("αά", "a"),
    ("β", "v"),
    ("γ", "g"),
    ("δ", "d"),
    ("εέ", "e"),
    ("ζ", "z"),
    ("ηήιίϊ", "i"),
    ("θ", "th"),
    ("κ", "k"),
    ("λ", "l"),
    ("μ", "m"),
    ("ν", "n"),
    ("ξ", "x"),
    ("οόωώ", "o"),
    ("π", "p"),
    ("ρ", "r"),
    ("σς", "s"),
    ("τ", "t"),
    ("υύ", "y"),
    ("φ", "f"),
    ("χ", "ch"),
    ("ψ", "ps"),
    ("اأإآىع", "a"),
    ("ب", "b"),
    ("تط", "t"),
    ("ث", "th"),
    ("ج", "j"),
    ("حهة", "h"),
    ("خ", "kh"),
    ("دض", "d"),
    ("ذظز", "z"),
    ("ر", "r"),
    ("سص", "s"),
    ("ش", "sh"),
    ("غ", "gh"),
    ("ف", "f"),
    ("ق", "q"),
    ("ك", "k"),
    ("ل", "l"),
    ("م", "m"),
    ("ن", "n"),
    ("وؤ", "w"),
    ("يئ", "y"),
    ("ء", ""),
];

/// A name ready to be compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Normal {
    /// The parts in one order.
    pub(crate) parts: Vec<String>,
    /// Whether a letter has no Latin form here, so that nothing sure can be said.
    pub(crate) foreign: bool,
}

pub(crate) fn normal(name: &str) -> Normal {
    let mut foreign = false;
    let mut text = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_alphanumeric() {
            text.push(c);
        } else if let Some((_, latin)) = LETTERS.iter().find(|(from, _)| from.contains(c)) {
            text.push_str(latin);
        } else if c.is_alphabetic() {
            foreign = true;
            text.push(c);
        } else if c.is_whitespace() || matches!(c, '-' | ',' | '.' | '_' | '/') {
            text.push(' ');
        }
    }
    let parts = text.split_whitespace().filter(|p| !TITLES.contains(p));
    let mut parts: Vec<String> = parts.map(str::to_owned).collect();
    parts.sort_unstable();
    Normal { parts, foreign }
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = i;
        let mut left = i.saturating_add(1);
        for (y, above) in b.iter().zip(row.iter_mut().skip(1)) {
            let change = corner.saturating_add(usize::from(x != y));
            corner = *above;
            left = change
                .min(left.saturating_add(1))
                .min(corner.saturating_add(1));
            *above = left;
        }
        if let Some(first) = row.first_mut() {
            *first = i.saturating_add(1);
        }
    }
    row.last().copied().unwrap_or(0)
}

/// How alike two texts are, in parts of a million.
fn alike(a: &str, b: &str) -> i32 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let longest = a.len().max(b.len());
    let same = longest.saturating_sub(distance(&a, &b));
    let parts = same.saturating_mul(1_000_000).checked_div(longest);
    parts.and_then(|p| i32::try_from(p).ok()).unwrap_or(0)
}

/// The similarity of two names, 0 to 1,000,000. A name whose parts are all among the parts
/// of the other one, at least two of them, counts as equal to it in everything but `exact`.
pub(crate) fn similarity(a: &Normal, b: &Normal) -> i32 {
    if a.parts.is_empty() || b.parts.is_empty() {
        return 0;
    }
    let (x, y): (BTreeSet<&String>, BTreeSet<&String>) =
        (a.parts.iter().collect(), b.parts.iter().collect());
    let within = (x.is_subset(&y) || y.is_subset(&x)) && x.len().min(y.len()) >= 2;
    let whole = alike(&a.parts.join(" "), &b.parts.join(" "));
    let joined = alike(&a.parts.concat(), &b.parts.concat());
    let found = whole.max(joined);
    if within { found.max(999_999) } else { found }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: RSK-061.
    #[test]
    fn another_writing_of_a_name_stays_alike() {
        let known = normal("Vladimir Petrov");
        for name in [
            "PETROV, Vladimir",
            "Dr. Vladímir  Pétrov",
            "Владимир Петров",
            "Petrov Vladimir Ivanovich",
        ] {
            assert!(similarity(&known, &normal(name)) >= 850_000, "{name}");
        }
        assert!(similarity(&known, &normal("Vladimyr Petrof")) >= 850_000);
        assert!(similarity(&known, &normal("Anna Kowalska")) < 500_000);
        assert!(normal("王伟").foreign);
    }
}
