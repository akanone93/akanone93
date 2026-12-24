// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The form of the proofs in the chain of the registers, and writing one.

use proofs::{Hash, Instant, Text, Word as _};
use tokio_postgres::GenericClient;

use super::{Fault, run};
use crate::request::StaffSignature;

/// Fields one after another, each with its length.
#[derive(Default)]
pub(crate) struct Pack(pub(crate) Vec<u8>);

impl Pack {
    pub(crate) fn bytes(mut self, value: &[u8]) -> Self {
        let length = u32::try_from(value.len()).unwrap_or(u32::MAX);
        self.0.extend_from_slice(&length.to_be_bytes());
        self.0.extend_from_slice(value);
        self
    }

    pub(crate) fn text(self, value: &str) -> Self {
        self.bytes(value.as_bytes())
    }

    pub(crate) fn number(self, value: u64) -> Self {
        self.bytes(&value.to_be_bytes())
    }

    pub(crate) fn at(self, at: Instant) -> Self {
        self.number(at.as_millis())
    }

    /// Nothing and an empty value are told apart.
    pub(crate) fn maybe(self, value: Option<&[u8]>) -> Self {
        match value {
            Some(value) => self.number(1).bytes(value),
            None => self.number(0),
        }
    }

    pub(crate) fn signature(self, one: &StaffSignature) -> Self {
        self.text(&one.content)
            .bytes(&one.nonce)
            .bytes(&one.credential)
            .bytes(&one.authenticator_data)
            .bytes(&one.client_data_json)
            .bytes(&one.signature)
    }

    pub(crate) fn signatures(self, all: &[StaffSignature]) -> Self {
        let many = self.number(u64::try_from(all.len()).unwrap_or(u64::MAX));
        all.iter().fold(many, Self::signature)
    }
}

/// Reads the fields in the order in which they were put.
pub(crate) struct Unpack<'a>(pub(crate) &'a [u8]);

impl<'a> Unpack<'a> {
    pub(crate) fn bytes(&mut self) -> Result<&'a [u8], Fault> {
        let (length, rest) = self.0.split_first_chunk::<4>().ok_or(Fault)?;
        let length = usize::try_from(u32::from_be_bytes(*length)).map_err(|_| Fault)?;
        let (value, rest) = rest.split_at_checked(length).ok_or(Fault)?;
        self.0 = rest;
        Ok(value)
    }

    pub(crate) fn vec(&mut self) -> Result<Vec<u8>, Fault> {
        Ok(self.bytes()?.to_vec())
    }

    pub(crate) fn text(&mut self) -> Result<String, Fault> {
        String::from_utf8(self.vec()?).map_err(|_| Fault)
    }

    pub(crate) fn word(&mut self) -> Result<Text, Fault> {
        Text::read(&self.text()?).map_err(|_| Fault)
    }

    pub(crate) fn number(&mut self) -> Result<u64, Fault> {
        let bytes = <[u8; 8]>::try_from(self.bytes()?).map_err(|_| Fault)?;
        Ok(u64::from_be_bytes(bytes))
    }

    pub(crate) fn at(&mut self) -> Result<Instant, Fault> {
        Instant::from_millis(self.number()?).map_err(|_| Fault)
    }

    pub(crate) fn hash(&mut self) -> Result<Hash, Fault> {
        super::hash(self.bytes()?)
    }

    pub(crate) fn maybe(&mut self) -> Result<Option<&'a [u8]>, Fault> {
        match self.number()? {
            0 => Ok(None),
            _ => self.bytes().map(Some),
        }
    }

    pub(crate) fn signature(&mut self) -> Result<StaffSignature, Fault> {
        Ok(StaffSignature {
            content: self.text()?,
            nonce: <[u8; 32]>::try_from(self.bytes()?).map_err(|_| Fault)?,
            credential: self.vec()?,
            authenticator_data: self.vec()?,
            client_data_json: self.vec()?,
            signature: self.vec()?,
        })
    }

    pub(crate) fn signatures(&mut self) -> Result<Vec<StaffSignature>, Fault> {
        let many = self.number()?;
        (0..many).map(|_| self.signature()).collect()
    }
}

/// Adds one entry at the end of the chain. The caller holds the head.
pub(crate) async fn note<C: GenericClient>(
    client: &C,
    register: &str,
    name: &str,
    proof: &Pack,
) -> Result<(), Fault> {
    let query = "SELECT guard.note($1, $2, $3)";
    run(client, query, &[&register, &name, &proof.0]).await?;
    Ok(())
}
