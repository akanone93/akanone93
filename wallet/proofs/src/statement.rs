// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use alloc::string::String;
use core::fmt;
use core::marker::PhantomData;

use crate::key::{Header, Key, Keys};
use crate::kinds::{Common, Env, Kind};
use crate::members::Members as _;
use crate::words::{CellId, Hash};
use crate::{Instant, Object, Refusal, base64url};

/// A statement in one of three states: [`Unchecked`], [`Unused`] and [`Checked`]. It goes only
/// forward, and only through the checks of this file.
#[derive(Clone)]
#[must_use]
pub struct Statement<S> {
    state: S,
}

/// Text from outside. Nothing in it can be read or believed.
#[derive(Clone)]
pub struct Unchecked {
    text: String,
}

/// Every check is passed except the last one: whether the statement was used before. It cannot be
/// copied, so one answer of the register gives one checked statement.
pub struct Unused<T> {
    common: Common,
    rest: Object,
    text: String,
    kind: PhantomData<T>,
}

/// Every check is passed, and the content is of the type `T`. It cannot be copied.
pub struct Checked<T> {
    common: Common,
    body: T,
    text: String,
}

/// What the receiver expects. It comes from the receiver's own configuration and clock, never
/// from the message that brought the statement.
#[derive(Clone, Copy)]
pub struct Expected<'a> {
    /// Identity of the part that must have signed.
    pub issuer: &'a str,
    /// Identity of the receiver.
    pub audience: &'a str,
    /// Cell of the receiver.
    pub cell: &'a CellId,
    /// Environment of the receiver.
    pub env: Env,
    /// The present time.
    pub now: Instant,
    /// How far in the future a statement may be dated. The end of a statement has no tolerance.
    pub tolerance: Tolerance,
}

/// How far the clock of an issuer may be ahead of the receiver's. By default not at all.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Tolerance(u64);

impl Tolerance {
    /// So many milliseconds, at most 5 s: more than any allowed difference between two clocks.
    ///
    /// # Errors
    /// [`Refusal::Time`] above that.
    pub const fn from_millis(millis: u64) -> Result<Self, Refusal> {
        if millis > 5000 {
            Err(Refusal::Time)
        } else {
            Ok(Self(millis))
        }
    }
}

/// The answer of the receiver's register of used statements.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Usage {
    /// It was not in the register and is entered now.
    First,
    /// It was in the register.
    Repeated,
    /// The register did not answer. The statement is refused.
    Unknown,
}

/// The three parts of the compact form. Reading them believes nothing.
struct Parts<'a> {
    header: Header,
    signed: &'a str,
    payload: &'a str,
    signature: [u8; 64],
}

impl<'a> Parts<'a> {
    fn read(text: &'a str) -> Option<Self> {
        let (signed, signature) = text.rsplit_once('.')?;
        let (header, payload) = signed.split_once('.')?;
        let header = Header::read(&base64url::decode(header)?).ok()?;
        let signature = base64url::decode(signature)?.try_into().ok()?;
        Some(Self {
            header,
            signed,
            payload,
            signature,
        })
    }
}

impl Statement<Unchecked> {
    /// Takes a text as it came. Nothing is checked yet.
    pub const fn received(text: String) -> Self {
        Self {
            state: Unchecked { text },
        }
    }

    /// The text, to be sent on or stored.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.state.text
    }

    /// Checks everything and stops at the first fault: size, form, type, key, signature,
    /// audience, cell, environment, times, first use, content.
    ///
    /// `register` is asked last. It must enter `iss` and `jti` of the statement until `exp` and
    /// say whether they were there. A receiver whose register waits for a database uses
    /// [`Statement::verify`] and then [`Statement::use_once`].
    ///
    /// # Errors
    /// The first check that was not passed.
    pub fn check<T: Kind>(
        self,
        expected: &Expected<'_>,
        keys: &Keys,
        register: impl FnOnce(&Common) -> Usage,
    ) -> Result<Statement<Checked<T>>, Refusal> {
        let unused = self.verify::<T>(expected, keys)?;
        let usage = register(unused.common());
        unused.use_once(usage)
    }

    /// Checks everything except the first use and the content of the type.
    ///
    /// # Errors
    /// The first check that was not passed.
    pub fn verify<T: Kind>(
        self,
        expected: &Expected<'_>,
        keys: &Keys,
    ) -> Result<Statement<Unused<T>>, Refusal> {
        let text = self.state.text;
        if text.len() > T::MAX_BYTES {
            return Err(Refusal::Size);
        }
        let parts = Parts::read(&text).ok_or(Refusal::Form)?;
        let payload = base64url::decode(parts.payload).ok_or(Refusal::Form)?;
        let mut rest = Object::read(&payload, T::MAX_BYTES)?;
        let common = Common::take(&mut rest).map_err(|_| Refusal::Form)?;
        if parts.header.typ.as_str() != T::TYP {
            return Err(Refusal::Type);
        }
        if common.iss.as_str() != expected.issuer {
            return Err(Refusal::Issuer);
        }
        let key = keys.find::<T>(&parts.header, &common.iss)?;
        key.verify(parts.signed.as_bytes(), &parts.signature)?;
        if !common
            .aud
            .iter()
            .any(|part| part.as_str() == expected.audience)
        {
            return Err(Refusal::Audience);
        }
        if common.cell != *expected.cell || key.cell() != expected.cell {
            return Err(Refusal::Cell);
        }
        if common.env != expected.env {
            return Err(Refusal::Environment);
        }
        let ahead = common.iat.since(expected.now).unwrap_or(0);
        if ahead > expected.tolerance.0 || expected.now >= common.exp {
            return Err(Refusal::Time);
        }
        Ok(Statement {
            state: Unused {
                common,
                rest,
                text,
                kind: PhantomData,
            },
        })
    }
}

impl<T: Kind> Statement<Unused<T>> {
    /// The common members: `iss`, `jti` and `exp` for the register of used statements.
    #[must_use]
    pub const fn common(&self) -> &Common {
        &self.state.common
    }

    /// The last check. `usage` is what the register said when `iss` and `jti` were entered.
    ///
    /// # Errors
    /// [`Refusal::Repeated`], [`Refusal::Unsure`], [`Refusal::Content`] if a member is missing,
    /// unknown or wrong, or [`Refusal::Time`] if it lives longer or shorter than its type may.
    pub fn use_once(self, usage: Usage) -> Result<Statement<Checked<T>>, Refusal> {
        let Unused {
            common,
            mut rest,
            text,
            kind: _,
        } = self.state;
        match usage {
            Usage::First => {}
            Usage::Repeated => return Err(Refusal::Repeated),
            Usage::Unknown => return Err(Refusal::Unsure),
        }
        let body = T::take(&mut rest)?;
        rest.finish()?;
        common.agrees_with(&body)?;
        Ok(Statement {
            state: Checked { common, body, text },
        })
    }
}

impl<T: Kind> Statement<Checked<T>> {
    /// The common members.
    #[must_use]
    pub const fn common(&self) -> &Common {
        &self.state.common
    }

    /// The content of the type.
    #[must_use]
    pub const fn body(&self) -> &T {
        &self.state.body
    }

    /// The complete statement, to be sent on or stored.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.state.text
    }

    /// SHA-256 of the complete statement, by which another statement names it.
    #[must_use]
    pub fn hash(&self) -> Hash {
        Hash::of(self.state.text.as_bytes())
    }

    /// Checks a second signature: a statement with the same payload and another key, which may
    /// use another method. It returns the second key. Every rule for the first key holds.
    ///
    /// # Errors
    /// The first check that was not passed; [`Refusal::Content`] if the payload is not the same,
    /// [`Refusal::Repeated`] if it is the first key again.
    pub fn also_signed<'k>(
        &self,
        second: &Statement<Unchecked>,
        keys: &'k Keys,
    ) -> Result<&'k Key, Refusal> {
        if second.as_str().len() > T::MAX_BYTES {
            return Err(Refusal::Size);
        }
        let own = Parts::read(self.as_str()).ok_or(Refusal::Form)?;
        let other = Parts::read(second.as_str()).ok_or(Refusal::Form)?;
        if other.header.typ.as_str() != T::TYP {
            return Err(Refusal::Type);
        }
        let key = keys.find::<T>(&other.header, &self.common().iss)?;
        key.verify(other.signed.as_bytes(), &other.signature)?;
        if *key.cell() != self.common().cell {
            return Err(Refusal::Cell);
        }
        if own.header.kid == other.header.kid {
            return Err(Refusal::Repeated);
        }
        if own.payload == other.payload {
            Ok(key)
        } else {
            Err(Refusal::Content)
        }
    }
}

/// Prints no content, because a statement can hold something of a person.
impl<S> fmt::Debug for Statement<S> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Statement(..)")
    }
}
