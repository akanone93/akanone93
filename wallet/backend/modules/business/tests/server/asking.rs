// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What the tests of the company and of its users ask with.

use kit_contract::Approval;
use kit_ids::PartyId;
use serde_json::{Value, json};

use crate::world::{World, caller, id};

pub(crate) fn party(text: &str) -> PartyId {
    PartyId::parse(text).unwrap()
}

pub(crate) fn right(service: &str, actions: &[&str]) -> Value {
    let actions: Vec<String> = actions
        .iter()
        .map(|a| format!("BUSINESS_ACTION_{a}"))
        .collect();
    json!({ "service": format!("BUSINESS_RIGHT_SERVICE_{service}"), "actions": actions,
        "allAccounts": true })
}

pub(crate) fn user(end: &str) -> Value {
    json!({ "partyId": id("pty", end), "rights": [right("PAYMENTS", &["VIEW"])] })
}

pub(crate) fn of(end: &str) -> Value {
    json!({ "partyId": id("pty", end) })
}

#[track_caller]
#[expect(
    clippy::needless_pass_by_value,
    reason = "each call hands over its answer"
)]
pub(crate) fn refused(done: Result<Value, String>, code: &str) {
    assert_eq!(done, Err(code.to_owned()));
}

pub(crate) fn decision(change: &Value, decision: &str) -> Value {
    json!({ "changeId": change["changeId"], "contentHash": change["contentHash"],
        "decision": format!("BUSINESS_DECISION_{decision}") })
}

impl World {
    /// The second administrator approves.
    pub(crate) async fn second_approves(&self, key: u32, change: &Value) -> Result<Value, String> {
        let ask = caller("DecideChange")
            .another()
            .showing(&[Approval::ApprovePlus]);
        self.ask(&ask, "DecideChange", key, decision(change, "APPROVE"))
            .await
    }

    pub(crate) async fn second(
        &self,
        name: &str,
        key: u32,
        request: Value,
    ) -> Result<Value, String> {
        self.ask(&caller(name).another(), name, key, request).await
    }

    pub(crate) async fn accepts(&self, key: u32, end: &str) -> Result<Value, String> {
        let request = json!({ "accountId": id("biz", end) });
        self.does("AcceptInvitation", key, request).await
    }

    pub(crate) fn users(&self) -> String {
        self.one("SELECT count(*) FROM business.member")
    }
}
