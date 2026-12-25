// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The accepted sets of proofs of identity.md §4.6 for a new phone of a person who knows the
//! PIN. They do not depend on who the number belongs to, so they tell nothing about it.

use crate::IdentityProofKind as Kind;

/// Each set is complete by itself. The PIN is in every one and is asked last.
pub(crate) const NEW_PHONE: [&[Kind]; 5] = [
    &[Kind::OldPhone, Kind::Pin],
    &[Kind::Branch, Kind::Pin],
    &[Kind::Agent, Kind::Pin],
    &[Kind::Number, Kind::Face, Kind::Pin],
    &[Kind::Face, Kind::Wait, Kind::Pin],
];

/// What each set still misses.
pub(crate) fn open_sets(given: &[Kind], forbidden: crate::factors::Forbidden) -> Vec<Vec<Kind>> {
    let missing = |set: &&[Kind]| {
        let open = set.iter().copied().filter(|kind| !given.contains(kind));
        open.collect()
    };
    let permitted = |set: &&&[Kind]| crate::factors::set_permitted(forbidden, set);
    NEW_PHONE.iter().filter(permitted).map(missing).collect()
}

/// The kinds to choose from. The PIN is named only when nothing else is missing, so that a
/// stranger can neither try a PIN nor lock one (`IDN-031`).
pub(crate) fn missing_kinds(given: &[Kind], forbidden: crate::factors::Forbidden) -> Vec<Kind> {
    let sets = open_sets(given, forbidden);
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
    use crate::factors::Forbidden;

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
            assert_eq!(
                missing_kinds(&given, Forbidden::default()) == [Kind::Pin],
                complete,
                "{given:?}"
            );
            assert!(
                open_sets(&given, Forbidden::default())
                    .iter()
                    .all(|set| set.contains(&Kind::Pin))
            );
        }
    }

    #[test]
    fn a_number_alone_is_never_enough() {
        let left = missing_kinds(&[Kind::Number], Forbidden::default());
        assert!(left.contains(&Kind::Face) && !left.contains(&Kind::Pin));
    }

    // Verifies: IDN-131.
    #[test]
    fn no_set_with_a_forbidden_way_is_offered() {
        let forbidden = crate::factors::check_factors(&["sms_code".to_owned()]).unwrap();
        let left = missing_kinds(&[], forbidden);
        assert!(!left.contains(&Kind::Number) && left.contains(&Kind::Face));
        assert!(
            open_sets(&[], forbidden)
                .iter()
                .all(|set| !set.contains(&Kind::Number))
        );
    }
}
