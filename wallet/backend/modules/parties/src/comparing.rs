// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `party.CompareName`: a typed name against the registered one (`TRF-011`, `TRF-012`).

use kit_contract::Principal;
use kit_db::{Cause, Context};
use kit_flow::{Boundary, Moment};

use crate::module::row;
use crate::normal::name_parts;
use crate::queries::{LogReading, ReadOrganisation};
use crate::reading::{Wanted, personal};
use crate::register::clear;
use crate::registry::Shown;
use crate::seal::unseal;
use crate::{CompareNameRequest, CompareNameResponse, Fault, Parties, PartyKind, PartyNameResult};

const NAME: &str = "party.CompareName";
/// The most parts of a name, and the longest part that is compared letter by letter.
const PARTS: usize = 12;
const LETTERS: usize = 64;

impl Parties {
    /// Every reading is recorded. Another name is never told: who guesses learns a name only
    /// by nearly knowing it.
    pub(crate) async fn compare_name_in(
        &self,
        ctx: &mut Context,
        caller: &Principal,
        request: &CompareNameRequest,
    ) -> Result<CompareNameResponse, Fault> {
        let typed = name_parts(clear(&request.name));
        if typed.is_empty() || typed.len() > PARTS {
            return Err(Fault::field("name"));
        }
        let principal = caller.name();
        self.boundaries.step_boundary(Boundary::new(
            "party.CompareNameIn",
            "store",
            Moment::BeforeChange,
        ));
        ctx.transaction_boxed(Cause::operation(NAME), |tx| {
            let (principal, typed) = (&principal, &typed);
            Box::pin(async move {
                let party = self.survivor(tx, request.party_id).await?;
                let opened = self.opened(tx, party).await?;
                let (ids, fields) = ([row(party)], ["name_display".to_owned()]);
                let purpose = caller.purpose();
                let reading = (
                    &ids[..],
                    NAME,
                    &**principal,
                    purpose,
                    "payee_confirmation",
                    &fields[..],
                );
                tx.optional::<LogReading>(reading).await?;
                let names: Vec<String> = if opened.head.kind == PartyKind::Person {
                    let wanted = Wanted::from([("name_display".to_owned(), Shown::Full)]);
                    let names = self.names(tx, &opened, &wanted).await?;
                    let shown = names.into_iter().filter_map(|name| name.display);
                    shown.map(|name| clear(&name).to_owned()).collect()
                } else {
                    let found = tx.optional::<ReadOrganisation>((row(party),)).await?;
                    let found = found
                        .map(|o| unseal(&opened.contact, party, "organisation.legal_name", &o.0))
                        .transpose()?;
                    found.into_iter().collect()
                };
                Ok(compared(typed, &names))
            })
        })
        .await
    }
}

/// The best result over the names that a party has, one for each script.
fn compared(typed: &[String], names: &[String]) -> CompareNameResponse {
    let mut close = None;
    for name in names {
        let parts = name_parts(name);
        if same(typed, &parts) {
            return CompareNameResponse {
                result: PartyNameResult::Match,
                right_name: None,
            };
        }
        if close.is_none() && near(typed, &parts) {
            close = Some(personal(name.clone()));
        }
    }
    CompareNameResponse {
        result: if close.is_some() {
            PartyNameResult::CloseMatch
        } else {
            PartyNameResult::NoMatch
        },
        right_name: close,
    }
}

/// The same parts in any order: a family name may be written first.
fn same(typed: &[String], parts: &[String]) -> bool {
    let sorted = |list: &[String]| {
        let mut list = list.to_vec();
        list.sort_unstable();
        list
    };
    sorted(typed) == sorted(parts)
}

/// Whether at least two typed parts belong to the name, one of them exactly, and none is
/// foreign to it. Each other one may have one wrong letter or be a first letter. One part alone
/// is never near: a common first name would open the whole name.
fn near(typed: &[String], parts: &[String]) -> bool {
    let mut left: Vec<&String> = parts.iter().collect();
    let mut rest = Vec::new();
    for part in typed {
        match left.iter().position(|one| *one == part) {
            Some(place) => {
                left.swap_remove(place);
            }
            None => rest.push(part),
        }
    }
    let exact = typed.len() > rest.len();
    for part in rest {
        let fits = |one: &&String| one_apart(part, one) || initial(part, one);
        let Some(place) = left.iter().position(fits) else {
            return false;
        };
        left.swap_remove(place);
    }
    exact && typed.len() > 1
}

fn initial(part: &str, of: &str) -> bool {
    let mut letters = part.chars();
    let first = letters.next();
    letters.next().is_none() && first.is_some() && first == of.chars().next()
}

/// Whether one letter was changed, left out, added or swapped with its neighbour.
fn one_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.len() > LETTERS || b.len() > LETTERS || a.len().min(b.len()) < 3 {
        return false;
    }
    let start = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (a.get(start..).unwrap_or(&[]), b.get(start..).unwrap_or(&[]));
    match (a, b) {
        ([], []) => true,
        ([_, rest @ ..], long) if rest == long => true,
        (short, [_, rest @ ..]) if rest == short => true,
        ([one, two, rest @ ..], [first, second, other @ ..])
            if one == second && two == first && rest == other =>
        {
            true
        }
        ([_, rest @ ..], [_, other @ ..]) => rest == other,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(typed: &str, names: &[&str]) -> PartyNameResult {
        let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
        let found = compared(&name_parts(typed), &names);
        let told = found.right_name.is_some();
        assert_eq!(told, found.result == PartyNameResult::CloseMatch);
        found.result
    }

    // Verifies: TRF-011 (U), TRF-012 (U).
    #[test]
    fn a_name_is_the_same_nearly_the_same_or_another() {
        let name = &["Abebe Bekele Tesfaye"][..];
        for typed in [
            "Abebe Bekele Tesfaye",
            " abebe  BEKELE tesfaye ",
            "Tesfaye Abebe Bekele",
            "Abébe Bekele, Tesfaye",
        ] {
            assert_eq!(result(typed, name), PartyNameResult::Match, "{typed}");
        }
        for typed in [
            "Abebe Bekele",
            "Abebe Bekelle Tesfaye",
            "Abebe Beklee Tesfaye",
            "Abebe B Tesfaye",
            "Abebe Tesfay",
        ] {
            assert_eq!(result(typed, name), PartyNameResult::CloseMatch, "{typed}");
        }
        // One part alone, a foreign part, two first letters, a part more than the name has.
        for typed in [
            "Abebe",
            "Abebe Kebede",
            "A B",
            "Abebe Abebe",
            "Abebe Bekele Tesfaye Kebede",
            "Abebbe Bekelle",
        ] {
            assert_eq!(result(typed, name), PartyNameResult::NoMatch, "{typed}");
        }
        assert_eq!(result("Abebe Bekele", &[]), PartyNameResult::NoMatch);
        // The name in another script counts as well.
        let both = &["አበበ በቀለ", "Abebe Bekele"][..];
        assert_eq!(result("አበበ በቀለ", both), PartyNameResult::Match);
        assert_eq!(result("Bekele Abebe", both), PartyNameResult::Match);
    }
}
