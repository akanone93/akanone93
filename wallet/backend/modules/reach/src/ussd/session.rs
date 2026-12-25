// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Speed, breaks and repeats (`RCH-054` to `RCH-058`): what a page of a running session may
//! do. The platform keeps the state; these are the rules it follows.

use core::fmt;

use kit_db::{IdempotencyKey, RowId};
use kit_ids::PartyId;
use proofs::Hash;

/// From so much before the end of its token, a page says how to go on.
pub const NEAR_LIMIT_MS: u64 = 30_000;

/// The times of a session, inside their bounds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// All three in milliseconds.
    session: u64,
    page: u64,
    resume_within: u64,
}

fn millis(seconds: u32) -> u64 {
    u64::from(seconds).saturating_mul(1000)
}

impl Times {
    /// From `reach.ussdSessionLimit`, `reach.ussdPageTime` and `reach.ussdResume`, all in
    /// seconds, and the limit of the operator. `None` for a value outside its bounds.
    #[must_use]
    pub fn new(session: u32, page: u32, resume: u32, operator: u32) -> Option<Self> {
        let inside = (30..=180).contains(&session)
            && (1..=5).contains(&page)
            && (60..=900).contains(&resume)
            && operator > 0;
        inside.then(|| Self {
            // Never longer than the session of the operator.
            session: millis(session.min(operator)),
            page: millis(page),
            resume_within: millis(resume),
        })
    }

    /// Whether the token has ended, this long after its start.
    #[must_use]
    pub const fn over(&self, elapsed_ms: u64) -> bool {
        elapsed_ms >= self.session
    }

    /// Whether the page must say how to continue (`RCH-055`).
    #[must_use]
    pub const fn near_limit(&self, elapsed_ms: u64) -> bool {
        self.session.saturating_sub(elapsed_ms) <= NEAR_LIMIT_MS
    }
}

/// What a page shows after a call.
#[derive(Debug, PartialEq, Eq)]
pub enum Answered<T> {
    /// The outcome, in time.
    Page(T),
    /// The session ends and says that the result follows by SMS.
    EndResultBySms,
}

/// The page after a call that took this long; `None` is an outcome that is not known.
#[must_use]
pub fn answered<T>(outcome: Option<T>, took_ms: u64, times: &Times) -> Answered<T> {
    match outcome {
        Some(outcome) if took_ms < times.page => Answered::Page(outcome),
        _ => Answered::EndResultBySms,
    }
}

/// The idempotency key of the call that the input of one step makes (`RCH-058`): an input that
/// arrives twice makes the same key.
#[must_use]
pub fn step_key(session: &str, step: u32) -> IdempotencyKey {
    // The length in front keeps session and step apart.
    let length = u64::try_from(session.len()).unwrap_or(u64::MAX);
    let mut input = b"wallet.ussd.step".to_vec();
    input.extend_from_slice(&length.to_be_bytes());
    input.extend_from_slice(session.as_bytes());
    input.extend_from_slice(&step.to_be_bytes());
    let digest = Hash::of(&input);
    let mut bytes = [0_u8; 16];
    for (place, (to, from)) in bytes.iter_mut().zip(digest.as_bytes()).enumerate() {
        // A UUID of version 8, made by its own rule.
        *to = match place {
            6 => (from & 0x0f) | 0x80,
            8 => (from & 0x3f) | 0x80,
            _ => *from,
        };
    }
    IdempotencyKey::of_row(RowId::new(bytes))
}

/// What the platform still has of an interrupted session. It holds what a person typed, so
/// it cannot be printed.
#[derive(Clone)]
pub struct Interrupted {
    /// Who was in it.
    pub person: PartyId,
    /// When it broke, in milliseconds.
    pub at_ms: u64,
    /// The inputs before the PIN; never a PIN.
    pub typed: Vec<String>,
    /// The first of them that was typed on a private page.
    pub private_from: Option<usize>,
    /// What the PIN was given for, noted before the call that carries the envelope.
    pub confirmed: Option<String>,
}

impl fmt::Debug for Interrupted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Interrupted({} inputs)", self.typed.len())
    }
}

/// Who comes back, as the cell says.
#[derive(Clone, Copy, Debug)]
pub struct Return {
    /// The person of the number now.
    pub person: PartyId,
    /// The time now, in milliseconds.
    pub now_ms: u64,
    /// Whether the SIM or the owner of the number has changed, or nobody can say that it has
    /// not.
    pub line_changed: bool,
}

/// What the menu offers to a number that comes back.
#[derive(PartialEq, Eq)]
pub enum Resume {
    /// The start menu.
    Anew,
    /// An offer to go on before the PIN. There is no quote: a fresh one is made.
    Continue {
        /// The inputs to start from.
        typed: Vec<String>,
    },
    /// The result of what the PIN was given for. No PIN is asked for it again.
    Result {
        /// What it was.
        of: String,
    },
}

impl fmt::Debug for Resume {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Anew => "Anew",
            Self::Continue { .. } => "Continue",
            Self::Result { .. } => "Result",
        })
    }
}

/// Decides on an interrupted session (`RCH-056`, `RCH-057`).
#[must_use]
pub fn resume(kept: Interrupted, back: &Return, times: &Times) -> Resume {
    let late = back.now_ms.saturating_sub(kept.at_ms) > times.resume_within;
    if late || back.line_changed || back.person != kept.person {
        return Resume::Anew;
    }
    if let Some(of) = kept.confirmed {
        return Resume::Result { of };
    }
    let mut typed = kept.typed;
    if let Some(from) = kept.private_from {
        typed.truncate(from);
    }
    if typed.is_empty() {
        Resume::Anew
    } else {
        Resume::Continue { typed }
    }
}
