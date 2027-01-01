// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calls of a person for a module that no program of the edge reaches: they come to a service,
//! which checks and records them as its own and hands them on unchanged (module map §4). The
//! module that acts checks the same pass again and believes nothing that the service says.

use kit_contract::{Module, Operation};
use kit_errors::Class;
use kit_request::passes_on;

use crate::ask::{Asking, NoAnswer, Question, Relayed};

/// What one service hands on.
pub struct Relay {
    via: Module,
    asking: Asking,
    operations: Vec<(String, Module, &'static Operation)>,
}

/// A refusal with its class and its body, both as the caller gets them.
pub(crate) type Refused = (Class, Vec<u8>);

impl Relay {
    /// The ways from this service, which hands nothing on yet.
    #[must_use]
    pub const fn new(via: Module, asking: Asking) -> Self {
        Self {
            via,
            asking,
            operations: Vec::new(),
        }
    }

    /// Adds those operations of a module that the table lets this service hand on. `asking`
    /// must reach the module under this name of its service.
    #[must_use]
    pub fn with(mut self, to: Module, service: &str, all: &'static [Operation]) -> Self {
        let listed = all.iter().filter(|one| passes_on(self.via, one.full_name));
        let named = listed.map(|one| (format!("{service}/{}", one.name), to, one));
        self.operations.extend(named);
        self
    }

    pub(crate) fn operation(&self, path: &str) -> Option<&'static Operation> {
        let mut all = self.operations.iter();
        all.find(|(known, ..)| known == path).map(|(.., one)| *one)
    }

    /// Hands a call on that was checked, and answers what came back.
    pub(crate) async fn hand_on(
        &self,
        operation: &'static Operation,
        mut question: Question<'_>,
        headers: &[(&'static str, &str)],
        request: &[u8],
    ) -> Result<Vec<u8>, Refused> {
        let none = |class| (class, Vec::new());
        let found = self.operations.iter().find(|(.., one)| {
            // The same declaration, not only the same name.
            std::ptr::eq(*one, operation)
        });
        let (_, to, _) = found.ok_or_else(|| none(Class::PermissionDenied))?;
        question.purpose = operation.full_name;
        let relayed = Relayed {
            to: *to,
            operation,
            headers,
            request,
        };
        let answer = self.asking.relay(relayed, question).await;
        let answer = answer.map_err(|fault| match fault {
            // Nothing was sent: the caller may try again at once.
            NoAnswer::NotSent => none(Class::Unavailable),
            // It may have taken effect, and only the same key tells.
            _ => none(Class::DeadlineExceeded),
        })?;
        if answer.status == 200 {
            return Ok(answer.body);
        }
        Err(said(&answer.body))
    }
}

/// The refusal of the module that acted, taken out of the form of the protocol. One that cannot
/// be read leaves open what happened.
fn said(body: &[u8]) -> Refused {
    let value: Option<serde_json::Value> = serde_json::from_slice(body).ok();
    let text = |name: &str| value.as_ref().and_then(|v| v.get(name)?.as_str());
    let class = text("code").and_then(Class::from_connect);
    match class {
        Some(class) => (
            class,
            text("message").unwrap_or_default().as_bytes().to_vec(),
        ),
        None => (Class::DeadlineExceeded, Vec::new()),
    }
}
