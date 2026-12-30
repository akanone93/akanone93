// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The entries that carry statements of other parts: the stop orders of the watch and the list
//! of a key ceremony, which brings the first staff keys.

use std::collections::BTreeSet;

use proofs::{Instant, LiftProof, StaffKey as Listed, StaffKind, StopAction, Text, Word as _};

use super::lists::{ADMINISTER, LIFT, are_two};
use crate::request::{ListChange, ListEntry};
use crate::service::PinService;
use crate::staff::{Order, check};
use crate::store::lists::{self, StaffKey};
use crate::store::{ODD_ROW, Tx};
use crate::{Guard, KeyService, PinError, Source};

/// The fewest persons that the list of a ceremony names.
const FEWEST_PERSONS: usize = 4;

impl<K: KeyService, G: Guard, S: Source> PinService<K, G, S> {
    /// Takes an order of the watch. A lift needs two staff signatures as well; a lift that a
    /// person asks for with own proofs is refused here, and the stop stays.
    pub(super) async fn apply_stop(
        &self,
        tx: &Tx<'_>,
        entry: &ListEntry,
        now: Instant,
    ) -> Result<(), PinError> {
        let text = std::str::from_utf8(&entry.content).map_err(|_| PinError::ProofInvalid)?;
        let statement = self
            .watch_statement(text, now)
            .and_then(|statement| {
                // The number and the name of the order are unique in `pin.stop`.
                let usage = statement.entry().entered();
                statement.use_once(usage)
            })
            .map_err(|_| PinError::ProofInvalid)?;
        let (stop, id) = (statement.body(), statement.common().jti.as_str());
        if entry.change != ListChange::Add {
            return Err(PinError::ProofInvalid);
        }
        let (action, scope, level) = match &stop.action {
            StopAction::Restrict(order) => (order.restriction.write(), &order.scope, order.level),
            StopAction::Lift(order) => {
                if !matches!(order.needs, LiftProof::TwoStaff) {
                    return Err(PinError::ProofInvalid);
                }
                let staff = Order {
                    kind: StaffKind::StopLift,
                    op: None,
                    object: id,
                    complete: &entry.content,
                };
                let places = &self.setup.places;
                let signers = check(tx, &entry.signatures, &staff, places, now).await?;
                if !are_two(&signers, LIFT, true) {
                    return Err(PinError::ProofInvalid);
                }
                ("lift".to_owned(), &order.scope, order.level)
            }
        };
        let order = lists::Order {
            id,
            number: stop.n,
            action,
            scope: scope.write(),
            level,
            until: stop.until,
        };
        if lists::add_stop(tx, &order).await? {
            Ok(())
        } else {
            Err(PinError::ProofInvalid)
        }
    }

    /// Takes the list of a key ceremony with the statements of two custodians. Its keys may
    /// administer staff keys and nothing else.
    pub(super) async fn apply_key_list(
        &self,
        tx: &Tx<'_>,
        entry: &ListEntry,
        now: Instant,
    ) -> Result<(), PinError> {
        let text = |bytes| std::str::from_utf8(bytes).map_err(|_| PinError::ProofInvalid);
        let (first, second) = (text(&entry.content)?, text(&entry.co_signed)?);
        let statement = self
            .custodian_list(first, second, now)
            .and_then(|statement| {
                // The number of the list is unique in `pin.staff_list`.
                let usage = statement.entry().entered();
                statement.use_once(usage)
            })
            .map_err(|_| PinError::ProofInvalid)?;
        let keys = &statement.body().keys;
        let persons: BTreeSet<String> = keys.iter().map(|key| key.staff().write()).collect();
        let is_next = statement.follows(lists::last_key_list(tx).await?).is_ok();
        let is_whole = entry.change == ListChange::Add && persons.len() >= FEWEST_PERSONS;
        if !is_next || !is_whole {
            return Err(PinError::ProofInvalid);
        }
        let number = statement.body().n;
        lists::add_key_list(tx, number, statement.payload_hash()).await?;
        for key in keys {
            // A key that is known, also one that has ended, stays as it is.
            lists::add_staff_key(tx, &of_ceremony(key)?).await?;
        }
        Ok(())
    }
}

/// The key as this service keeps it: from the beginning of its first day to the end of its last.
fn of_ceremony(key: &Listed) -> Result<StaffKey, PinError> {
    let written = key.write();
    let credential = written.split(';').nth(1).ok_or(ODD_ROW)?;
    let at = |day: proofs::Date, time: &str| {
        Instant::read(&format!("{}T{time}Z", day.write())).map_err(|_| PinError::ProofInvalid)
    };
    Ok(StaffKey {
        credential: Text::read(credential).map_err(|_| PinError::ProofInvalid)?,
        staff: key.staff().clone(),
        public: key
            .public()
            .try_into()
            .map_err(|_| PinError::ProofInvalid)?,
        rights: vec![ADMINISTER.to_owned()],
        from: at(key.first_day(), "00:00:00.000")?,
        until: at(key.last_day(), "23:59:59.999")?,
    })
}
