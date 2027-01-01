// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Checks the seal of a paper that was given out. Only the one form that [`crate::sealed`]
//! writes counts, and only under a certificate that the caller names: a file with a valid
//! signature of somebody else, or with anything added after the seal, is not sealed.

use aws_lc_rs::signature::{ECDSA_P256_SHA256_ASN1, UnparsedPublicKey};

use crate::seal::{CLOSES, MOST_SIGNATURE, OPENS, hash, signed_bytes};
use crate::signed::{self, Certificate};

/// What a check says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Checked {
    /// Every byte is as it was sealed, by the certificate at this place of the list.
    Whole(usize),
    /// It has no seal of these certificates, or it was changed.
    No,
}

/// Checks a file against the certificates of the institution, each with those above it.
#[must_use]
pub fn check(file: &[u8], chains: &[Vec<Vec<u8>>]) -> Checked {
    let Some((digest, message)) = parts(file) else {
        return Checked::No;
    };
    let fits = |chain: &Vec<Vec<u8>>| signed_by(chain, &digest, &message).is_some();
    chains
        .iter()
        .position(fits)
        .map_or(Checked::No, Checked::Whole)
}

fn numbers(text: &str) -> Option<[usize; 3]> {
    let mut all = text.split_ascii_whitespace().map(str::parse::<usize>);
    let three = [all.next()?.ok()?, all.next()?.ok()?, all.next()?.ok()?];
    all.next().is_none().then_some(three)
}

/// The hash of everything but the seal, and the seal.
fn parts(file: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    let closes = CLOSES.as_bytes();
    let at = file.windows(closes.len()).rposition(|w| w == closes)?;
    let range = file.get(at.checked_add(closes.len())?..)?;
    let range = range.get(..range.iter().position(|b| *b == b']')?)?;
    let [from, until, after] = numbers(std::str::from_utf8(range).ok()?)?;
    // The whole file, and the gap is exactly the seal between its brackets.
    if until.checked_add(after)? != file.len() || until != at.checked_add(1)? {
        return None;
    }
    let before = file.get(..from.checked_add(1)?)?;
    let digits = before
        .ends_with(OPENS.as_bytes())
        .then(|| file.get(before.len()..at))??;
    let mut bytes = Vec::with_capacity(digits.len() / 2);
    for pair in digits.chunks(2) {
        let lower = pair.iter().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
        let pair = std::str::from_utf8(pair)
            .ok()
            .filter(|p| lower && p.len() == 2)?;
        bytes.push(u8::from_str_radix(pair, 16).ok()?);
    }
    Some((hash(&signed_bytes(file, from, until)?), bytes))
}

/// The seal is written anew from its parts and compared: so nothing else can stand in it.
fn signed_by(chain: &[Vec<u8>], digest: &[u8], message: &[u8]) -> Option<()> {
    let own = chain.first()?;
    let key = Certificate::read(own)?.key;
    let certificate_hash = hash(own);
    let content = signed::to_sign(digest, &certificate_hash);
    // A shorter signature leaves zeros at the end of the place.
    (0..=MOST_SIGNATURE).rev().find_map(|length| {
        let blank = signed::message(chain, &certificate_hash, digest, &vec![0; length])?;
        let signature = message.get(blank.len().checked_sub(length)?..blank.len())?;
        let whole = signed::message(chain, &certificate_hash, digest, signature)?;
        let rest = message.strip_prefix(whole.as_slice())?;
        let good = rest.iter().all(|byte| *byte == 0)
            && UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, key)
                .verify(&content, signature)
                .is_ok();
        good.then_some(())
    })
}
