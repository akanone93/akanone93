// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form of the proofs in the chain of the registers, and writing one.

use proofs::{
    Currency, Date, Destination, Exit, Hash, Instant, Label, Language, MandateId, Money, Name,
    Owner, PartyId, Schedule, StaffId, Text, Word as _,
};
use tokio_postgres::GenericClient;

use super::{Fault, run};
use crate::request::{Confirmation, ConfirmationMethod, StaffSignature};

/// A value as the chain holds it: every part with its length, one after another.
pub(crate) trait Field: Sized {
    fn put(&self, into: &mut Vec<u8>);
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault>;
}

/// The proof of one entry.
pub(crate) fn pack(value: &impl Field) -> Vec<u8> {
    let mut into = Vec::new();
    value.put(&mut into);
    into
}

/// A proof read again.
pub(crate) fn unpack<T: Field>(proof: &[u8]) -> Result<T, Fault> {
    T::take(&mut Unpack(proof))
}

pub(crate) fn put_bytes(into: &mut Vec<u8>, value: &[u8]) {
    let length = u32::try_from(value.len()).unwrap_or(u32::MAX);
    into.extend_from_slice(&length.to_be_bytes());
    into.extend_from_slice(value);
}

/// Reads the fields in the order in which they were put.
pub(crate) struct Unpack<'a>(&'a [u8]);

impl<'a> Unpack<'a> {
    fn bytes(&mut self) -> Result<&'a [u8], Fault> {
        let (length, rest) = self.0.split_first_chunk::<4>().ok_or(Fault)?;
        let length = usize::try_from(u32::from_be_bytes(*length)).map_err(|_| Fault)?;
        let (value, rest) = rest.split_at_checked(length).ok_or(Fault)?;
        self.0 = rest;
        Ok(value)
    }
}

impl Field for Vec<u8> {
    fn put(&self, into: &mut Vec<u8>) {
        put_bytes(into, self);
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Ok(from.bytes()?.to_vec())
    }
}

impl<const N: usize> Field for [u8; N] {
    fn put(&self, into: &mut Vec<u8>) {
        put_bytes(into, self);
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Self::try_from(from.bytes()?).map_err(|_| Fault)
    }
}

impl Field for u64 {
    fn put(&self, into: &mut Vec<u8>) {
        put_bytes(into, &self.to_be_bytes());
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Ok(Self::from_be_bytes(Field::take(from)?))
    }
}

impl Field for bool {
    fn put(&self, into: &mut Vec<u8>) {
        u64::from(*self).put(into);
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Ok(u64::take(from)? != 0)
    }
}

impl Field for String {
    fn put(&self, into: &mut Vec<u8>) {
        put_bytes(into, self.as_bytes());
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Self::from_utf8(Field::take(from)?).map_err(|_| Fault)
    }
}

impl Field for Instant {
    fn put(&self, into: &mut Vec<u8>) {
        self.as_millis().put(into);
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Self::from_millis(u64::take(from)?).map_err(|_| Fault)
    }
}

impl Field for Hash {
    fn put(&self, into: &mut Vec<u8>) {
        put_bytes(into, self.as_bytes());
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Ok(Self::from(<[u8; 32]>::take(from)?))
    }
}

impl Field for Money {
    fn put(&self, into: &mut Vec<u8>) {
        self.minor_units().put(into);
        self.currency().write().put(into);
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        let minor = u64::take(from)?;
        Self::new(minor, Currency::take(from)?).map_err(|_| Fault)
    }
}

/// Nothing and an empty value are told apart.
impl<T: Field> Field for Option<T> {
    fn put(&self, into: &mut Vec<u8>) {
        self.is_some().put(into);
        if let Some(value) = self {
            value.put(into);
        }
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        bool::take(from)?.then(|| T::take(from)).transpose()
    }
}

impl<T: Field> Field for Vec<T> {
    fn put(&self, into: &mut Vec<u8>) {
        u64::try_from(self.len()).unwrap_or(u64::MAX).put(into);
        for one in self {
            one.put(into);
        }
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        (0..u64::take(from)?).map(|_| T::take(from)).collect()
    }
}

impl<A: Field, B: Field> Field for (A, B) {
    fn put(&self, into: &mut Vec<u8>) {
        self.0.put(into);
        self.1.put(into);
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Ok((A::take(from)?, B::take(from)?))
    }
}

impl<A: Field, B: Field, C: Field> Field for (A, B, C) {
    fn put(&self, into: &mut Vec<u8>) {
        self.0.put(into);
        self.1.put(into);
        self.2.put(into);
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        Ok((A::take(from)?, B::take(from)?, C::take(from)?))
    }
}

/// What writes itself as one word is kept in that form.
macro_rules! words {
    ($($word:ty),+) => {$(
        impl Field for $word {
            fn put(&self, into: &mut Vec<u8>) {
                self.write().put(into);
            }
            fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
                Self::read(&String::take(from)?).map_err(|_| Fault)
            }
        }
    )+};
}

words!(
    Currency,
    Date,
    Destination,
    Exit,
    Label,
    Language,
    MandateId,
    Name,
    Owner,
    PartyId
);
words!(Schedule, StaffId, Text);

/// A record is its fields in the order named here. A field left out is not kept.
macro_rules! record {
    ($record:ident { $($field:ident),+ } $(without $left:ident)?) => {
        impl crate::store::journal::Field for $record {
            fn put(&self, into: &mut Vec<u8>) {
                $(crate::store::journal::Field::put(&self.$field, into);)+
            }
            fn take(
                from: &mut crate::store::journal::Unpack<'_>,
            ) -> Result<Self, crate::store::Fault> {
                Ok(Self {
                    $($field: crate::store::journal::Field::take(from)?,)+
                    $($left: None,)?
                })
            }
        }
    };
}
pub(crate) use record;

record!(StaffSignature {
    content,
    nonce,
    credential,
    authenticator_data,
    client_data_json,
    signature
});

impl Field for ConfirmationMethod {
    fn put(&self, into: &mut Vec<u8>) {
        (*self == Self::Pin).put(into);
    }
    fn take(from: &mut Unpack<'_>) -> Result<Self, Fault> {
        let by_pin = bool::take(from)?;
        Ok(if by_pin { Self::Pin } else { Self::Signature })
    }
}

record!(Confirmation { method, content, shown, challenge, signature, key, device, pin_proof } without to_name);

/// Adds one entry at the end of the chain. The caller holds the head.
pub(crate) async fn note<C: GenericClient>(
    client: &C,
    register: &str,
    name: &str,
    proof: &impl Field,
) -> Result<(), Fault> {
    let query = "SELECT guard.note($1, $2, $3)";
    run(client, query, &[&register, &name, &pack(proof)]).await?;
    Ok(())
}

impl Field for () {
    fn put(&self, _: &mut Vec<u8>) {}
    fn take(_: &mut Unpack<'_>) -> Result<Self, Fault> {
        Ok(())
    }
}

#[cfg(test)]
pub(crate) use crate::tests::pack::Pack;
