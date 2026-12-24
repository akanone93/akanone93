// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The daily comparison of records with the movements they name, in both directions.

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use kit_db::{At, DbError, Owner, Reason, Tx};
use kit_errors::RecordId;
use kit_ids::{BusinessDate, MovementId};
use kit_jobs::{Plan, report_all};

/// A record of the module with one movement that it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordView {
    /// The record.
    pub record: RecordId,
    /// The movement it names.
    pub movement: MovementId,
    /// Whether it still waits for the end of the movement.
    pub open: bool,
}

/// A movement as the engine answers it, with the record that it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementView {
    /// The movement.
    pub movement: MovementId,
    /// The record it was made for.
    pub record: RecordId,
    /// Since when its state is final.
    pub final_since: Option<At>,
}

/// How a record and a movement disagree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Difference {
    /// The record names a movement that does not exist.
    MovementMissing,
    /// The movement names a record that does not exist.
    RecordMissing,
    /// The movement names a record that does not name it.
    NotNamed,
    /// The record names a movement that was made for another one.
    NamesAnother,
    /// The record has ended and its movement has not.
    ClosedBeforeFinal,
    /// The movement is final and the record is open; overdue after `flow.staffAfter`.
    OpenAfterFinal {
        /// Whether staff have to see it.
        overdue: bool,
    },
}

impl Difference {
    /// Whether it stands in the list of failed jobs. Only a record that may still be completed
    /// in the usual way does not.
    #[must_use]
    pub fn needs_staff(self) -> bool {
        self != Self::OpenAfterFinal { overdue: false }
    }

    const fn reason(self) -> Reason {
        Reason::new(match self {
            Self::MovementMissing => "movement_missing",
            Self::RecordMissing => "record_missing",
            Self::NotNamed => "movement_not_named",
            Self::NamesAnother => "names_another_record",
            Self::ClosedBeforeFinal => "closed_before_final",
            Self::OpenAfterFinal { .. } => "open_after_final",
        })
    }
}

/// One difference, with both IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Finding {
    /// The record.
    pub record: RecordId,
    /// The movement.
    pub movement: MovementId,
    /// What differs.
    pub difference: Difference,
}

/// Every difference between the records and the movements. Give both whole: what is missing
/// from a list counts as not there.
#[must_use]
pub fn compare(
    records: &[RecordView],
    movements: &[MovementView],
    now: At,
    staff_after: Duration,
) -> Vec<Finding> {
    let known: BTreeMap<MovementId, &MovementView> =
        movements.iter().map(|view| (view.movement, view)).collect();
    let mut names = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut findings = Vec::new();
    for view in records {
        let record = view.record.to_string();
        names.insert((record.clone(), view.movement));
        ids.insert(record);
        let difference = match known.get(&view.movement) {
            None => Some(Difference::MovementMissing),
            Some(other) if other.record != view.record => Some(Difference::NamesAnother),
            Some(other) => match (view.open, other.final_since) {
                (true, Some(since)) => Some(Difference::OpenAfterFinal {
                    overdue: now >= since.later(staff_after),
                }),
                (false, None) => Some(Difference::ClosedBeforeFinal),
                _ => None,
            },
        };
        findings.extend(difference.map(|difference| Finding {
            record: view.record,
            movement: view.movement,
            difference,
        }));
    }
    for view in movements {
        let record = view.record.to_string();
        let difference = if !ids.contains(&record) {
            Difference::RecordMissing
        } else if names.contains(&(record, view.movement)) {
            continue;
        } else {
            Difference::NotNamed
        };
        findings.push(Finding {
            record: view.record,
            movement: view.movement,
            difference,
        });
    }
    findings
}

/// Puts each difference that staff have to see into the list of failed jobs, under the record,
/// the movement and the business day. Returns how many entries are new.
///
/// # Errors
/// Every `DbError` of the statement.
pub async fn list_for_staff<M: Owner>(
    tx: &mut Tx<'_>,
    module: M,
    plan: &Plan,
    day: BusinessDate,
    findings: &[Finding],
) -> Result<usize, DbError> {
    let entries: BTreeMap<String, Reason> = findings
        .iter()
        .filter(|finding| finding.difference.needs_staff())
        .map(|finding| {
            let key = format!("{}:{}:{day}", finding.record, finding.movement);
            (key, finding.difference.reason())
        })
        .collect();
    report_all(tx, module, plan, &entries).await
}
