// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the engine asks of `risk`, in its own words: the program holds no crate of the module
//! that it asks (`ARC-001`).

use std::time::Duration;

use kit_contract::{
    Assurance, Declared, Effect, Misfit, Module, Operation, Reading, Rule, Value, Wire,
};
use kit_db::{DbError, Tx, Work};
use kit_ids::{MovementId, PartyId};
use kit_money::Money;
use kit_program::ask::{Asking, Question, intention};
use movement::{Screened, Screening};

/// The longest time of one question, which is asked inside a transaction.
const TIME: Duration = Duration::from_secs(2);

/// `risk.Decide` of the kind `payment`.
struct Decide;

struct Payment {
    movement: String,
    source: String,
    destination: String,
    amount: Money,
}

struct Outcome(String);

fn unread() -> Misfit {
    Misfit {
        field: "decision",
        rule: Rule::Form,
    }
}

impl Wire for Payment {
    fn decode(_: Value, _: Reading) -> Result<Self, Misfit> {
        Err(unread())
    }

    fn write(&self) -> Value {
        serde_json::json!({
            "kind": "RISK_DECISION_KIND_PAYMENT",
            "subjectId": self.movement,
            "partyId": self.source,
            "sourceOwnerRef": self.source,
            "payeeRef": self.destination,
            "amount": {
                "currencyCode": self.amount.currency().code(),
                "minorUnits": self.amount.minor_units().to_string(),
            },
            "startedBy": "RISK_STARTED_BY_PERSON",
        })
    }
}

impl Wire for Outcome {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        let found = value.get("decision").and_then(Value::as_str);
        found.map(|text| Self(text.to_owned())).ok_or_else(unread)
    }

    fn write(&self) -> Value {
        serde_json::json!({ "decision": self.0 })
    }
}

impl Declared for Decide {
    const OPERATION: &'static Operation = &Operation {
        name: "Decide",
        full_name: "risk.Decide",
        effect: Effect::Acts,
        access: &[],
        permissions: &[],
        feature: "",
        assurance: Assurance::Al0,
        steps: &[],
        acts: &[],
        confirmation: "",
        part: "",
        takes_id: false,
    };
    type Request = Payment;
    type Answer = Outcome;
}

/// Screening through the part `risk`; without its address nothing is ever answered.
pub struct Risk(pub Option<Asking>);

impl Screening for Risk {
    fn screen<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
        _: Money,
    ) -> Work<'t, Screened, DbError> {
        // A question without the movement would have no key.
        Box::pin(async { Ok(Screened::Missing) })
    }

    /// The part has no question before a payment yet: no hint, and the movement itself is judged.
    fn risk_hint<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: PartyId,
    ) -> Work<'t, Option<String>, DbError> {
        Box::pin(async { Ok(None) })
    }

    fn screen_movement<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        movement: MovementId,
        (source, destination): (PartyId, PartyId),
        amount: Money,
    ) -> Work<'t, Screened, DbError> {
        Box::pin(async move {
            let request = Payment {
                movement: movement.to_string(),
                source: source.to_string(),
                destination: destination.to_string(),
                amount,
            };
            let key = intention(&["movement", &request.movement]);
            let (Some(risk), Some(key)) = (&self.0, key) else {
                return Ok(Screened::Missing);
            };
            let question = Question {
                purpose: "movement.Submit",
                key: Some(&key),
                pass: None,
                time: TIME,
            };
            let answer = risk.ask::<Decide>(Module::Risk, &request, question).await;
            Ok(match answer.as_ref().map(|outcome| outcome.0.as_str()) {
                Ok("RISK_OUTCOME_ALLOW") => Screened::Clear,
                Ok("RISK_OUTCOME_REFUSE") => Screened::Refused,
                _ => Screened::Missing,
            })
        })
    }
}
