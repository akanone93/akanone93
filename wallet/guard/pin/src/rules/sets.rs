// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which proofs count together. Each set is complete by itself; the PIN that a new phone needs
//! as well is the envelope of the call.

use proofs::Instant;

/// A proof that was checked.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ProofKind {
    OwnPhone,
    OldPhone,
    Branch,
    Agent,
    Linked,
    Face,
    Number,
    Wait,
}

/// The situation, as this service sees it itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Case {
    /// Another phone for a person who has a PIN.
    NewPhone,
    /// The first PIN of a person who is expected.
    FirstAccess,
    /// A new PIN on a phone that is known.
    ForgottenOnPhone,
    /// A new PIN on the line of an operator.
    ForgottenOnUssd,
    /// A new PIN on a phone that is not known.
    LostPhone,
}

/// Whether the proofs are enough.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Verdict {
    Full,
    /// They will be when this time has come.
    Waiting(Instant),
    Missing,
}

impl Case {
    const fn sets(self) -> &'static [&'static [ProofKind]] {
        use ProofKind::{Agent, Branch, Face, Linked, Number, OldPhone, OwnPhone, Wait};
        match self {
            Self::NewPhone => &[
                &[OldPhone],
                &[Branch],
                &[Agent],
                &[Number, Face],
                &[Face, Wait],
            ],
            Self::FirstAccess => &[&[Branch], &[Agent, Number], &[Linked, Number, Face]],
            Self::ForgottenOnPhone => &[
                &[OwnPhone, Face],
                &[OwnPhone, Wait],
                &[OwnPhone, Agent],
                &[Branch],
            ],
            Self::ForgottenOnUssd => &[&[Branch], &[Agent, Number, Wait]],
            Self::LostPhone => &[
                &[Branch, Number],
                &[Branch, Wait],
                &[Agent, Number, Face, Wait],
            ],
        }
    }

    /// Whether one set is complete. `wait_until` is the end of a waiting time that still runs.
    pub(crate) fn verdict(self, have: &[ProofKind], wait_until: Option<Instant>) -> Verdict {
        let full = |waited: bool| {
            self.sets().iter().any(|set| {
                set.iter()
                    .all(|kind| have.contains(kind) || (waited && *kind == ProofKind::Wait))
            })
        };
        match wait_until {
            _ if full(false) => Verdict::Full,
            Some(until) if full(true) => Verdict::Waiting(until),
            _ => Verdict::Missing,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ProofKind::{self, Agent, Branch, Face, Linked, Number, OldPhone, OwnPhone, Wait};
    use super::{Case, Verdict};
    use proofs::Instant;

    const ALL: [ProofKind; 8] = [
        OwnPhone, OldPhone, Branch, Agent, Linked, Face, Number, Wait,
    ];
    const CASES: [Case; 5] = [
        Case::NewPhone,
        Case::FirstAccess,
        Case::ForgottenOnPhone,
        Case::ForgottenOnUssd,
        Case::LostPhone,
    ];

    /// Every selection of proofs.
    fn selections() -> impl Iterator<Item = Vec<ProofKind>> {
        (0_u32..256).map(|bits| {
            let chosen = ALL.iter().enumerate();
            chosen
                .filter(|(place, _)| bits & (1 << place) != 0)
                .map(|(_, kind)| *kind)
                .collect()
        })
    }

    // Verifies: IDN-014, IDN-029.
    #[test]
    fn what_only_counts_in_addition_never_counts_alone() {
        let additions = [Face, Number, Wait];
        for case in CASES {
            assert_eq!(case.verdict(&[], None), Verdict::Missing);
            let weak = selections().filter(|set| set.iter().all(|kind| additions.contains(kind)));
            for set in weak.filter(|_| case != Case::NewPhone) {
                assert_eq!(
                    case.verdict(&set, None),
                    Verdict::Missing,
                    "{case:?} {set:?}"
                );
            }
        }
        // For a new phone the PIN is there as well, so one addition is not enough.
        for kind in additions {
            assert_eq!(Case::NewPhone.verdict(&[kind], None), Verdict::Missing);
        }
        assert_eq!(
            Case::NewPhone.verdict(&[Number, Wait], None),
            Verdict::Missing
        );
    }

    // Verifies: IDN-014, IDN-029.
    #[test]
    fn a_further_proof_never_spoils_a_set_and_a_missing_one_always_does() {
        for case in CASES {
            for set in selections() {
                let full = case
                    .sets()
                    .iter()
                    .any(|need| need.iter().all(|kind| set.contains(kind)));
                let verdict = case.verdict(&set, None);
                assert_eq!(verdict == Verdict::Full, full);
                assert_ne!(verdict, Verdict::Waiting(Instant::from_millis(0).unwrap()));
            }
        }
    }

    // Verifies: IDN-014.
    #[test]
    fn a_running_waiting_time_is_named_only_when_nothing_else_is_missing() {
        let until = Instant::from_millis(5).unwrap();
        let case = Case::ForgottenOnPhone;
        assert_eq!(
            case.verdict(&[OwnPhone], Some(until)),
            Verdict::Waiting(until)
        );
        assert_eq!(case.verdict(&[OwnPhone, Wait], None), Verdict::Full);
        assert_eq!(case.verdict(&[Number], Some(until)), Verdict::Missing);
        assert_eq!(case.verdict(&[Branch], Some(until)), Verdict::Full);
    }
}
