// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What this program asks of other modules, in the caller's own words: the program holds no
//! crate of the module that it asks (`ARC-001`). A test compares each with the declaration
//! and reads what is written with the types of the owner.

use kit_contract::{
    Assurance, Declared, Effect, Misfit, Module, Operation, Reading, Rule, Value, Wire,
};
use kit_program::ask::{Asking, Question, intention};
use std::time::Duration;

/// The longest time of one question.
const TIME: Duration = Duration::from_secs(5);
const RESTRICTED: &str = "PARTY_STATE_RESTRICTED";

/// `party.SetStatus` with which `risk` restricts a person (`RSK-066`).
struct Restrict;

/// The request.
struct Restriction(String);

/// The state of the person after it.
struct State(String);

fn unread(field: &'static str) -> Misfit {
    Misfit {
        field,
        rule: Rule::Form,
    }
}

fn text(value: &Value, field: &'static str) -> Result<String, Misfit> {
    let found = value.get(field).and_then(Value::as_str);
    found.map(str::to_owned).ok_or_else(|| unread(field))
}

impl Wire for Restriction {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        text(&value, "partyId").map(Self)
    }

    fn write(&self) -> Value {
        serde_json::json!({
            "partyId": self.0,
            "state": RESTRICTED,
            "reasonCode": "risk_case",
            "source": "PARTY_RESTRICTION_SOURCE_RISK",
        })
    }
}

impl Wire for State {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        text(&value, "state").map(Self)
    }

    fn write(&self) -> Value {
        serde_json::json!({ "state": self.0 })
    }
}

impl Declared for Restrict {
    const OPERATION: &'static Operation = &Operation {
        name: "SetStatus",
        full_name: "party.SetStatus",
        effect: Effect::Writes,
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
    type Request = Restriction;
    type Answer = State;
}

/// Whether `parties` says that the person is restricted now. `once` names this one attempt.
/// No answer is no: the job asks again.
pub(crate) async fn restrict(asking: &Asking, party: &str, once: &str) -> bool {
    let Some(key) = intention(&["party.SetStatus", party, once]) else {
        return false;
    };
    let question = Question {
        purpose: "risk.DecideCase",
        key: Some(&key),
        pass: None,
        time: TIME,
    };
    let request = Restriction(party.to_owned());
    let answer = asking
        .ask::<Restrict>(Module::Parties, &request, question)
        .await;
    answer.is_ok_and(|state| state.0 == RESTRICTED)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: ARC-004.
    #[test]
    fn the_question_is_the_operation_of_its_owner() {
        let mut all = parties::OPERATIONS.iter();
        let declared = all.find(|o| o.full_name == "party.SetStatus").unwrap();
        assert_eq!(declared.name, Restrict::OPERATION.name);
        assert_eq!(declared.effect, Restrict::OPERATION.effect);
        let written = Restriction("pty_01m8qedc00e008000000000001".to_owned()).write();
        parties::SetStatusRequest::read(written).unwrap();
    }
}
