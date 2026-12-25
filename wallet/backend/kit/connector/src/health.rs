// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! `CheckHealth` (§8.1).

use crate::{ANSWER_BYTES, Call, Gate, Message, Program, Sent, strict};

/// What `CheckHealth` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Health {
    /// `ok`, `limited` or `down`.
    pub state: &'static str,
    /// Version of the program.
    pub version: &'static str,
    /// Its build.
    pub build_id: &'static str,
    /// The configuration in use.
    pub config_version: Option<String>,
    /// When the external system was asked.
    pub external_checked_at_ms: Option<u64>,
}

impl Program {
    /// `CheckHealth`; with `deep` the external system is asked by an exchange that creates
    /// nothing.
    pub fn health(&self, deep: bool, now_ms: u64, gate: &mut dyn Gate) -> Health {
        let mut health = Health {
            state: if self.configs.is_empty() {
                "limited"
            } else {
                "ok"
            },
            version: self.manifest.version,
            build_id: self.manifest.build_id,
            config_version: self.configs.last().cloned(),
            external_checked_at_ms: None,
        };
        if deep {
            let call = Call {
                operation: "CheckHealth",
                request_key: "",
                statements: None,
                now_ms,
                deadline_ms: now_ms.saturating_add(5_000),
            };
            let mut message = Message::default();
            message.body.insert("op".to_owned(), "CheckHealth".into());
            let answered = match gate.exchange(&call, &message) {
                Sent::Answered { status: 200, body } => strict(&body, ANSWER_BYTES),
                _ => None,
            };
            let state = answered.as_ref().and_then(|a| a.get("state")?.as_str());
            health.state = match state {
                Some("ok") => health.state,
                Some("limited") => "limited",
                _ => "down",
            };
            health.external_checked_at_ms = Some(now_ms);
        }
        health
    }
}
