// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Matching persons (§5.3): who is linked, who is new, and what staff must decide.

use std::collections::BTreeMap;

use kit_ids::PartyId;

use crate::ports::Candidate;

/// What becomes of the line of a person.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Decision {
    /// No candidate: a new party.
    Create,
    /// One strong candidate.
    Link(PartyId),
    /// Staff decide (MIG-021); nothing is linked until then.
    Open,
}

/// The identity number with the date of birth, or else telephone, name and date of birth,
/// point at one active party, and nobody else holds the telephone (MIG-020, MIG-025).
pub(crate) fn decide(candidates: &[Candidate]) -> Decision {
    if candidates.is_empty() {
        return Decision::Create;
    }
    let by_identity: Vec<&Candidate> = candidates.iter().filter(|c| c.identity_number).collect();
    let strong = match by_identity[..] {
        [] => {
            let full = candidates
                .iter()
                .filter(|c| c.telephone && c.name && c.birth_date);
            full.collect::<Vec<_>>()
        }
        _ => by_identity,
    };
    let [one] = strong[..] else {
        return Decision::Open;
    };
    let held = candidates
        .iter()
        .any(|c| c.telephone && c.party != one.party);
    if !one.active || !one.birth_date || held {
        return Decision::Open;
    }
    Decision::Link(one.party)
}

/// The matched attributes as codes. `telephone_held`: another party has the number.
pub(crate) fn attributes(candidates: &[Candidate]) -> Vec<&'static str> {
    let any = |fits: fn(&Candidate) -> bool| candidates.iter().any(fits);
    [
        ("identity_number", any(|c| c.identity_number)),
        ("telephone", any(|c| c.telephone)),
        ("name", any(|c| c.name)),
        ("birth_date", any(|c| c.birth_date)),
        ("telephone_held", any(|c| c.telephone)),
    ]
    .iter()
    .filter_map(|(code, is)| is.then_some(*code))
    .collect()
}

/// MIG-022: a party that two lines point at is linked to neither.
pub(crate) fn alone(lines: &mut [(Vec<Candidate>, Decision)]) {
    let mut seen: BTreeMap<PartyId, usize> = BTreeMap::new();
    for (candidates, _) in lines.iter() {
        for candidate in candidates {
            let count = seen.entry(candidate.party).or_default();
            *count = count.saturating_add(1);
        }
    }
    for (candidates, decision) in lines {
        if candidates
            .iter()
            .any(|c| seen.get(&c.party).is_some_and(|n| *n > 1))
        {
            *decision = Decision::Open;
        }
    }
}
