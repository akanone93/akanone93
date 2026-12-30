// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The door of the checking side: TLS 1.3 with certificates of both sides, one name of a part for
//! each certificate, `POST` with JSON only, and one table that says which part may call what.

mod boundary;
mod client;
pub mod json;
mod server;
mod settings;
mod tls;

#[cfg(feature = "crash")]
pub use boundary::Watch;
pub use boundary::{Boundaries, Moment};
pub use client::{post, post_at};
pub use server::{Door, Limits, serve, stop_signal};
pub use settings::{Settings, private};
pub use tls::Files;

use json::Value;

/// A refusal as it is answered: a status, the word of the protocol and our code. Never content.
#[derive(Debug, Clone)]
pub struct Fault {
    /// The status of HTTP.
    pub status: u16,
    /// The word of the Connect protocol.
    pub kind: &'static str,
    /// Our code and reason.
    pub code: String,
    /// What the caller needs beside the code, as numbers or instants.
    pub extra: Vec<(&'static str, Value)>,
}

impl Fault {
    /// A refusal.
    #[must_use]
    pub fn new(status: u16, kind: &'static str, code: impl Into<String>) -> Self {
        Self {
            status,
            kind,
            code: code.into(),
            extra: Vec::new(),
        }
    }

    /// What cannot be read.
    #[must_use]
    pub fn invalid() -> Self {
        Self::new(400, "invalid_argument", "WLT-0001")
    }

    /// Who may not.
    #[must_use]
    pub fn not_allowed() -> Self {
        Self::new(403, "permission_denied", "WLT-0005")
    }

    /// What is not there.
    #[must_use]
    pub fn unknown() -> Self {
        Self::new(404, "unimplemented", "WLT-0001")
    }

    /// What cannot be done now.
    #[must_use]
    pub fn unavailable() -> Self {
        Self::new(503, "unavailable", "WLT-0002")
    }
}
