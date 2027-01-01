// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The few forms of DER that a seal and a closed file need: written in one way only, and a
//! certificate read just far enough to name it and to take its key.

pub(crate) const SEQUENCE: u8 = 0x30;
pub(crate) const SET: u8 = 0x31;
pub(crate) const INTEGER: u8 = 0x02;
pub(crate) const OCTETS: u8 = 0x04;
pub(crate) const NAME: u8 = 0x06;
/// Context-specific, constructed, number 0.
pub(crate) const FIRST: u8 = 0xa0;

pub(crate) const DATA: &[u8] = b"\x2a\x86\x48\x86\xf7\x0d\x01\x07\x01";
pub(crate) const SHA_256: &[u8] = b"\x60\x86\x48\x01\x65\x03\x04\x02\x01";

pub(crate) fn element(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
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
pub(crate) struct Element<'a> {
    pub(crate) tag: u8,
    pub(crate) content: &'a [u8],
    pub(crate) whole: &'a [u8],
    pub(crate) rest: &'a [u8],
}

pub(crate) fn first(bytes: &[u8]) -> Option<Element<'_>> {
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

pub(crate) fn expect(bytes: &[u8], tag: u8) -> Option<Element<'_>> {
    first(bytes).filter(|element| element.tag == tag)
}

/// What stands in every certificate before its key, and the key as it stands there.
pub(crate) struct Named<'a> {
    pub(crate) issuer: &'a [u8],
    pub(crate) serial: &'a [u8],
    pub(crate) key: Element<'a>,
}

pub(crate) fn named(bytes: &[u8]) -> Option<Named<'_>> {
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
    Some(Named {
        issuer: issuer.whole,
        serial: serial.whole,
        key: expect(subject.rest, SEQUENCE)?,
    })
}
