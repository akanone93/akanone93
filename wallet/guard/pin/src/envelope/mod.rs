// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The envelope in which a PIN travels: reading its readable members, opening it and reading what
//! was sealed. Whether it fits a call is decided elsewhere.

mod cbor;
mod hpke;

use cbor::Reader;
use hpke::Sealed;
use proofs::{CellId, Env, Hash, Instant, PartyId, PinPurpose, Text, Word as _};
use zeroize::Zeroizing;

use crate::Pin;
use crate::outside::{KeyFault, KeyService};

/// The purpose that the seal is bound to.
const INFO: &[u8] = b"wallet pin envelope 1";
/// The version of the form.
const VERSION: &str = "1";
/// The longest accepted envelope, in bytes.
const MOST: usize = 1024;
/// Length of the filled content, so that its size shows nothing.
const FILLED: usize = 512;
/// Length of the sealed content with its tag.
const SEALED: usize = 528;

/// A public key for envelopes whose private key lies in the key service.
#[derive(Clone)]
pub struct EnvelopeKey {
    /// Its name.
    pub kid: Text,
    /// The uncompressed point.
    pub public: [u8; 65],
    /// The document with the public key, signed by the root key of the cell. It is passed on as
    /// it is.
    pub document: Vec<u8>,
    /// From when on it is given out.
    pub from: Instant,
    /// From when on an envelope for it is refused.
    pub until: Instant,
}

/// What an envelope must be made for.
pub(crate) struct Place<'a> {
    pub(crate) cell: &'a CellId,
    pub(crate) env: Env,
    pub(crate) keys: &'a [EnvelopeKey],
    pub(crate) now: Instant,
}

/// What was sealed. It cannot be printed.
pub(crate) struct Opened {
    pub(crate) pin: Pin,
    pub(crate) purpose: PinPurpose,
    pub(crate) signed_hash: Hash,
    /// None while the phone does not know the person.
    pub(crate) party: Option<PartyId>,
    /// Thumbprint of the phone key, or ID of the USSD session.
    pub(crate) device: Text,
    /// The one-time number.
    pub(crate) number: [u8; 32],
    /// The clock of the phone or gateway. It is recorded and decides nothing.
    pub(crate) time: Instant,
}

/// Why an envelope was not opened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Closed {
    /// It has another form, is for another cell or key, or was changed.
    Invalid,
    /// The key service did not answer.
    NotAvailable,
}

/// Opens an envelope. The key agreement happens in the key service.
pub(crate) async fn open<K: KeyService>(
    envelope: &[u8],
    place: &Place<'_>,
    keys: &K,
) -> Result<Opened, Closed> {
    let outer = Outer::read(envelope).ok_or(Closed::Invalid)?;
    let key = place
        .keys
        .iter()
        .find(|key| key.kid.as_str() == outer.kid)
        .filter(|key| key.from <= place.now && place.now < key.until)
        .ok_or(Closed::Invalid)?;
    if outer.cell != place.cell.write() || outer.env != place.env.write() {
        return Err(Closed::Invalid);
    }
    let agreed = keys
        .agree(&key.kid, outer.point)
        .await
        .map_err(|fault| match fault {
            KeyFault::Refused => Closed::Invalid,
            KeyFault::NotAvailable => Closed::NotAvailable,
        })?;
    outer.open(key, &agreed).ok_or(Closed::Invalid)
}

/// The readable members and the sealed text.
struct Outer<'a> {
    kid: &'a str,
    cell: &'a str,
    env: &'a str,
    point: &'a [u8; 65],
    text: &'a [u8; SEALED],
}

impl<'a> Outer<'a> {
    fn read(envelope: &'a [u8]) -> Option<Self> {
        if envelope.len() > MOST {
            return None;
        }
        let mut reader = Reader::map(envelope, 6)?;
        let version = reader.text("v", 1)?;
        let text = reader.bytes("ct")?;
        let point = reader.bytes("enc")?;
        let env = reader.text("env", 4)?;
        let kid = reader.text("kid", 64)?;
        let cell = reader.text("cell", 30)?;
        reader.end()?;
        (version == VERSION).then_some(Self {
            kid,
            cell,
            env,
            point,
            text,
        })
    }

    fn open(&self, key: &EnvelopeKey, agreed: &[u8; 32]) -> Option<Opened> {
        let bound = cbor::texts(&[
            ("v", VERSION),
            ("env", self.env),
            ("kid", self.kid),
            ("cell", self.cell),
        ])?;
        let sealed = Sealed {
            point: self.point,
            receiver: &key.public,
            info: INFO,
            bound: &bound,
        };
        let mut buffer = Zeroizing::new(*self.text);
        read(sealed.open(agreed, buffer.as_mut_slice())?)
    }
}

/// Reads the content: its length in two bytes, the content, zeros up to the fixed size.
fn read(filled: &[u8]) -> Option<Opened> {
    let (length, rest) = filled.split_first_chunk::<2>()?;
    let (content, zeros) = rest.split_at_checked(usize::from(u16::from_be_bytes(*length)))?;
    if filled.len() != FILLED || zeros.iter().any(|byte| *byte != 0) {
        return None;
    }
    let mut reader = Reader::map(content, 7)?;
    let signed_hash = Hash::from(*reader.bytes::<32>("sh")?);
    let pin = Pin::read(reader.text("pin", 8)?.as_bytes())?;
    let time = Instant::read(reader.text("time", 24)?).ok()?;
    let number = *reader.bytes("nonce")?;
    let party = match reader.text("party", 30)? {
        "" => None,
        party => Some(PartyId::read(party).ok()?),
    };
    let device = Text::read(reader.text("device", 128)?).ok()?;
    let purpose = PinPurpose::read(reader.text("purpose", 7)?).ok()?;
    reader.end()?;
    Some(Opened {
        pin,
        purpose,
        signed_hash,
        party,
        device,
        number,
        time,
    })
}

#[cfg(test)]
mod tests;
