// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a receiver asks its register of used things, and the answer.
//!
//! The library has no storage, so it cannot know whether a receiver has asked. It makes sure of
//! the rest: an answer comes only from the entry of one statement or confirmation, counts only for
//! that one, and cannot be copied to be given twice.

use crate::words::{Hash, Text};
use crate::{Instant, Refusal};

/// The name of a statement: who has made it, and its `jti`.
#[derive(Clone, PartialEq, Eq)]
pub struct StatementName {
    /// Identity of the part that has signed.
    pub iss: Text,
    /// ID of the statement, never used twice by one issuer.
    pub jti: Text,
}

/// What the receiver enters into its register. It is used up by the answer.
///
/// The register keeps `name` and `hash` until `until`, and enters them in one step with the
/// question whether the name was there.
#[must_use]
pub struct RegisterEntry<N> {
    name: N,
    hash: Hash,
    until: Instant,
}

/// The answer of the register about one [`RegisterEntry`]. It cannot be copied, and it is refused for any
/// other statement or confirmation.
#[must_use]
pub struct Usage<N> {
    entry: RegisterEntry<N>,
    answer: Answer,
}

/// What the register has said.
enum Answer {
    First,
    Found(Hash),
    Unknown,
}

impl<N> RegisterEntry<N> {
    pub(crate) const fn new(name: N, hash: Hash, until: Instant) -> Self {
        Self { name, hash, until }
    }

    /// The name, which counts once.
    #[must_use]
    pub const fn name(&self) -> &N {
        &self.name
    }

    /// The hash of the bytes that came under this name.
    #[must_use]
    pub const fn hash(&self) -> Hash {
        self.hash
    }

    /// Until when the register must keep the entry; afterwards the thing is refused anyway.
    #[must_use]
    pub const fn until(&self) -> Instant {
        self.until
    }

    /// The name was not in the register and is entered now.
    pub fn entered(self) -> Usage<N> {
        self.answered(Answer::First)
    }

    /// The name was in the register, with this hash.
    pub fn found(self, hash: Hash) -> Usage<N> {
        self.answered(Answer::Found(hash))
    }

    /// The register did not answer, or not clearly.
    pub fn unanswered(self) -> Usage<N> {
        self.answered(Answer::Unknown)
    }

    const fn answered(self, answer: Answer) -> Usage<N> {
        Usage {
            entry: self,
            answer,
        }
    }
}

impl<N: PartialEq> Usage<N> {
    /// Passes only a first use of exactly this name and these bytes.
    pub(crate) fn first(self, name: &N, hash: Hash) -> Result<(), Refusal> {
        if self.entry.name != *name || self.entry.hash != hash {
            return Err(Refusal::Unsure);
        }
        match self.answer {
            Answer::First => Ok(()),
            Answer::Found(before) if before == hash => Err(Refusal::Repeated),
            Answer::Found(_) => Err(Refusal::Conflict),
            Answer::Unknown => Err(Refusal::Unsure),
        }
    }
}
