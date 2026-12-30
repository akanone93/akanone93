// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The one form of CBOR that an envelope has: deterministic (RFC 8949 §4.2), a map with a fixed
//! number of members, each a text or a byte string. Everything else is refused.

const BYTES: u8 = 2;
const TEXT: u8 = 3;
const MAP: u8 = 5;

/// Reads from the front. The order of the members is fixed by the caller, so another order, a
/// member more and a member less are refused.
pub(super) struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Begins a map with so many members.
    pub(super) fn map(bytes: &'a [u8], members: usize) -> Option<Self> {
        let mut reader = Self { rest: bytes };
        (reader.head(MAP)? == members).then_some(reader)
    }

    /// The text of the next member, which must have this name.
    pub(super) fn text(&mut self, name: &str, most: usize) -> Option<&'a str> {
        std::str::from_utf8(self.member(name, TEXT, most)?).ok()
    }

    /// The bytes of the next member, which must have this name and exactly this length.
    pub(super) fn bytes<const N: usize>(&mut self, name: &str) -> Option<&'a [u8; N]> {
        self.member(name, BYTES, N)?.try_into().ok()
    }

    /// Refuses bytes after the map.
    pub(super) fn end(self) -> Option<()> {
        self.rest.is_empty().then_some(())
    }

    fn member(&mut self, name: &str, kind: u8, most: usize) -> Option<&'a [u8]> {
        let found = self.string(TEXT, name.len())?;
        if found != name.as_bytes() {
            return None;
        }
        self.string(kind, most)
    }

    fn string(&mut self, kind: u8, most: usize) -> Option<&'a [u8]> {
        let length = self.head(kind).filter(|length| *length <= most)?;
        self.take(length)
    }

    /// The number in the head of an item of this kind, only in its shortest form.
    fn head(&mut self, kind: u8) -> Option<usize> {
        let [first] = *self.take(1)? else { return None };
        if first >> 5 != kind {
            return None;
        }
        match first & 0x1f {
            small @ 0..=23 => Some(usize::from(small)),
            24 => {
                let [byte] = *self.take(1)? else { return None };
                (byte > 23).then_some(usize::from(byte))
            }
            25 => {
                let number = u16::from_be_bytes(self.take(2)?.try_into().ok()?);
                (number > 255).then_some(usize::from(number))
            }
            _ => None,
        }
    }

    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.rest.split_at_checked(length)?;
        self.rest = rest;
        Some(taken)
    }
}

/// Writes a map of short texts, whose names the caller gives in their order.
pub(super) fn texts(members: &[(&str, &str)]) -> Option<Vec<u8>> {
    let mut bytes = vec![head(MAP, members.len())?];
    for text in members.iter().flat_map(|(name, text)| [name, text]) {
        if let Some(short) = head(TEXT, text.len()) {
            bytes.push(short);
        } else {
            bytes.extend([TEXT << 5 | 0x18, u8::try_from(text.len()).ok()?]);
        }
        bytes.extend_from_slice(text.as_bytes());
    }
    Some(bytes)
}

fn head(kind: u8, number: usize) -> Option<u8> {
    let number = u8::try_from(number).ok().filter(|number| *number < 24)?;
    Some(kind << 5 | number)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::indexing_slicing,
        reason = "the test knows the shape of its data"
    )]

    use super::{Reader, texts};
    use proptest::prelude::*;

    fn read(bytes: &[u8]) -> Option<(&str, [u8; 2])> {
        let mut reader = Reader::map(bytes, 2)?;
        let found = (reader.text("a", 300)?, *reader.bytes("bc")?);
        reader.end()?;
        Some(found)
    }

    const RIGHT: &[u8] = b"\xa2\x61a\x62hi\x62bc\x42\x01\x02";

    // Verifies: IDN-003.
    #[test]
    fn only_the_one_form_is_read() {
        assert_eq!(read(RIGHT), Some(("hi", [1, 2])));
        let wrong: &[&[u8]] = &[
            b"",
            // Another number of members, another order, another name, another kind.
            b"\xa1\x61a\x62hi\x62bc\x42\x01\x02",
            b"\xa2\x62bc\x42\x01\x02\x61a\x62hi",
            b"\xa2\x61b\x62hi\x62bc\x42\x01\x02",
            b"\xa2\x61a\x42hi\x62bc\x42\x01\x02",
            // A length that is not written in its shortest form, or is left open.
            b"\xa2\x61a\x78\x02hi\x62bc\x42\x01\x02",
            b"\xa2\x61a\x79\x00\x02hi\x62bc\x42\x01\x02",
            b"\xbf\x61a\x62hi\x62bc\x42\x01\x02\xff",
            b"\xa2\x61a\x7f\x62hi\xff\x62bc\x42\x01\x02",
            // A byte string of another length, no UTF-8, bytes behind the end.
            b"\xa2\x61a\x62hi\x62bc\x43\x01\x02\x03",
            b"\xa2\x61a\x62\xff\xff\x62bc\x42\x01\x02",
            b"\xa2\x61a\x62hi\x62bc\x42\x01\x02\x00",
        ];
        for bytes in wrong {
            assert_eq!(read(bytes), None, "{bytes:?}");
        }
        for end in 0..RIGHT.len() {
            assert_eq!(read(&RIGHT[..end]), None);
        }
    }

    proptest! {
        // Verifies: IDN-003.
        #[test]
        fn what_was_written_is_read_and_a_changed_byte_is_never_a_panic(
            one in "[a-z]{0,40}", place in 0_usize..60, byte in any::<u8>(),
        ) {
            let mut bytes = texts(&[("a", &one)]).unwrap();
            let read = |bytes: &[u8]| {
                let mut reader = Reader::map(bytes, 1)?;
                let text = reader.text("a", 40)?.to_owned();
                reader.end().map(|()| text)
            };
            prop_assert_eq!(read(&bytes), Some(one));
            if let Some(changed) = bytes.get_mut(place) {
                *changed = byte;
            }
            let _ = read(&bytes);
        }
    }
}
