// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The types of statements: one for each `typ` of the contract, with members and length of life.

pub(crate) mod connector;
pub(crate) mod exit;
pub(crate) mod person;
pub(crate) mod staff_keys;
pub(crate) mod stop;
pub(crate) mod watch;

use alloc::vec::Vec;

use crate::members::Members;
use crate::words::{CellId, Text, Word};
use crate::{Instant, Refusal};

/// A day in milliseconds.
pub(crate) const DAY: u64 = 86_400_000;

/// One type of statement. Only this library has types; another crate cannot add one, and cannot
/// read a content of one out of a payload.
///
/// Anybody can write a content of a type by hand, for example to make a statement of it. It
/// proves nothing. A function that acts on the word of another part asks for
/// `Statement<Checked<T>>` and never for `T`.
pub trait Kind: Members {
    /// The text in `typ`. It keeps a statement of one purpose from passing for another.
    const TYP: &'static str;
    /// The longest accepted statement, in bytes of its compact form.
    const MAX_BYTES: usize = 8 * 1024;
    /// The most milliseconds from `iat` to `exp`. Where the contract names no limit, it is the
    /// time after which the key of this type is exchanged: no statement outlives its key.
    const LONGEST: u64 = 90 * DAY;

    /// Milliseconds from `iat` to `exp`, where the contract names them. A statement that lives
    /// shorter or longer is refused.
    fn life(&self) -> Option<u64> {
        None
    }

    /// Whether the members fit each other and the common ones, beyond the type of each.
    #[doc(hidden)]
    fn fits(&self, _common: &Common) -> bool {
        true
    }
}

/// A type whose statements count once. Every use asks the register of the receiver.
pub trait Single: Kind {}

/// A type whose statement is shown with every request until it ends: the token of a session. What
/// counts once there is the `nonce` of the pass beside it, which the receiver checks itself.
pub trait Token: Kind {}

/// A type that counts only with two signatures by two keys over the same payload.
pub trait Paired: Kind {}

codes! {
    /// The environment of a cell.
    pub enum Env {
        /// Without real money.
        Test = "test",
        /// With real money.
        Live = "live",
    }
}

members! {
    /// The members that every statement has.
    pub struct Common {
        /// Identity of the part that signs.
        "iss" iss: Text,
        /// Identities of the parts that may use the statement.
        "aud" aud: Vec<Text>,
        /// The cell.
        "cell" cell: CellId,
        /// The environment.
        "env" env: Env,
        /// When it was made.
        "iat" iat: Instant,
        /// From when on it is refused.
        "exp" exp: Instant,
        /// ID of the statement, never used twice by one issuer.
        "jti" jti: Text,
    }
}

impl Common {
    /// The rules between the common members and the content. Maker and receiver both ask here.
    pub(crate) fn agrees_with<T: Kind>(&self, body: &T) -> Result<(), Refusal> {
        let life = self
            .exp
            .since(self.iat)
            .filter(|life| *life > 0)
            .ok_or(Refusal::Time)?;
        if body.life().is_some_and(|named| named != life) || life > T::LONGEST {
            return Err(Refusal::Time);
        }
        if body.fits(self) {
            Ok(())
        } else {
            Err(Refusal::Content)
        }
    }

    /// Whether `jti` is an ID of the type `W`.
    pub(crate) fn is_named_by<W: Word>(&self) -> bool {
        W::read(self.jti.as_str()).is_ok()
    }
}
