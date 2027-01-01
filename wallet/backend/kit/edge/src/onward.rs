// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Hands a call to the part that acts. That part checks the pass again; nothing that stands here
//! gives a right.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use aws_lc_rs::hmac;
use kit_contract::{Caller, Operation};
use kit_errors::{Class, Failure, GeneralError, Outward};
use kit_ids::SystemClock;
use kit_request::{Home, Reply};
use kit_wire::call::{CallFault, Request, Steps, call};
use kit_wire::tls::CertificateSource;
use serde_json::Value;

use crate::network::set_network;
use crate::routes::Routes;

/// How long the part that acts may take.
const ANSWER: Duration = Duration::from_secs(10);

/// What an edge knows of the way onward.
pub struct Onward {
    /// The addresses.
    pub routes: Routes,
    /// This program.
    pub home: Home,
    /// Its certificate.
    pub source: Arc<dyn CertificateSource>,
    /// The key that hashes the address of a customer.
    pub network: hmac::Key,
}

/// One call to hand on.
#[derive(Clone, Copy)]
pub struct Handed<'a> {
    /// The operation.
    pub operation: &'static Operation,
    /// The role of the person; nothing before sign-in.
    pub role: Option<Caller>,
    /// What travels beside the content: pass, idempotency key and the like. An empty one is
    /// left out.
    pub headers: &'a [(&'a str, &'a str)],
    /// The content.
    pub content: &'a [u8],
    /// The address of the customer; nothing where only a gateway is seen.
    pub from: Option<IpAddr>,
}

/// An error of this program as every part writes one.
#[must_use]
pub fn refused(error: GeneralError) -> Reply {
    let outward = Outward::refusal(&Failure::from(error), "");
    Reply {
        class: Some(outward.class()),
        body: outward.to_json().to_string().into_bytes(),
    }
}

/// The refusal of the part that acts, in the one form of errors. The parts carry that form as the
/// text of a `ConnectRPC` error. One that cannot be read says no more than its class; where not
/// even that tells that nothing happened, the outcome is unknown.
fn said(body: &[u8]) -> Reply {
    let value: Value = serde_json::from_slice(body).unwrap_or_default();
    let text = |name: &str| value.get(name).and_then(Value::as_str);
    let class = text("code").and_then(Class::from_connect);
    let form: Option<Value> = text("message").and_then(|text| serde_json::from_str(text).ok());
    let form = form.filter(|form| kit_errors::Received::read(form).is_some());
    if let (Some(class), Some(form)) = (class, form) {
        return Reply {
            class: Some(class),
            body: form.to_string().into_bytes(),
        };
    }
    let after = Duration::from_secs(5);
    refused(match class {
        Some(Class::Unauthenticated) => GeneralError::NotAuthenticated,
        Some(Class::PermissionDenied) => GeneralError::NotAllowed,
        Some(Class::NotFound) => GeneralError::NotFound,
        Some(Class::InvalidArgument) => GeneralError::InvalidRequest { field: "request" },
        Some(Class::ResourceExhausted) => GeneralError::TooManyRequests { after },
        Some(Class::Unavailable) => GeneralError::DependencyUnavailable { after },
        _ => GeneralError::DeadlineExceeded,
    })
}

impl Onward {
    /// Hands the call on, unchanged, and gives back what the part says.
    pub async fn act(&self, handed: Handed<'_>) -> Reply {
        let unreachable = GeneralError::DependencyUnavailable {
            after: Duration::from_secs(5),
        };
        let Some(place) = self.routes.place(handed.operation, handed.role) else {
            return refused(unreachable);
        };
        let given = handed.headers.iter().filter(|(_, value)| !value.is_empty());
        let mut headers: Vec<(String, String)> = given
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect();
        if let Some(from) = handed.from {
            set_network(&self.network, from, &mut headers);
        }
        let headers: Vec<(&str, &str)> = headers
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        let request = Request {
            operation: handed.operation.name,
            module: None,
            purpose: "",
            body: handed.content,
            time: ANSWER,
            headers: &headers,
        };
        let (source, clock) = (self.source.clone(), Arc::new(SystemClock));
        match call(source, self.home, place, request, clock, Steps(&|_| {})).await {
            Ok(answer) if answer.status == 200 => Reply {
                class: None,
                body: answer.body,
            },
            Ok(answer) => said(&answer.body),
            Err(CallFault::NotSent) => refused(unreachable),
            // Whether it took effect is not known, and the person is told so, never "refused".
            Err(CallFault::Unknown) => refused(GeneralError::DeadlineExceeded),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Verifies: ARC-004.
    #[test]
    fn a_refusal_keeps_its_code_and_what_says_nothing_is_never_a_yes() {
        let own = refused(GeneralError::KeyReused);
        let class = own.class.map_or("", Class::connect);
        let text = String::from_utf8_lossy(&own.body).into_owned();
        let sent = serde_json::json!({"code": class, "message": text}).to_string();
        let read = said(sent.as_bytes());
        assert_eq!((read.class, read.body), (own.class, own.body));
        for (body, class) in [
            (r#"{"code":"permission_denied"}"#, Class::PermissionDenied),
            (
                r#"{"code":"unauthenticated","message":""}"#,
                Class::Unauthenticated,
            ),
            (
                r#"{"code":"unavailable","message":"{}"}"#,
                Class::Unavailable,
            ),
            ("", Class::DeadlineExceeded),
            ("{}", Class::DeadlineExceeded),
            (r#"{"code":"fine"}"#, Class::DeadlineExceeded),
            (r#"{"code":"internal"}"#, Class::DeadlineExceeded),
        ] {
            let read = said(body.as_bytes());
            assert_eq!(read.class, Some(class), "{body}");
            assert_ne!(read.body, b"", "{body}");
        }
    }
}
