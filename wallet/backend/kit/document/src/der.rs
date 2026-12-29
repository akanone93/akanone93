// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The few forms of DER that a seal needs: written in one way only, and a certificate read just
//! far enough to name it and to take its key.

const SEQUENCE: u8 = 0x30;
const SET: u8 = 0x31;
const INTEGER: u8 = 0x02;
const OCTETS: u8 = 0x04;
const BITS: u8 = 0x03;
const NAME: u8 = 0x06;
/// Context-specific, constructed, number 0.
const FIRST: u8 = 0xa0;

const DATA: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x07\x01";
const SIGNED_DATA: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x07\x02";
const CONTENT_TYPE: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x09\x03";
const MESSAGE_DIGEST: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x09\x04";
const SIGNING_CERTIFICATE: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x09\x10\x02\x2f";
const SHA_256: &[u8] = b"\x60\x86\x48\x01\x65\x03\x04\x02\x01";
const ECDSA_SHA_256: &[u8] = b"\x2a\x86\x48\xce\x3d\x04\x03\x02";
/// An ECDSA key on the curve P-256, uncompressed.
const P256_KEY: &[u8] =
    b"\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\x2a\x86\x48\xce\x3d\x03\x01\x07";

fn element(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let content = parts.concat();
    let length = content.len().to_be_bytes();
    let mut out = vec![tag];
    match u8::try_from(content.len()) {
        Ok(short) if short < 0x80 => out.push(short),
        _ => {
            let long: Vec<u8> = length.iter().copied().skip_while(|b| *b == 0).collect();
            out.push(u8::try_from(long.len()).unwrap_or(8) | 0x80);
            out.extend(long);
        }
    }
    out.extend(content);
    out
}

/// One element at the beginning: its tag, its content, all its bytes and what follows.
struct Element<'a> {
    tag: u8,
    content: &'a [u8],
    whole: &'a [u8],
    rest: &'a [u8],
}

fn first(bytes: &[u8]) -> Option<Element<'_>> {
    let (&tag, after) = bytes.split_first()?;
    let (&length, after) = after.split_first()?;
    let (length, after) = if length < 0x80 {
        (usize::from(length), after)
    } else {
        let (long, after) = after.split_at_checked(usize::from(length & 0x7f))?;
        if long.len() > 4 {
            return None;
        }
        let length = long.iter().try_fold(0_usize, |sum, byte| {
            sum.checked_mul(256)?.checked_add(usize::from(*byte))
        })?;
        (length, after)
    };
    let (content, rest) = after.split_at_checked(length)?;
    let whole = bytes.get(..bytes.len().checked_sub(rest.len())?)?;
    Some(Element {
        tag,
        content,
        whole,
        rest,
    })
}

fn expect(bytes: &[u8], tag: u8) -> Option<Element<'_>> {
    first(bytes).filter(|element| element.tag == tag)
}

/// What a seal needs of a certificate.
pub(crate) struct Certificate<'a> {
    issuer: &'a [u8],
    serial: &'a [u8],
    /// The point of the key, uncompressed.
    pub(crate) key: &'a [u8],
}

impl<'a> Certificate<'a> {
    /// Reads a certificate with a key on P-256; nothing for any other.
    pub(crate) fn read(bytes: &'a [u8]) -> Option<Self> {
        let outer = expect(bytes, SEQUENCE)?;
        if !outer.rest.is_empty() {
            return None;
        }
        let body = expect(outer.content, SEQUENCE)?.content;
        let version = expect(body, FIRST)?;
        let serial = expect(version.rest, INTEGER)?;
        let algorithm = expect(serial.rest, SEQUENCE)?;
        let issuer = expect(algorithm.rest, SEQUENCE)?;
        let validity = expect(issuer.rest, SEQUENCE)?;
        let subject = expect(validity.rest, SEQUENCE)?;
        let key = expect(subject.rest, SEQUENCE)?;
        let bits = expect(key.content.strip_prefix(P256_KEY)?, BITS)?;
        // No unused bits, and an uncompressed point.
        let key = bits.content.strip_prefix(b"\0")?;
        (key.len() == 65 && key.first() == Some(&4)).then_some(Self {
            issuer: issuer.whole,
            serial: serial.whole,
            key,
        })
    }
}

fn attribute(name: &[u8], value: &[u8]) -> Vec<u8> {
    element(
        SEQUENCE,
        &[&element(NAME, &[name]), &element(SET, &[value])],
    )
}

/// The attributes that are signed: what is sealed, its hash, and the hash of the certificate, so
/// that no other certificate can be put in its place. Without the tag around them.
fn attributes(digest: &[u8], certificate_hash: &[u8]) -> Vec<u8> {
    let hash = element(SEQUENCE, &[&element(OCTETS, &[certificate_hash])]);
    let named = element(SEQUENCE, &[&element(SEQUENCE, &[&hash])]);
    let mut all = [
        attribute(CONTENT_TYPE, &element(NAME, &[DATA])),
        attribute(MESSAGE_DIGEST, &element(OCTETS, &[digest])),
        attribute(SIGNING_CERTIFICATE, &named),
    ];
    all.sort();
    all.concat()
}

/// The bytes that the key signs.
pub(crate) fn to_sign(digest: &[u8], certificate_hash: &[u8]) -> Vec<u8> {
    element(SET, &[&attributes(digest, certificate_hash)])
}

/// The seal as a detached CMS signature with exactly one signer (RFC 5652, ETSI EN 319 142-1).
pub(crate) fn message(
    chain: &[Vec<u8>],
    certificate_hash: &[u8],
    digest: &[u8],
    signature: &[u8],
) -> Option<Vec<u8>> {
    let signer = Certificate::read(chain.first()?)?;
    let version = element(INTEGER, &[&[1]]);
    let hash_name = element(SEQUENCE, &[&element(NAME, &[SHA_256])]);
    let information = element(
        SEQUENCE,
        &[
            &version,
            &element(SEQUENCE, &[signer.issuer, signer.serial]),
            &hash_name,
            &element(FIRST, &[&attributes(digest, certificate_hash)]),
            &element(SEQUENCE, &[&element(NAME, &[ECDSA_SHA_256])]),
            &element(OCTETS, &[signature]),
        ],
    );
    let sealed = element(
        SEQUENCE,
        &[
            &version,
            &element(SET, &[&hash_name]),
            &element(SEQUENCE, &[&element(NAME, &[DATA])]),
            &element(FIRST, &[&chain.concat()]),
            &element(SET, &[&information]),
        ],
    );
    Some(element(
        SEQUENCE,
        &[&element(NAME, &[SIGNED_DATA]), &element(FIRST, &[&sealed])],
    ))
}
