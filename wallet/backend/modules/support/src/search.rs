// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Finding words with mistakes, and what is kept of a search that found nothing.

/// The most letters of a kept search.
const KEPT: usize = 100;

/// The letter without the marks that the language treats as equal.
fn folded(c: char, language: &str) -> Option<char> {
    let c = c.to_lowercase().next().unwrap_or(c);
    let marks = matches!(c, '\u{300}'..='\u{36f}' | '\u{64b}'..='\u{65f}' | '\u{670}');
    if marks {
        return None;
    }
    Some(match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        'أ' | 'إ' | 'آ' => 'ا',
        'ى' => 'ي',
        'ة' => 'ه',
        _ if language.starts_with("am") => amharic(c),
        _ => c,
    })
}

/// Amharic writes one sound with several letters; each row holds eight forms.
fn amharic(c: char) -> char {
    const ROWS: [(u32, u32); 5] = [
        (0x1210, 0x1200),
        (0x1280, 0x1200),
        (0x1220, 0x1230),
        (0x12d0, 0x12a0),
        (0x1340, 0x1338),
    ];
    let code = u32::from(c);
    ROWS.iter()
        .find_map(|(from, to)| {
            let form = code.checked_sub(*from).filter(|form| *form < 8)?;
            char::from_u32(to.checked_add(form)?)
        })
        .unwrap_or(c)
}

/// The words of a text as they are compared.
pub(crate) fn words(text: &str, language: &str) -> Vec<Vec<char>> {
    let folded: String = text.chars().filter_map(|c| folded(c, language)).collect();
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(|w| w.chars().collect())
        .collect()
}

/// Whether one word is the other with no more mistakes than its length allows: a wrong, a
/// missing, a surplus or two swapped letters.
pub(crate) fn alike(wanted: &[char], found: &[char]) -> bool {
    let allowed = match wanted.len() {
        0..=3 => 0,
        4..=7 => 1,
        _ => 2,
    };
    wanted.len().abs_diff(found.len()) <= allowed && distance(wanted, found) <= allowed
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut row = vec![i.saturating_add(1)];
        for (j, y) in b.iter().enumerate() {
            let at = |row: &[usize], j: usize| row.get(j).copied().unwrap_or(usize::MAX);
            let mut best = at(&last, j)
                .saturating_add(usize::from(x != y))
                .min(at(&last, j.saturating_add(1)).saturating_add(1))
                .min(at(&row, j).saturating_add(1));
            let swapped = i
                .checked_sub(1)
                .zip(j.checked_sub(1))
                .is_some_and(|(p, q)| a.get(p) == Some(y) && b.get(q) == Some(x));
            if let Some(q) = j.checked_sub(1).filter(|_| swapped) {
                best = best.min(at(&before, q).saturating_add(1));
            }
            row.push(best);
        }
        before = core::mem::replace(&mut last, row);
    }
    last.last().copied().unwrap_or(usize::MAX)
}

/// The search without digits, addresses and links; nothing if nothing is left.
pub(crate) fn scrubbed(query: &str) -> Option<String> {
    let kept: Vec<String> = query
        .split_whitespace()
        .filter(|w| {
            let address = w.contains(['@', '/', '\\'])
                || w.to_lowercase().starts_with("www.")
                || w.trim_end_matches('.').contains('.');
            !address && !w.chars().any(char::is_numeric)
        })
        .map(str::to_lowercase)
        .collect();
    let text: String = kept.join(" ").chars().take(KEPT).collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

#[cfg(test)]
mod tests {
    use super::{alike, scrubbed, words};

    fn same(wanted: &str, found: &str, language: &str) -> bool {
        let (wanted, found) = (words(wanted, language), words(found, language));
        wanted
            .first()
            .zip(found.first())
            .is_some_and(|(a, b)| alike(a, b))
    }

    // Verifies: SUP-003.
    // Example: SUP-003/a.
    #[test]
    fn mistakes_are_allowed_by_the_length_of_the_word() {
        assert!(same("tranfser", "Transfer", "en"));
        assert!(same("limts", "limits", "en"));
        assert!(same("lomit", "limit", "en"));
        assert!(!same("lomot", "limit", "en"));
        assert!(same("pasword", "password", "en"));
        assert!(!same("trnsfr", "transfer", "en"));
        assert!(same("benficiry", "beneficiary", "en"));
        assert!(!same("fee", "few", "en"));
        assert!(same("frais", "Fráis", "fr"));
        assert!(same("ሐሳብ", "ሀሳብ", "am"));
    }

    // Verifies: SUP-004.
    #[test]
    fn digits_addresses_and_links_are_removed() {
        let query = "Send 500 to a@b.example http://x.example/y www.z.example shop.example now.";
        assert_eq!(scrubbed(query).as_deref(), Some("send to now."));
        assert_eq!(scrubbed("+251 911 223344"), None);
    }
}
