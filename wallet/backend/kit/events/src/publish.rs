// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writing an event in the transaction of the change it is about.

use std::fmt::Display;

use kit_db::{DbError, Owner, RowId, Tx};
use serde_json::Value;

use crate::queries::WriteEvent;

/// A module that gets some of the events of another one, as the module map allows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subscription {
    /// The name of the subscriber: a module, or another receiver such as the app stream.
    pub subscriber: &'static str,
    /// The types that it gets. It gets those of one subject in order.
    pub kinds: &'static [&'static str],
}

/// The events of one module with their subscribers, as [`published!`](crate::published) declares
/// them.
pub trait Published: Sized {
    /// The module that defines the events and holds their outbox.
    type Module: Owner;
    /// The name of the module in the module map, which stands in the source of its events. The
    /// types begin with the name of its schema, and the two can differ.
    const SOURCE: &'static str;
    /// Every type with its major version, such as `ledger.journalPosted.v1`.
    const KINDS: &'static [&'static str];
    /// Who gets which events. The same subscriber stands here once.
    const SUBSCRIPTIONS: &'static [Subscription];

    /// The type of this event.
    fn kind(&self) -> &'static str;

    /// The `data` of the envelope: IDs, codes, amounts and states.
    fn data(&self) -> Value;
}

/// Declares who gets the generated events of a module. The crate that calls it depends on
/// `kit-contract`, whose `EventSet` the events implement.
///
/// ```text
/// kit_events::published!(LedgerEvent: source = "ledger", module = Ledger, subscribers = [
///     "movement" => ["ledger.holdExpired.v1"],
/// ]);
/// ```
#[macro_export]
macro_rules! published {
    ($event:ty: source = $source:literal, module = $module:ty, subscribers = [
        $($subscriber:literal => [$($kind:literal),+ $(,)?]),* $(,)?
    ]) => {
        impl $crate::Published for $event {
            type Module = $module;
            const SOURCE: &'static str = $source;
            const KINDS: &'static [&'static str] =
                <$event as kit_contract::EventSet>::KINDS;
            const SUBSCRIPTIONS: &'static [$crate::Subscription] = &[$(
                $crate::Subscription { subscriber: $subscriber, kinds: &[$($kind),+] }
            ),*];

            fn kind(&self) -> &'static str {
                kit_contract::EventSet::kind(self)
            }

            fn data(&self) -> $crate::Value {
                kit_contract::EventSet::data(self)
            }
        }
    };
}

/// The schema in the name of a type: `ledger` for `ledger.journalPosted.v1`.
pub(crate) fn schema_of(kind: &str) -> &str {
    kind.split_once('.').map_or("", |(schema, _)| schema)
}

/// What is wrong with the declaration of a module: types of another module, a subscriber that
/// stands twice, or a type that the module does not define. A test of each module that writes
/// events expects an empty list.
#[must_use]
pub fn check_subscriptions<E: Published>() -> Vec<String> {
    let mut findings = Vec::new();
    let schema = <E::Module as Owner>::MODULE.name();
    for kind in E::KINDS {
        if schema_of(kind) != schema {
            findings.push(format!("{kind} is not of the module {schema}"));
        }
    }
    let mut known: Vec<&str> = Vec::new();
    for Subscription { subscriber, kinds } in E::SUBSCRIPTIONS {
        if known.contains(subscriber) {
            findings.push(format!("{subscriber} stands twice"));
        }
        known.push(subscriber);
        for kind in *kinds {
            if !E::KINDS.contains(kind) {
                findings.push(format!("{subscriber} wants {kind}, which does not exist"));
            }
        }
    }
    findings
}

/// The place of a written event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Written {
    /// The ID of the event as the key of a row.
    pub id: RowId,
    /// Its number within the subject, starting at 1, without gaps.
    pub sequence: i64,
}

/// Writes an event into the open transaction, so that it exists if, and only if, the change
/// does. The subject is what the event is about: the ID of an entity, a UUID, a business day also
/// of one currency (`XAF:2026-12-01`), or a word with a number (`block:7`). Its events get their
/// numbers in the order in which their transactions complete.
///
/// # Errors
/// Every `DbError` of the statement, also when the subject is no ID or the data is too large.
pub async fn write<E: Published>(
    tx: &mut Tx<'_>,
    subject: impl Display,
    event: &E,
) -> Result<Written, DbError> {
    let kind = event.kind();
    let (subject, data) = (subject.to_string(), event.data().to_string());
    let subscribers: Vec<&str> = E::SUBSCRIPTIONS
        .iter()
        .filter(|entry| entry.kinds.contains(&kind))
        .map(|entry| entry.subscriber)
        .collect();
    let trace = tx.request().trace;
    let values = (
        subject.as_str(),
        kind,
        trace,
        data.as_str(),
        subscribers.as_slice(),
    );
    let written = tx.optional::<WriteEvent<E::Module>>(values).await?;
    written
        .map(|(id, sequence)| Written { id, sequence })
        .ok_or(DbError::Form {
            query: "WriteEvent",
        })
}
