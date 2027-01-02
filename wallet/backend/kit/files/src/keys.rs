// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys, read from the text of their files, and the sealed form of a file.

use std::collections::BTreeMap;
use std::fmt;

use aws_lc_rs::aead::{AES_256_GCM, Aad, NONCE_LEN, Nonce, RandomizedNonceKey};
use kit_ids::Random;
use zeroize::Zeroizing;

/// The version of the sealed form.
const FORM: u8 = 1;

/// A key of 256 bits, its tag of 128.
const KEY: usize = 32;
const WRAPPED: usize = KEY + 16;

/// What the sealed form adds to the content.
pub(crate) const OVERHEAD: usize = 1 + 4 + NONCE_LEN + WRAPPED + NONCE_LEN + 16;

/// A file of keys that has not its form.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a file of keys has not its form")]
pub struct KeyFault;

/// The identity at the store: one line with the ID of the key, one with its secret.
pub struct Access {
    pub(crate) id: Zeroizing<String>,
    pub(crate) secret: Zeroizing<String>,
}

impl Access {
    /// Reads the two lines.
    ///
    /// # Errors
    /// Any other form.
    pub fn parse(text: &str) -> Result<Self, KeyFault> {
        let mut lines = text.lines().filter(|line| !line.is_empty());
        let (Some(id), Some(secret), None) = (lines.next(), lines.next(), lines.next()) else {
            return Err(KeyFault);
        };
        let plain = |word: &str| word.bytes().all(|byte| byte.is_ascii_graphic());
        if !plain(id) || !plain(secret) {
            return Err(KeyFault);
        }
        Ok(Self {
            id: Zeroizing::new(id.to_owned()),
            secret: Zeroizing::new(secret.to_owned()),
        })
    }
}

impl fmt::Debug for Access {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("Access(..)")
    }
}

/// The keys of an area, one line `<ID> <64 hex>` for each. The greatest ID seals; every one
/// opens what it has sealed.
pub struct SealingKeys(BTreeMap<u32, RandomizedNonceKey>);

impl fmt::Debug for SealingKeys {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("SealingKeys(..)")
    }
}

fn hex(text: &str) -> Option<Zeroizing<[u8; KEY]>> {
    if text.len() != KEY.checked_mul(2)? {
        return None;
    }
    let mut out = Zeroizing::new([0_u8; KEY]);
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().as_chunks::<2>().0) {
        let pair = std::str::from_utf8(pair).ok()?;
        if !pair.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        *byte = u8::from_str_radix(pair, 16).ok()?;
    }
    Some(out)
}

fn key(bytes: &[u8]) -> Option<RandomizedNonceKey> {
    RandomizedNonceKey::new(&AES_256_GCM, bytes).ok()
}

impl SealingKeys {
    /// Reads the lines.
    ///
    /// # Errors
    /// No key, a line of another form, an ID twice.
    pub fn parse(text: &str) -> Result<Self, KeyFault> {
        let mut keys = BTreeMap::new();
        for line in text.lines().filter(|line| !line.is_empty()) {
            let (id, value) = line.split_once(' ').ok_or(KeyFault)?;
            let id = id.parse::<u32>().ok().filter(|id| *id > 0);
            let value = hex(value).and_then(|value| key(value.as_slice()));
            let (Some(id), Some(value)) = (id, value) else {
                return Err(KeyFault);
            };
            if keys.insert(id, value).is_some() {
                return Err(KeyFault);
            }
        }
        if keys.is_empty() {
            return Err(KeyFault);
        }
        Ok(Self(keys))
    }

    /// The sealed form: version, key ID, wrapped key, nonce, ciphertext. A fresh key for
    /// each file; `bound` is the additional data of both seals.
    pub(crate) fn seal(
        &self,
        random: &dyn Random,
        bound: &[u8],
        content: &[u8],
    ) -> Option<Vec<u8>> {
        let (id, area) = self.0.last_key_value()?;
        let mut file_key = Zeroizing::new([0_u8; KEY]);
        random.fill(file_key.as_mut_slice());
        let mut wrapped = file_key.to_vec();
        let wrap = area.seal_in_place_append_tag(Aad::from(bound), &mut wrapped);
        let wrap = wrap.ok()?;
        let mut sealed = content.to_vec();
        let nonce = key(file_key.as_slice())?
            .seal_in_place_append_tag(Aad::from(bound), &mut sealed)
            .ok()?;
        let mut out = Vec::with_capacity(content.len().checked_add(OVERHEAD)?);
        out.push(FORM);
        out.extend_from_slice(&id.to_be_bytes());
        out.extend_from_slice(wrap.as_ref());
        out.append(&mut wrapped);
        out.extend_from_slice(nonce.as_ref());
        out.append(&mut sealed);
        Some(out)
    }

    /// The content; nothing for another form, an unknown key, other additional data or a
    /// changed or cut file.
    pub(crate) fn open(&self, bound: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
        let (&form, rest) = sealed.split_first()?;
        if form != FORM {
            return None;
        }
        let (id, rest) = rest.split_first_chunk::<4>()?;
        let area = self.0.get(&u32::from_be_bytes(*id))?;
        let (wrap_nonce, rest) = rest.split_first_chunk::<NONCE_LEN>()?;
        let (wrapped, rest) = rest.split_first_chunk::<WRAPPED>()?;
        let (nonce, content) = rest.split_first_chunk::<NONCE_LEN>()?;
        let mut wrapped = Zeroizing::new(*wrapped);
        let nonce_of = |bytes: &[u8; NONCE_LEN]| Nonce::assume_unique_for_key(*bytes);
        let file_key = area.open_in_place(
            nonce_of(wrap_nonce),
            Aad::from(bound),
            wrapped.as_mut_slice(),
        );
        let file_key = key(file_key.ok()?)?;
        let mut content = content.to_vec();
        let plain = file_key.open_in_place(nonce_of(nonce), Aad::from(bound), &mut content);
        let length = plain.ok()?.len();
        content.truncate(length);
        Some(content)
    }
}
