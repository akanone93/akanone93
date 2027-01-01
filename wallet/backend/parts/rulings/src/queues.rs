// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The document `staff_queues`: the daily checklist of each role (`OPS-090`). Which roles work on
//! a queue is a question of rights and does not stand here.

use configuration::checks::Documents;
use kit_contract::Code;
use kit_program::run::StartFault;
use serde_json::Value;

use crate::{distinct, each, only, word};

const KIND: &str = "staff_queues";

/// The daily checklist of a role.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checklist {
    /// Who signs it.
    pub role: Code,
    /// What it asks for, each point once.
    pub points: Vec<Code>,
    /// The minute of the day at which it must be signed; nothing for `ops.checklistDue`.
    pub due: Option<u32>,
}

fn codes(value: &Value, name: &str) -> Option<Vec<Code>> {
    let all = each(value, name, |one| one.as_str().map(str::to_owned))?;
    let fine = !all.is_empty() && distinct(all.iter());
    fine.then(|| all.iter().map(|one| Code::parse(one).ok()).collect())?
}

/// A time such as `18:00` as the minute of the day.
fn minute(text: &str) -> Option<u32> {
    let (hour, minute) = text.split_once(':')?;
    let two = |part: &str| {
        let fine = part.len() == 2 && part.bytes().all(|b| b.is_ascii_digit());
        fine.then(|| part.parse::<u32>().ok())?
    };
    let (hour, minute) = (two(hour)?, two(minute)?);
    (hour < 24 && minute < 60).then(|| hour.checked_mul(60)?.checked_add(minute))?
}

fn read(document: &Value) -> Option<Vec<Checklist>> {
    let all = each(document, "checklists", |one| {
        Some(Checklist {
            role: Code::parse(&word(one, "role")?).ok()?,
            points: codes(one, "points")?,
            due: match one.get("due") {
                None => None,
                Some(due) => Some(minute(due.as_str()?)?),
            },
        })
    })?;
    let owners = all.iter().map(|one| one.role.as_str().to_owned());
    let owners: Vec<String> = owners.collect();
    distinct(owners.iter()).then_some(all)
}

/// The checklists of a release; none without a document.
///
/// # Errors
///
/// [`StartFault::Serve`] with the kind if the document cannot be used: a checklist without a
/// point, a role or a point named twice, or a time that is none.
pub fn checklists(all: &Documents) -> Result<Vec<Checklist>, StartFault> {
    match only(all, KIND)? {
        None => Ok(Vec::new()),
        Some(document) => read(document).ok_or(StartFault::Serve(KIND)),
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "a test fails loudly"
    )]

    use serde_json::json;

    use super::*;

    // Verifies: OPS-090, CFG-001.
    #[test]
    fn a_checklist_without_a_point_refuses_the_document() {
        let good = json!({
            "checklists": [{"role": "treasury", "points": ["bank_checked"], "due": "17:30"},
                {"role": "support_lead", "points": ["desk_closed"]}]});
        let found = read(&good).unwrap();
        assert_eq!(found[0].due, Some(17 * 60 + 30));
        assert_eq!(found[1].due, None);
        for (at, value) in [
            ("/checklists/0/points", json!(["a", "a"])),
            ("/checklists/0/points", json!([])),
            ("/checklists/0/points", json!(["Not a code"])),
            ("/checklists/0/due", json!("24:00")),
            ("/checklists/0/due", json!("7:30")),
            ("/checklists/0/role", json!("support_lead")),
        ] {
            let mut wrong = good.clone();
            *wrong.pointer_mut(at).unwrap() = value;
            assert_eq!(read(&wrong), None, "{wrong}");
        }
    }
}
