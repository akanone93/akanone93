// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `movement` says of one payment for a case or a report of fraud, and `onboarding` of an
//! application (W-0037).

use kit_contract::{EntityRef, Value, Wire as _};
use kit_ids::{Instant, PartyId};
use kit_money::Money;
use kit_program::ask::NotDone;
use serde_json::json;

use super::{GET_FOR_CASE, GET_STANDING, Net, text, unread};

/// `WLT-0004`: there is none, or it is somebody else's.
const NOT_FOUND: u16 = 4;

/// The facts of a payment. Every word is as it came, without its prefix.
#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "each is a fact of its own")]
pub(crate) struct Facts {
    pub(crate) movement_type: String,
    pub(crate) state: String,
    /// The result is known.
    pub(crate) known: bool,
    pub(crate) amount: Money,
    pub(crate) payer: Option<PartyId>,
    pub(crate) receiver: Option<PartyId>,
    pub(crate) destination: String,
    pub(crate) created_at: Instant,
    pub(crate) final_at: Option<Instant>,
    pub(crate) returned: bool,
    pub(crate) paid_before: bool,
    /// It ended without success, and money of the payer is still held or booked.
    pub(crate) money_missing: bool,
    pub(crate) receiver_ref: Option<EntityRef>,
}

/// An ID that may be absent. One that cannot be read makes the whole answer unreadable.
fn id<T>(value: &Value, name: &str, parse: impl Fn(&str) -> Option<T>) -> Result<Option<T>, ()> {
    let word = text(value, name);
    word.map(|word| parse(&word).ok_or(())).transpose()
}

impl Facts {
    fn of(value: &Value) -> Option<Self> {
        let word = |name: &str, prefix: &str| {
            let word = text(value, name)?;
            word.strip_prefix(prefix).map(str::to_owned)
        };
        // `false` is left out of an answer.
        let said = |name: &str| value.get(name).and_then(Value::as_bool) == Some(true);
        let party = |name: &str| id(value, name, |id| PartyId::parse(id).ok());
        let instant = |name: &str| id(value, name, |at| Instant::parse(at).ok());
        Some(Self {
            movement_type: text(value, "movementType")?,
            state: word("state", "MOVEMENT_STATE_")?,
            known: word("outcome", "MOVEMENT_OUTCOME_")? == "KNOWN",
            amount: Money::accept(value.get("amount")?.clone()).ok()?,
            payer: party("payerPartyId").ok()?,
            receiver: party("receiverPartyId").ok()?,
            destination: word("destinationKind", "MOVEMENT_ENDPOINT_KIND_")?,
            created_at: instant("createdAt").ok()??,
            final_at: instant("finalAt").ok()?,
            returned: said("returned"),
            paid_before: said("paidBefore"),
            money_missing: said("moneyMissing"),
            receiver_ref: id(value, "receiverRef", |id| EntityRef::parse(id).ok()).ok()?,
        })
    }
}

/// An application as `onboarding` tells it to the module of its kind.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Applied {
    pub(crate) state: String,
    pub(crate) party: Option<PartyId>,
    pub(crate) owners: Vec<PartyId>,
}

impl Applied {
    fn of(value: &Value) -> Option<Self> {
        let state = text(value, "state")?;
        let owners = value.get("ownerIds").and_then(Value::as_array);
        let owners = owners.map_or(&[][..], Vec::as_slice).iter();
        let owners = owners.map(|id| PartyId::parse(id.as_str()?).ok());
        Some(Self {
            state: state.strip_prefix("ONBOARDING_STATE_")?.to_owned(),
            party: id(value, "partyId", |id| PartyId::parse(id).ok()).ok()?,
            owners: owners.collect::<Option<_>>()?,
        })
    }

    /// Whether it still counts: it goes on, or it was completed.
    pub(crate) fn counts(&self) -> bool {
        let open = ["STARTED", "COLLECTING", "CHECKING", "REVIEW", "APPROVED"];
        open.contains(&self.state.as_str()) || self.completed()
    }

    pub(crate) fn completed(&self) -> bool {
        self.state == "COMPLETED"
    }
}

impl Net {
    /// The facts of a payment, or nothing if there is none for who asks.
    pub(crate) async fn facts(&self, movement: &str) -> Result<Option<Facts>, NotDone> {
        let body = json!({"movementId": movement});
        match self.read(GET_FOR_CASE, body).await {
            Ok(answer) => {
                let facts = answer.get("facts").and_then(Facts::of);
                facts.map(Some).ok_or_else(unread)
            }
            Err(fault) if fault.is(NOT_FOUND) => Ok(None),
            Err(fault) => Err(fault),
        }
    }

    /// An application of the kind that this module goes on with, or nothing.
    pub(crate) async fn applied(&self, application: &str) -> Result<Option<Applied>, NotDone> {
        let body = json!({"applicationId": application});
        match self.read(GET_STANDING, body).await {
            Ok(answer) => {
                let found = answer.get("standing").and_then(Applied::of);
                found.map(Some).ok_or_else(unread)
            }
            Err(fault) if fault.is(NOT_FOUND) => Ok(None),
            Err(fault) => Err(fault),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const WHO: &str = "pty_01m8qedc00e008000000000001";

    // Verifies: SUP-060.
    #[test]
    fn a_word_that_cannot_be_read_is_no_answer() {
        let good = json!({"movementType": "p2p_transfer", "state": "MOVEMENT_STATE_COMPLETED",
            "outcome": "MOVEMENT_OUTCOME_KNOWN", "moneyMissing": true,
            "amount": {"currencyCode": "USD", "minorUnits": "500"}, "payerPartyId": WHO,
            "sourceKind": "MOVEMENT_ENDPOINT_KIND_WALLET",
            "destinationKind": "MOVEMENT_ENDPOINT_KIND_EXTERNAL_ACCOUNT",
            "createdAt": "2026-12-01T09:15:04.120Z"});
        let read = Facts::of(&good).unwrap();
        assert!(read.known && read.money_missing && !read.returned && !read.paid_before);
        assert_eq!((read.receiver, read.final_at), (None, None));
        assert_eq!(read.destination, "EXTERNAL_ACCOUNT");
        for (name, wrong) in [
            ("payerPartyId", "somebody"),
            ("state", "COMPLETED"),
            ("outcome", "KNOWN"),
            ("createdAt", "yesterday"),
            ("finalAt", "never"),
            ("receiverRef", "an account"),
        ] {
            let mut bad = good.clone();
            let fields = bad.as_object_mut().unwrap();
            fields.insert(name.to_owned(), wrong.into());
            assert!(Facts::of(&bad).is_none(), "{name}");
        }
    }

    // Verifies: AGT-001, MER-001, BUS-001.
    #[test]
    fn an_application_counts_until_it_has_ended_without_success() {
        let of = |state: &str| {
            let state = format!("ONBOARDING_STATE_{state}");
            Applied::of(&json!({"state": state, "partyId": WHO, "ownerIds": [WHO]})).unwrap()
        };
        let open = ["STARTED", "COLLECTING", "CHECKING", "REVIEW", "APPROVED"];
        assert!(
            open.iter()
                .all(|state| of(state).counts() && !of(state).completed())
        );
        assert!(of("COMPLETED").counts() && of("COMPLETED").completed());
        let ended = ["REFUSED", "ABANDONED", "EXPIRED", "NEW_WORD"];
        assert!(ended.iter().all(|state| !of(state).counts()));
        let bad = json!({"state": "ONBOARDING_STATE_COMPLETED", "ownerIds": [WHO, "x"]});
        assert!(Applied::of(&bad).is_none());
    }
}
