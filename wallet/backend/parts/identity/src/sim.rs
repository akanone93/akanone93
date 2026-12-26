// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `sim_status` (`IDN-023`): `GetSimStatus` through `connector.CallDirect`. Whatever is not a
//! complete and clear answer is no answer, and "not known" is never read as "not changed".

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use aws_lc_rs::hmac;
use identity::Sim;
use kit_contract::{PersonalText, UuidText, Value, Wire as _};
use kit_ids::{Instant, Random};
use kit_program::ask::intention;
use kit_program::part::hex;
use serde_json::{Value as Json, json};

/// The number is opened here: to ask the operator over the sealed channel.
struct SentToConnector;

impl kit_class::Purpose for SentToConnector {
    fn name(&self) -> &'static str {
        "identity.connectors"
    }
}

fn written(bytes: &[u8]) -> Option<String> {
    let mut text = String::new();
    for byte in bytes {
        write!(text, "{byte:02x}").ok()?;
    }
    Some(text)
}

/// What a check needs besides the address: the connector and the key of the cell with which
/// the hash of a content is made.
#[derive(Clone)]
pub(crate) struct SimCheck {
    connector: String,
    key: hmac::Key,
    random: Arc<dyn Random>,
}

impl SimCheck {
    /// With the key in the file `connector-content`, 64 hex digits.
    pub(crate) fn load(folder: &Path, connector: &str, random: Arc<dyn Random>) -> Option<Self> {
        let text = std::fs::read_to_string(folder.join("connector-content")).ok()?;
        let key = hex(text.strip_suffix('\n').unwrap_or(&text))?;
        (key.len() == 32).then(|| Self {
            connector: connector.to_owned(),
            key: hmac::Key::new(hmac::HMAC_SHA256, &key),
            random,
        })
    }

    /// The body and the key of one check. Each check has its own key: an answer of an earlier
    /// one says nothing about the SIM now.
    pub(crate) fn request(&self, phone: &PersonalText) -> Option<(Vec<u8>, UuidText)> {
        let number = phone.reveal_for(&SentToConnector);
        let content = json!({ "phone": number }).to_string();
        let tag = hmac::sign(&self.key, content.as_bytes());
        let mut once = [0; 32];
        self.random.fill(&mut once);
        let key = intention(&[&written(&once)?])?;
        let body = json!({
            "connectorId": self.connector,
            "operation": "GetSimStatus",
            "requestKey": key.as_str(),
            "contentHash": written(tag.as_ref())?,
            "purpose": "sim_check",
            "contentParts": [content],
        });
        Some((body.to_string().into_bytes(), key))
    }
}

/// A member that is there and cannot be read.
struct Unreadable;

/// The instant of a member, if it has one.
fn instant(content: &Json, name: &str) -> Result<Option<Instant>, Unreadable> {
    match content.get(name) {
        None | Some(Json::Null) => Ok(None),
        Some(value) => {
            let text = value.as_str().ok_or(Unreadable)?.to_owned();
            let read = Instant::accept(Value::String(text));
            read.map(Some).map_err(|_| Unreadable)
        }
    }
}

/// What the body of an answer of `CallDirect` says about the SIM.
pub(crate) fn read(answer: &[u8], now: Instant) -> Option<Sim> {
    let answer: Json = serde_json::from_slice(answer).ok()?;
    if answer.get("class")?.as_str()? != "CONNECTOR_ANSWER_CLASS_DONE" {
        return None;
    }
    let parts = answer.get("contentParts")?.as_array()?;
    let text = parts.iter().map(Json::as_str).collect::<Option<String>>()?;
    let content: Json = serde_json::from_str(&text).ok()?;
    match content.get("state")?.as_str()? {
        // A number that is not in use can take no code.
        "inactive" => {
            return Some(Sim {
                changed_at: Some(now),
            });
        }
        "active" => {}
        _ => return None,
    }
    let card = instant(&content, "sim_changed_at").ok()?;
    let moved = instant(&content, "number_moved_at").ok()?;
    let dated = card.max(moved);
    let changed_at = match content.get("changed_within") {
        None | Some(Json::Null) => Some(dated?),
        Some(band) => match band.as_str()? {
            // Older than the longest window that can be set.
            "longer" => dated,
            // The band does not say when inside it, so it counts as just now.
            "1_day" | "3_days" | "7_days" | "30_days" => Some(now),
            _ => return None,
        },
    };
    Some(Sim { changed_at })
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_900_000_000_000;

    #[expect(clippy::option_option, reason = "no answer and no change differ")]
    fn told(content: &str) -> Option<Option<i64>> {
        let answer = json!({
            "class": "CONNECTOR_ANSWER_CLASS_DONE",
            "contentParts": [content],
        });
        let now = Instant::from_unix_millis(NOW).unwrap();
        let sim = read(answer.to_string().as_bytes(), now)?;
        Some(sim.changed_at.map(Instant::unix_millis))
    }

    // Verifies: IDN-023.
    // Example: IDN-023/a.
    #[test]
    fn only_a_clear_answer_says_that_a_sim_has_not_changed() {
        assert_eq!(
            told(r#"{"state":"active","changed_within":"longer"}"#),
            Some(None)
        );
        for band in ["1_day", "3_days", "7_days", "30_days"] {
            let content = format!(r#"{{"state":"active","changed_within":"{band}"}}"#);
            assert_eq!(told(&content), Some(Some(NOW)), "{band}");
        }
        assert_eq!(told(r#"{"state":"inactive"}"#), Some(Some(NOW)));
        let dated = r#"{"state":"active","sim_changed_at":"2001-01-01T00:00:00.000Z",
            "number_moved_at":"2030-03-16T00:00:00.000Z"}"#;
        assert!(told(dated).unwrap().unwrap() > 1_800_000_000_000);
        for unclear in [
            r#"{"state":"not_known","changed_within":"longer"}"#,
            r#"{"state":"active"}"#,
            r#"{"changed_within":"longer"}"#,
            r#"{"state":"active","changed_within":"a while"}"#,
            r#"{"state":"active","sim_changed_at":"yesterday","changed_within":"longer"}"#,
            "",
        ] {
            assert_eq!(told(unclear), None, "{unclear}");
        }
        let now = Instant::from_unix_millis(NOW).unwrap();
        let accepted = br#"{"class":"CONNECTOR_ANSWER_CLASS_ACCEPTED","contentParts":[]}"#;
        assert!(read(accepted, now).is_none());
    }
}
