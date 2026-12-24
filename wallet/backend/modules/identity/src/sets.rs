// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The accepted sets of proofs of identity.md §4.6 for a new phone of a person who knows the
//! PIN. They do not depend on who the number belongs to, so they tell nothing about it.

use crate::IdentityProofKind as Kind;

/// Each set is complete by itself. The PIN is in every one and is asked last.
const NEW_PHONE: [&[Kind]; 5] = [
    &[Kind::OldPhone, Kind::Pin],
    &[Kind::Branch, Kind::Pin],
    &[Kind::Agent, Kind::Pin],
    &[Kind::Number, Kind::Face, Kind::Pin],
    &[Kind::Face, Kind::Wait, Kind::Pin],
];

/// What each set still misses.
pub(crate) fn open_sets(given: &[Kind]) -> Vec<Vec<Kind>> {
    let missing = |set: &&[Kind]| {
        let open = set.iter().copied().filter(|kind| !given.contains(kind));
        open.collect()
    };
    NEW_PHONE.iter().map(missing).collect()
}

/// The kinds to choose from. The PIN is named only when nothing else is missing, so that a
/// stranger can neither try a PIN nor lock one (`IDN-031`).
pub(crate) fn missing_kinds(given: &[Kind]) -> Vec<Kind> {
    let sets = open_sets(given);
    if sets.iter().any(|set| set.as_slice() == [Kind::Pin]) {
        return vec![Kind::Pin];
    }
    let mut kinds = Vec::new();
    for kind in sets.into_iter().flatten() {
        if kind != Kind::Pin && !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    kinds
}

#[cfg(test)]
mod tests {
    use super::{Kind, NEW_PHONE, missing_kinds, open_sets};

    // Verifies: IDN-031.
    #[test]
    fn the_pin_is_asked_only_after_a_complete_set() {
        // Every choice of proofs that can be given.
        for choice in 0_u32..(1 << Kind::ALL.len()) {
            let given: Vec<Kind> = Kind::ALL
                .iter()
                .enumerate()
                .filter(|(at, kind)| choice & (1 << at) != 0 && **kind != Kind::Pin)
                .map(|(_, kind)| *kind)
                .collect();
            let complete = NEW_PHONE
                .iter()
                .any(|set| set.iter().all(|k| *k == Kind::Pin || given.contains(k)));
            assert_eq!(missing_kinds(&given) == [Kind::Pin], complete, "{given:?}");
            assert!(open_sets(&given).iter().all(|set| set.contains(&Kind::Pin)));
        }
    }

    #[test]
    fn a_number_alone_is_never_enough() {
        let left = missing_kinds(&[Kind::Number]);
        assert!(left.contains(&Kind::Face) && !left.contains(&Kind::Pin));
    }
}
