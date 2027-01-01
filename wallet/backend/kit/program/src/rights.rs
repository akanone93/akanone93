// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `party.CheckRight` of the part `people` as the source of the rights of a person who acts for
//! a company, shop or agent (`PTY-060`, `PTY-061`). It is asked for every call and nothing is
//! kept. No answer is a no.

use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use kit_contract::{Code, EntityRef, Module, Operation};
use kit_ids::PartyId;
use kit_request::Home;
use serde_json::{Value, json};

use crate::client::{Request, Target, call};
use crate::ground::RightsSource;
use crate::tls::{CertificateSource, Time};

/// The longest that all questions for one call may take together.
pub const RIGHTS_DEADLINE: Duration = Duration::from_secs(2);
/// The service of the module `parties`.
pub const PARTY_SERVICE: &str = "wallet.v1.PartyService";
/// Asked for an operation that only reads and names no right of its own.
const TO_READ: &str = "view";

/// What an adult who acts for another adult may see (`PTY-121`).
const SEE: &[&str] = &["help.view"];
/// What such a person may pay with: everybody, or the payees that the owner has named.
const PAY: &[&str] = &["help.pay", "help.pay_named"];
/// Everything that is open to an adult who acts for another adult (parties.md §15.1), with the
/// rights of which one is enough. An operation that is not here refuses such a person, also one
/// that only reads.
pub const OF_HELPERS: [(&str, &[&str]); 8] = [
    ("wallet.Get", SEE),
    ("wallet.List", SEE),
    ("wallet.GetBalance", SEE),
    ("wallet.ListEntries", SEE),
    ("movement.Get", SEE),
    ("movement.Quote", PAY),
    ("movement.Submit", PAY),
    ("transfer.Prepare", PAY),
];

/// Asks the part `people`.
pub struct PartyRights {
    /// The cell, environment and program that asks.
    pub home: Home,
    /// Where `people` listens; its service is [`PARTY_SERVICE`].
    pub people: Target,
    /// The certificates of this program.
    pub source: Arc<dyn CertificateSource>,
    /// The clock of the certificates.
    pub time: Time,
}

/// The rights that are asked for an operation: those its declaration names for a person who
/// acts for somebody else; `view` for one that only reads and names none; nothing for a change
/// that names none, which therefore is refused.
fn asked(operation: &'static Operation) -> Vec<&'static str> {
    let own: Vec<&'static str> = operation.of_others().collect();
    if own.is_empty() && !operation.changes() {
        return vec![TO_READ];
    }
    own
}

impl PartyRights {
    /// Whether `people` says yes; anything else is a no.
    async fn holds(&self, asker: (Module, &str), question: &Value) -> bool {
        let body = question.to_string();
        let request = Request {
            operation: "CheckRight",
            module: Some(asker.0),
            purpose: asker.1,
            body: body.as_bytes(),
            time: RIGHTS_DEADLINE,
            headers: &[],
        };
        let (source, clock) = (self.source.clone(), self.time.clone());
        let answer = call(source, self.home, &self.people, request, clock).await;
        let Ok(answer) = answer else {
            return false;
        };
        let read = serde_json::from_slice::<Value>(&answer.body);
        answer.status == 200
            && read.is_ok_and(|body| body.get("relationId").is_some_and(Value::is_string))
    }

    async fn ask(
        &self,
        person: PartyId,
        whom: &EntityRef,
        operation: &'static Operation,
    ) -> Option<Vec<Code>> {
        let name = operation.full_name;
        let mut modules = Module::ALL.iter().copied();
        let module = modules.find(|module| module.purposes().contains(&name))?;
        let mut held = Vec::new();
        let helps = OF_HELPERS.iter().find(|(known, _)| *known == name);
        let helps = helps.map_or(&[][..], |(_, rights)| *rights);
        for right in asked(operation).into_iter().chain(helps.iter().copied()) {
            let question = json!({
                "partyId": person.to_string(),
                "forRef": whom.as_str(),
                "right": right,
            });
            if self.holds((module, name), &question).await {
                held.push(Code::parse(right).ok()?);
                // One relation gives either the rights of a helper or others, never both.
                if helps.contains(&right) {
                    break;
                }
            }
        }
        (!held.is_empty()).then_some(held)
    }
}

impl RightsSource for PartyRights {
    fn rights<'a>(
        &'a self,
        person: PartyId,
        whom: &'a EntityRef,
        operation: &'static Operation,
    ) -> Pin<Box<dyn Future<Output = Option<Vec<Code>>> + Send + 'a>> {
        let answered = tokio::time::timeout(RIGHTS_DEADLINE, self.ask(person, whom, operation));
        Box::pin(async move { answered.await.ok().flatten() })
    }
}
