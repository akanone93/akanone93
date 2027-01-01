// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Calls to the systems outside through `connectors`. The content is JSON in the form of the
//! contract of the connector type; it is never logged and never kept.

use std::fmt::Write as _;

use aws_lc_rs::hmac;
use kit_contract::{UuidText, Value};
use kit_program::ask::NotDone;
use serde_json::json;

use super::{CALL_DIRECT, Net, text, unread};

/// The types of connectors that the modules of this program use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    CoreBanking,
    PaymentNetwork,
    CardProcessor,
    CreditBureau,
    Biller,
    Remittance,
    LoanProvider,
    SavingsProvider,
    Insurance,
    Investments,
    Sms,
    /// The gateway that is asked when the first one cannot.
    SmsSecond,
    Push,
    Email,
    /// The register of persons, companies and reported accounts.
    Registry,
}

/// The setting that names the connector of each type.
pub(super) const TYPES: &[(Kind, &str)] = &[
    (Kind::CoreBanking, "connector.core_banking"),
    (Kind::PaymentNetwork, "connector.payment_network"),
    (Kind::CardProcessor, "connector.card_processor"),
    (Kind::CreditBureau, "connector.credit_bureau"),
    (Kind::Biller, "connector.biller"),
    (Kind::Remittance, "connector.remittance"),
    (Kind::LoanProvider, "connector.loan_provider"),
    (Kind::SavingsProvider, "connector.savings_provider"),
    (Kind::Insurance, "connector.insurance"),
    (Kind::Investments, "connector.investments"),
    (Kind::Sms, "connector.sms"),
    (Kind::SmsSecond, "connector.sms_second"),
    (Kind::Push, "connector.push"),
    (Kind::Email, "connector.email"),
    (Kind::Registry, "connector.registry"),
];

/// The class of a complete answer from outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Class {
    Done,
    /// The other side has said no.
    Refused,
    /// The other side has taken it and will answer later.
    Accepted,
}

/// What an operation outside is about.
#[derive(Clone, Copy)]
pub(crate) struct Outward<'a> {
    pub(crate) kind: Kind,
    /// The operation of the contract, such as `GetBill`.
    pub(crate) operation: &'a str,
    /// The registered purpose, such as `enquiry`.
    pub(crate) purpose: &'a str,
    /// The record or person that it is about.
    pub(crate) owner: Option<&'a str>,
    pub(crate) consent: Option<&'a str>,
}

/// A complete answer.
pub(crate) struct Said {
    pub(crate) class: Class,
    pub(crate) content: Value,
    /// The reference of the other side, if it has one.
    pub(crate) reference: Option<String>,
}

fn hash_of(key: &hmac::Key, content: &str) -> Option<String> {
    let mut hash = String::new();
    for byte in hmac::sign(key, content.as_bytes()).as_ref() {
        write!(hash, "{byte:02x}").ok()?;
    }
    Some(hash)
}

fn read(answer: &Value) -> Option<Result<Said, NotDone>> {
    let class = match text(answer, "class")?.strip_prefix("CONNECTOR_ANSWER_CLASS_")? {
        "DONE" => Class::Done,
        "REFUSED" => Class::Refused,
        "ACCEPTED" => Class::Accepted,
        "NOT_SENT" | "BUSY" => return Some(Err(NotDone::NotSent)),
        "UNKNOWN" => return Some(Err(unread())),
        _ => return None,
    };
    let parts = answer.get("contentParts").and_then(Value::as_array);
    let parts = parts.map_or(&[][..], Vec::as_slice).iter();
    let content = parts.map(Value::as_str).collect::<Option<String>>()?;
    let content = if content.is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&content).ok()?
    };
    Some(Ok(Said {
        class,
        content,
        reference: text(answer, "externalRef"),
    }))
}

impl Net {
    /// The connector of a type, if the configuration names one.
    pub(crate) fn connector(&self, kind: Kind) -> Option<&str> {
        self.connectors.get(&kind).map(String::as_str)
    }

    /// A name for a party that one system outside gets in place of its number, and that no other
    /// system knows.
    pub(crate) fn pseudonym(&self, system: &str, party: &str) -> Option<String> {
        hash_of(
            self.content.as_ref()?,
            &format!("pseudonym:{system}:{party}"),
        )
    }

    /// Calls an operation outside once under this key. A type without a connector is not
    /// called.
    pub(crate) async fn outward(
        &self,
        what: Outward<'_>,
        key: &UuidText,
        content: &Value,
    ) -> Result<Said, NotDone> {
        let connector = self.connectors.get(&what.kind).ok_or(NotDone::NotSent)?;
        let secret = self.content.as_ref().ok_or(NotDone::NotSent)?;
        let content = content.to_string();
        let mut body = json!({"connectorId": connector, "operation": what.operation,
            "requestKey": key.as_str(), "purpose": what.purpose,
            "contentHash": hash_of(secret, &content).ok_or(NotDone::NotSent)?,
            "contentParts": [content]});
        let fields = body.as_object_mut().ok_or(NotDone::NotSent)?;
        for (name, value) in [("ownerRef", what.owner), ("consentId", what.consent)] {
            if let Some(value) = value {
                fields.insert(name.to_owned(), value.into());
            }
        }
        let answer = self.act(CALL_DIRECT, key, body).await?;
        read(&answer).unwrap_or_else(|| Err(unread()))
    }

    /// Reads outside: each time anew, and only a done answer counts. Nothing comes back if
    /// the other side does not know the thing.
    pub(crate) async fn enquire(
        &self,
        kind: Kind,
        operation: &str,
        purpose: &str,
        content: &Value,
    ) -> Result<Option<Value>, NotDone> {
        let key = self.fresh().ok_or(NotDone::NotSent)?;
        let what = Outward {
            kind,
            operation,
            purpose,
            owner: None,
            consent: None,
        };
        let said = self.outward(what, &key, content).await?;
        match said.class {
            Class::Done => Ok(Some(said.content)),
            Class::Refused => Ok(None),
            Class::Accepted => Err(unread()),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    // Verifies: CNX-021.
    #[test]
    fn only_a_complete_answer_counts() {
        let done = json!({"class": "CONNECTOR_ANSWER_CLASS_DONE",
            "contentParts": ["{\"a\":", "1}"], "externalRef": "x"});
        let said = read(&done).unwrap().unwrap();
        assert_eq!((said.class, said.content), (Class::Done, json!({"a": 1})));
        for (class, sent) in [("BUSY", false), ("NOT_SENT", false), ("UNKNOWN", true)] {
            let answer = json!({"class": format!("CONNECTOR_ANSWER_CLASS_{class}")});
            let fault = read(&answer).unwrap().err().unwrap();
            assert_eq!(matches!(fault, NotDone::Unknown(None)), sent, "{class}");
        }
        assert!(read(&json!({"class": "CONNECTOR_ANSWER_CLASS_UNSPECIFIED"})).is_none());
        assert!(read(&json!({})).is_none());
        let torn = json!({"class": "CONNECTOR_ANSWER_CLASS_DONE", "contentParts": ["{"]});
        assert!(read(&torn).is_none());
    }
}
