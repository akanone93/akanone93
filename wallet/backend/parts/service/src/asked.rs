// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What `operations` asks of `risk`, in the caller's own words: the program holds no crate of
//! the module that it asks (`ARC-001`). A test compares it with the declaration and reads
//! what is written with the types of the owner.

use std::time::Duration;

use kit_contract::{
    Assurance, Code, Declared, Effect, Misfit, Module, Operation, Principal, Reading, Rule, Value,
    Wire,
};
use kit_program::ask::{Asking, Question, intention};
use operations::{Down, StaffAct, StaffOutcome};

/// The longest time of one question.
const TIME: Duration = Duration::from_secs(5);

/// `risk.Decide` of the kind `staff_action`.
struct Decide;

struct Act {
    staff: String,
    subject: String,
    action: String,
}

struct Decision(String);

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

impl Wire for Act {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        Ok(Self {
            staff: text(&value, "staffId")?,
            subject: text(&value, "subjectId")?,
            action: text(&value, "action")?,
        })
    }

    fn write(&self) -> Value {
        serde_json::json!({
            "kind": "RISK_DECISION_KIND_STAFF_ACTION",
            "staffId": self.staff,
            "subjectId": self.subject,
            "action": self.action,
            "startedBy": "RISK_STARTED_BY_PERSON",
        })
    }
}

impl Wire for Decision {
    fn decode(value: Value, _: Reading) -> Result<Self, Misfit> {
        text(&value, "decision").map(Self)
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
    type Request = Act;
    type Answer = Decision;
}

/// The words of the four answers; any other word is no answer.
fn outcome(word: &str) -> Result<StaffOutcome, Down> {
    match word {
        "RISK_OUTCOME_ALLOW" => Ok(StaffOutcome::Allow),
        "RISK_OUTCOME_CHALLENGE" => Ok(StaffOutcome::Challenge),
        "RISK_OUTCOME_HOLD" => Ok(StaffOutcome::Hold),
        "RISK_OUTCOME_REFUSE" => Ok(StaffOutcome::Refuse),
        _ => Err(Down),
    }
}

/// What `risk` decides about this act of this member of staff. No answer is down.
pub(crate) async fn decide(
    asking: &Asking,
    principal: &Principal,
    act: StaffAct<'_>,
) -> Result<StaffOutcome, Down> {
    let staff = principal.staff_id().ok_or(Down)?.to_string();
    Code::parse(act.action).map_err(|_| Down)?;
    let parts = ["risk.Decide", &staff, act.action, act.subject, act.key];
    let key = intention(&parts).ok_or(Down)?;
    let own = Module::Operations.purposes();
    let purpose = if own.contains(&act.action) {
        act.action
    } else {
        "ops.PrepareAction"
    };
    let question = Question {
        purpose,
        key: Some(&key),
        pass: None,
        time: TIME,
    };
    let request = Act {
        subject: act.subject.to_owned(),
        action: act.action.to_owned(),
        staff,
    };
    let answer = asking.ask::<Decide>(Module::Risk, &request, question).await;
    outcome(&answer.map_err(|_| Down)?.0)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: ARC-004, RSK-100.
    #[test]
    fn the_question_is_the_operation_of_its_owner_and_an_unknown_word_is_no_yes() {
        let declared = risk::OPERATIONS
            .iter()
            .find(|o| o.full_name == "risk.Decide");
        let declared = declared.unwrap();
        assert_eq!(declared.name, Decide::OPERATION.name);
        assert_eq!(declared.effect, Decide::OPERATION.effect);
        let written = Act {
            staff: "stf_01m8qedc00e008000000000001".to_owned(),
            subject: "pty_01m8qedc00e008000000000001".to_owned(),
            action: "risk.DecideCase:release".to_owned(),
        };
        risk::DecideRequest::read(written.write()).unwrap();
        assert_eq!(outcome("RISK_OUTCOME_UNSPECIFIED"), Err(Down));
        assert_eq!(outcome(""), Err(Down));
    }
}
