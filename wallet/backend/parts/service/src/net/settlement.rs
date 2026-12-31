// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `merchants` and `agents` ask of `settlement`: batches, and the end of a payout account.
//! Both go with the pass of the person, which `settlement` checks itself.

use kit_contract::Value;
use kit_program::ask::NotDone;
use serde_json::json;

use super::{END_PAYOUT_ACCOUNT, GET_BATCH, LIST_BATCHES, Net, step, text, unread};

/// `NOT_FOUND`: there is none, or it belongs to somebody else.
const NOT_FOUND: u16 = 4;

/// Which batches of a counterparty.
#[derive(Clone, Copy, Default)]
pub(crate) struct Days<'a> {
    pub(crate) from: Option<&'a str>,
    pub(crate) to: Option<&'a str>,
    pub(crate) page: Option<&'a str>,
}

/// Batches in the words of the interface, and the lines of the one that was asked for.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Found {
    pub(crate) batches: Vec<Value>,
    pub(crate) lines: Vec<Value>,
    pub(crate) next: Option<String>,
}

fn list(answer: &mut Value, name: &str) -> Option<Vec<Value>> {
    // A list without entries may be left out.
    match answer.get_mut(name).map(Value::take) {
        None => Some(Vec::new()),
        Some(Value::Array(all)) => Some(all),
        Some(_) => None,
    }
}

/// Whether the batch belongs to this counterparty of this party.
fn belongs(batch: &Value, counterparty: &str, party: &str) -> bool {
    let is = |name, own: &str| text(batch, name).is_some_and(|found| found == own);
    is("counterparty", counterparty) && is("partyId", party)
}

/// An answer about somebody else is no answer.
fn found(mut answer: Value, whose: (&str, &str)) -> Option<Found> {
    let mut batches = list(&mut answer, "batches")?;
    if let Some(one) = answer.get_mut("batch").map(Value::take) {
        batches.push(one);
    }
    let own = batches.iter().all(|one| belongs(one, whose.0, whose.1));
    own.then_some(Found {
        batches,
        lines: list(&mut answer, "lines")?,
        next: text(&answer, "nextPageToken"),
    })
}

impl Net {
    /// The batches of a counterparty.
    pub(crate) async fn batches(
        &self,
        counterparty: &str,
        party: &str,
        days: Days<'_>,
    ) -> Result<Found, NotDone> {
        let mut body = json!({"counterparty": counterparty, "partyId": party});
        let given = [
            ("fromDate", days.from),
            ("toDate", days.to),
            ("pageToken", days.page),
        ];
        if let Some(fields) = body.as_object_mut() {
            for (name, value) in given {
                fields.extend(value.map(|value| (name.to_owned(), value.into())));
            }
        }
        let answer = self.read(LIST_BATCHES, body).await?;
        found(answer, (counterparty, party)).ok_or_else(unread)
    }

    /// One batch with a page of its lines; nothing for a batch of somebody else.
    pub(crate) async fn batch(
        &self,
        counterparty: &str,
        party: &str,
        id: &str,
        page: Option<&str>,
    ) -> Result<Option<Found>, NotDone> {
        let mut body = json!({"batchId": id});
        if let (Some(page), Some(fields)) = (page, body.as_object_mut()) {
            fields.insert("pageToken".to_owned(), page.into());
        }
        match self.read(GET_BATCH, body).await {
            Ok(answer) if answer.get("batch").is_none() => Err(unread()),
            Ok(answer) => Ok(found(answer, (counterparty, party))),
            Err(refused) if refused.is(NOT_FOUND) => Ok(None),
            Err(other) => Err(other),
        }
    }

    /// Ends a payout account, with the same key for every repeat of the same end; `false` where
    /// `settlement` knows no such account of this owner.
    pub(crate) async fn end_payout(
        &self,
        counterparty: &str,
        destination: &str,
    ) -> Result<bool, NotDone> {
        let key = step(&["end_payout", counterparty, destination])?;
        let body = json!({"counterparty": counterparty, "destinationId": destination});
        match self.act(END_PAYOUT_ACCOUNT, &key, body).await {
            Ok(answer) => {
                let state = answer.pointer("/destination/state").and_then(Value::as_str);
                // Any other state would tell the owner that the account is gone while it is not.
                match state {
                    Some("SETTLEMENT_DESTINATION_STATE_ENDED") => Ok(true),
                    _ => Err(unread()),
                }
            }
            Err(refused) if refused.is(NOT_FOUND) => Ok(false),
            Err(other) => Err(other),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: ARC-105, MER-071.
    #[test]
    fn an_answer_about_somebody_else_is_none() {
        let batch = |whose: &str, party: &str| json!({"counterparty": whose, "partyId": party});
        let of = ("mer_1", "pty_1");
        let read = |answer| found(answer, of);
        let own = read(json!({"batch": batch("mer_1", "pty_1"), "lines": [{}],
            "nextPageToken": "2"}));
        let own = own.unwrap();
        assert_eq!((own.batches.len(), own.lines.len()), (1, 1));
        assert_eq!(own.next.as_deref(), Some("2"));
        assert_eq!(read(json!({})), Some(Found::default()));
        for strange in [
            json!({"batches": [batch("mer_1", "pty_1"), batch("mer_2", "pty_1")]}),
            json!({"batches": [batch("mer_1", "pty_2")]}),
            json!({"batch": {"counterparty": "mer_1"}}),
            json!({"batches": "none"}),
        ] {
            assert_eq!(read(strange), None);
        }
    }
}
