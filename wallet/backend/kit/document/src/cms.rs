// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! A file that is closed for named persons, in the form CMS.

use crate::der::{
    DATA, FIRST, INTEGER, NAME, Named, OCTETS, SEQUENCE, SET, SHA_256, element, named,
};

/// Context-specific, constructed, number 1.
const SECOND: u8 = 0xa1;
/// Context-specific, number 0, with the bytes themselves in it.
const FIRST_PLAIN: u8 = 0x80;
const NULL: &[u8] = b"\x05\x00";
const CLOSED_DATA: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x09\x10\x01\x17";
const AES_256_GCM: &[u8] = b"\x60\x86\x48\x01\x65\x03\x04\x01\x2e";
const RSA_OAEP: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x01\x07";
const MGF1: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x01\x08";
/// A key for RSA, without a limit to one use.
const RSA_KEY: &[u8] = b"\x30\x0d\x06\x09\x2a\x86\x48\x86\xf7\x0d\x01\x01\x01\x05\x00";

/// A person for whom something is closed: the name of the certificate and its key for RSA.
pub(crate) struct Recipient<'a> {
    issuer: &'a [u8],
    serial: &'a [u8],
    /// The key with its kind, as `SubjectPublicKeyInfo`.
    pub(crate) key: &'a [u8],
}

impl<'a> Recipient<'a> {
    /// Reads a certificate with a key for RSA; nothing for any other.
    pub(crate) fn read(bytes: &'a [u8]) -> Option<Self> {
        let Named {
            issuer,
            serial,
            key,
        } = named(bytes)?;
        key.content.strip_prefix(RSA_KEY)?;
        Some(Self {
            issuer,
            serial,
            key: key.whole,
        })
    }

    /// The key of the content, closed for this person (RSAES-OAEP with SHA-256, RFC 8017).
    pub(crate) fn info(&self, closed_key: &[u8]) -> Vec<u8> {
        let hash = element(SEQUENCE, &[&element(NAME, &[SHA_256]), NULL]);
        let mask = element(SEQUENCE, &[&element(NAME, &[MGF1]), &hash]);
        let both = element(
            SEQUENCE,
            &[&element(FIRST, &[&hash]), &element(SECOND, &[&mask])],
        );
        element(
            SEQUENCE,
            &[
                &element(INTEGER, &[b"\0"]),
                &element(SEQUENCE, &[self.issuer, self.serial]),
                &element(SEQUENCE, &[&element(NAME, &[RSA_OAEP]), &both]),
                &element(OCTETS, &[closed_key]),
            ],
        )
    }
}

/// Content that is closed with AES-256-GCM for these persons (RFC 5083 and RFC 5084).
pub(crate) fn closed(mut infos: Vec<Vec<u8>>, nonce: &[u8], content: &[u8], tag: &[u8]) -> Vec<u8> {
    infos.sort();
    let sizes = element(
        SEQUENCE,
        &[&element(OCTETS, &[nonce]), &element(INTEGER, &[b"\x10"])],
    );
    let cipher = element(SEQUENCE, &[&element(NAME, &[AES_256_GCM]), &sizes]);
    let inner = element(
        SEQUENCE,
        &[
            &element(NAME, &[DATA]),
            &cipher,
            &element(FIRST_PLAIN, &[content]),
        ],
    );
    let data = element(
        SEQUENCE,
        &[
            &element(INTEGER, &[b"\0"]),
            &element(SET, &[&infos.concat()]),
            &inner,
            &element(OCTETS, &[tag]),
        ],
    );
    let name = element(NAME, &[CLOSED_DATA]);
    element(SEQUENCE, &[&name, &element(FIRST, &[&data])])
}
