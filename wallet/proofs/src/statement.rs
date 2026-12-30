// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::marker::PhantomData;

use crate::key::{Header, Key, Keys};
use crate::kinds::{Common, Env, Kind, Paired, Single, Token};
use crate::members::{INSIDE, Members as _};
use crate::register::{RegisterEntry, StatementName, Usage};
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
/// copied, and neither can the answer of the register, so one question gives one checked statement.
pub struct Unused<T> {
    passed: Passed,
    /// The hash under which the register knows the statement.
    bytes: Hash,
    kind: PhantomData<T>,
}

/// Every check is passed, and the content is of the type `T`. It cannot be copied.
pub struct Checked<T> {
    common: Common,
    body: T,
    text: String,
    payload: Hash,
    key: Key,
}

/// A statement whose signature and common members are right. The rest is not read yet.
struct Passed {
    common: Common,
    rest: Object,
    text: String,
    payload: Hash,
    key: Key,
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

/// The three parts of the compact form. Reading them believes nothing.
struct Parts<'a> {
    header: Header,
    signed: &'a str,
    payload: Vec<u8>,
    signature: Vec<u8>,
}

impl<'a> Parts<'a> {
    fn read<T: Kind>(text: &'a str) -> Result<Self, Refusal> {
        if text.len() > T::MAX_BYTES {
            return Err(Refusal::Size);
        }
        Self::split(text).ok_or(Refusal::Form)
    }

    fn split(text: &'a str) -> Option<Self> {
        let (signed, signature) = text.rsplit_once('.')?;
        let (header, payload) = signed.split_once('.')?;
        let header = Header::read(&base64url::decode(header)?).ok()?;
        let signature = base64url::decode(signature)?;
        if signature.len() != header.alg.signature_bytes() {
            return None;
        }
        Some(Self {
            signed,
            payload: base64url::decode(payload)?,
            signature,
            header,
        })
    }

    /// The key that has signed, after the checks of type, key and signature.
    fn signer<'k, T: Kind>(&self, common: &Common, keys: &'k Keys) -> Result<&'k Key, Refusal> {
        let key = keys.find::<T>(&self.header, &common.iss)?;
        key.verify(self.signed.as_bytes(), &self.signature)?;
        Ok(key)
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
    /// `register` is asked last. In one step it must look for the name of the entry and put it
    /// down, and then turn the entry into the answer. A receiver whose register waits for a
    /// database uses [`Statement::verify`], [`Statement::entry`] and [`Statement::use_once`].
    ///
    /// # Errors
    /// The first check that was not passed.
    pub fn check<T: Single>(
        self,
        expected: &Expected<'_>,
        keys: &Keys,
        register: impl FnOnce(RegisterEntry<StatementName>) -> Usage<StatementName>,
    ) -> Result<Statement<Checked<T>>, Refusal> {
        let unused = self.verify::<T>(expected, keys)?;
        let usage = register(unused.entry());
        unused.use_once(usage)
    }

    /// Checks everything except the first use and the content of the type.
    ///
    /// # Errors
    /// The first check that was not passed.
    pub fn verify<T: Single>(
        self,
        expected: &Expected<'_>,
        keys: &Keys,
    ) -> Result<Statement<Unused<T>>, Refusal> {
        let bytes = Hash::of(self.as_str().as_bytes());
        let passed = self.pass::<T>(expected, keys)?;
        Ok(Statement::unused(passed, bytes))
    }

    /// Checks the token of a session. The same token comes with every request until it ends, so no
    /// register is asked. The receiver checks the pass beside it, whose `nonce` counts once.
    ///
    /// # Errors
    /// The first check that was not passed.
    pub fn check_token<T: Token>(
        self,
        expected: &Expected<'_>,
        keys: &Keys,
    ) -> Result<Statement<Checked<T>>, Refusal> {
        self.pass::<T>(expected, keys)?.finish()
    }

    /// Checks a statement that needs two signatures, except the first use and the content of the
    /// type. `second` is the statement with the same payload that the other person has signed.
    ///
    /// # Errors
    /// The first check that was not passed, in the first statement and then in the second:
    /// [`Refusal::Repeated`] if one key has signed both, [`Refusal::Content`] if they differ.
    pub fn verify_both<T: Paired>(
        self,
        second: &Self,
        expected: &Expected<'_>,
        keys: &Keys,
    ) -> Result<Statement<Unused<T>>, Refusal> {
        let passed = self.pass::<T>(expected, keys)?;
        second_key::<T>(&passed.common, passed.payload, &passed.key, second, keys)?;
        // The two texts differ by key and signature. What counts once is what both have signed.
        let bytes = passed.payload;
        Ok(Statement::unused(passed, bytes))
    }

    fn pass<T: Kind>(self, expected: &Expected<'_>, keys: &Keys) -> Result<Passed, Refusal> {
        let text = self.state.text;
        let parts = Parts::read::<T>(&text)?;
        let mut rest = Object::read(&parts.payload, T::MAX_BYTES)?;
        let common = Common::take(&mut rest, INSIDE).map_err(|_| Refusal::Form)?;
        if parts.header.typ.as_str() != T::TYP {
            return Err(Refusal::Type);
        }
        if common.iss.as_str() != expected.issuer {
            return Err(Refusal::Issuer);
        }
        let key = parts.signer::<T>(&common, keys)?.clone();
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
        if common.env != expected.env || key.env() != expected.env {
            return Err(Refusal::Environment);
        }
        let ahead = common.iat.since(expected.now).unwrap_or(0);
        if ahead > expected.tolerance.0 || expected.now >= common.exp {
            return Err(Refusal::Time);
        }
        let payload = Hash::of(&parts.payload);
        Ok(Passed {
            common,
            rest,
            text,
            payload,
            key,
        })
    }
}

impl Passed {
    /// Reads the content of the type.
    fn finish<T: Kind>(self) -> Result<Statement<Checked<T>>, Refusal> {
        let Self {
            common,
            mut rest,
            text,
            payload,
            key,
        } = self;
        let body = T::take(&mut rest, INSIDE)?;
        rest.finish()?;
        common.agrees_with(&body)?;
        Ok(Statement {
            state: Checked {
                common,
                body,
                text,
                payload,
                key,
            },
        })
    }
}

/// The key of a second signature over the same payload. Every rule for the first key holds.
fn second_key<'k, T: Kind>(
    common: &Common,
    payload: Hash,
    first: &Key,
    second: &Statement<Unchecked>,
    keys: &'k Keys,
) -> Result<&'k Key, Refusal> {
    let parts = Parts::read::<T>(second.as_str())?;
    if parts.header.typ.as_str() != T::TYP {
        return Err(Refusal::Type);
    }
    let key = parts.signer::<T>(common, keys)?;
    if *key.cell() != common.cell {
        return Err(Refusal::Cell);
    }
    if key.env() != common.env {
        return Err(Refusal::Environment);
    }
    if key.is_same(first) {
        return Err(Refusal::Repeated);
    }
    if Hash::of(&parts.payload) == payload {
        Ok(key)
    } else {
        Err(Refusal::Content)
    }
}

impl<T: Kind> Statement<Unused<T>> {
    const fn unused(passed: Passed, bytes: Hash) -> Self {
        Self {
            state: Unused {
                passed,
                bytes,
                kind: PhantomData,
            },
        }
    }

    /// The common members.
    #[must_use]
    pub const fn common(&self) -> &Common {
        &self.state.passed.common
    }

    fn name(&self) -> StatementName {
        StatementName {
            iss: self.common().iss.clone(),
            jti: self.common().jti.clone(),
        }
    }

    /// What the receiver enters into its register of used statements.
    pub fn entry(&self) -> RegisterEntry<StatementName> {
        RegisterEntry::new(self.name(), self.state.bytes, self.common().exp)
    }

    /// The last check. `usage` is what the register has said about [`Statement::entry`].
    ///
    /// # Errors
    /// [`Refusal::Repeated`] for the same bytes again, [`Refusal::Conflict`] for the same `jti`
    /// with other bytes, [`Refusal::Unsure`] without a clear answer or with that of another
    /// statement. Then [`Refusal::Content`] if a member is missing, unknown or wrong,
    /// [`Refusal::Scope`] for a stop order that this library does not understand, or
    /// [`Refusal::Time`] if it lives longer or shorter than its type may.
    pub fn use_once(self, usage: Usage<StatementName>) -> Result<Statement<Checked<T>>, Refusal> {
        usage.first(&self.name(), self.state.bytes)?;
        self.state.passed.finish()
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

    /// SHA-256 of the payload in its canonical form. It is the same whoever has signed.
    #[must_use]
    pub const fn payload_hash(&self) -> Hash {
        self.state.payload
    }

    /// Checks a second signature: a statement with the same payload and another key, which may
    /// use another method. It returns the second key. Every rule for the first key holds.
    ///
    /// # Errors
    /// The first check that was not passed; [`Refusal::Repeated`] if it is the first key again,
    /// also under another name, [`Refusal::Content`] if the payload is not the same.
    pub fn also_signed<'k>(
        &self,
        second: &Statement<Unchecked>,
        keys: &'k Keys,
    ) -> Result<&'k Key, Refusal> {
        let Checked {
            common,
            payload,
            key,
            ..
        } = &self.state;
        second_key::<T>(common, *payload, key, second, keys)
    }
}

/// Prints no content, because a statement can hold something of a person.
impl<S> fmt::Debug for Statement<S> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Statement(..)")
    }
}
