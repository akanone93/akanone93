// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Short-lived addresses of files at the origin for files (`SCR-061`). An address names one
//! person, one file and its end, and is signed with a key of the installation. Whatever is wrong
//! with an address, [`FileAddresses::open`] says nothing, so that the caller answers as for an
//! unknown file.

use std::time::Duration;

use aws_lc_rs::hmac;
use kit_ids::Instant;

/// The longest that an address is valid.
const LONGEST: Duration = Duration::from_mins(5);
/// What the signature is for, so that it is good for nothing else.
const PURPOSE: &str = "file-address-1";

/// Signs and reads the addresses of one origin.
#[derive(Debug)]
pub struct FileAddresses {
    key: hmac::Key,
    origin: String,
}

/// An ID, as it may stand in an address and between the lines of what is signed.
fn plain(id: &str) -> bool {
    let good = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    (1..=64).contains(&id.len()) && id.bytes().all(good)
}

fn signed_text(origin: &str, person: &str, file: &str, end: i64) -> String {
    format!("{PURPOSE}\n{origin}\n{person}\n{file}\n{end}")
}

fn hex(bytes: &[u8]) -> String {
    let digit = |nibble: u8| char::from_digit(u32::from(nibble), 16);
    let pairs = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    pairs.filter_map(digit).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => byte.checked_sub(b'0'),
        b'a'..=b'f' => byte.checked_sub(b'a' - 10),
        _ => None,
    };
    let (pairs, rest) = text.as_bytes().as_chunks::<2>();
    let both = |&[high, low]: &[u8; 2]| Some(digit(high)? << 4 | digit(low)?);
    rest.is_empty().then(|| pairs.iter().map(both).collect())?
}

impl FileAddresses {
    /// The addresses of this origin. Nothing if it is no `https` origin without a path, or the
    /// key is shorter than 32 bytes.
    #[must_use]
    pub fn new(origin: &str, key: &[u8]) -> Option<Self> {
        let host = origin.strip_prefix("https://")?;
        let named = |byte: u8| byte.is_ascii_alphanumeric() || b".-:".contains(&byte);
        let good = !host.is_empty() && host.bytes().all(named) && key.len() >= 32;
        good.then(|| Self {
            key: hmac::Key::new(hmac::HMAC_SHA256, key),
            origin: origin.to_owned(),
        })
    }

    /// The address at which this person, and no other, gets this file until `lasts` from now.
    /// Nothing for longer than five minutes or for an ID that cannot stand in an address.
    #[must_use]
    pub fn address(
        &self,
        person: &str,
        file: &str,
        now: Instant,
        lasts: Duration,
    ) -> Option<String> {
        if lasts.is_zero() || lasts > LONGEST || !plain(person) || !plain(file) {
            return None;
        }
        let end = now
            .unix_millis()
            .checked_add(i64::try_from(lasts.as_millis()).ok()?)?;
        let text = signed_text(&self.origin, person, file, end);
        let tag = hex(hmac::sign(&self.key, text.as_bytes()).as_ref());
        Some(format!("{}/file/{file}/{person}/{end}/{tag}", self.origin))
    }

    /// The file of this address, if it was signed for the person who asks and has not ended.
    /// The person comes from the session of the request, never from the address.
    #[must_use]
    pub fn open<'a>(&self, address: &'a str, asking: &str, now: Instant) -> Option<&'a str> {
        let path = address
            .strip_prefix(self.origin.as_str())?
            .strip_prefix("/file/")?;
        let mut parts = path.split('/');
        let (file, person) = (parts.next()?, parts.next()?);
        let (end, tag) = (parts.next()?, unhex(parts.next()?)?);
        let end: i64 = end.parse().ok()?;
        if parts.next().is_some() || person != asking || !plain(person) || !plain(file) {
            return None;
        }
        let text = signed_text(&self.origin, person, file, end);
        hmac::verify(&self.key, text.as_bytes(), &tag).ok()?;
        (now.unix_millis() < end).then_some(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(millis: i64) -> Instant {
        Instant::from_unix_millis(millis).unwrap()
    }

    // Verifies: SCR-061.
    #[test]
    fn an_address_is_good_for_its_person_and_file_for_at_most_five_minutes() {
        let origin = "https://files.example";
        let files = FileAddresses::new(origin, &[7; 32]).unwrap();
        let start = at(1_000_000);
        let address = files.address("pty_a", "doc_a", start, LONGEST).unwrap();
        let open = |text: &str, who: &str, after: i64| {
            let opened = files.open(text, who, at(1_000_000 + after));
            opened.map(str::to_owned)
        };
        assert_eq!(open(&address, "pty_a", 0), Some("doc_a".to_owned()));
        assert_eq!(open(&address, "pty_a", 299_999), Some("doc_a".to_owned()));
        assert_eq!(open(&address, "pty_a", 300_000), None);
        assert_eq!(open(&address, "pty_b", 0), None);
        // Every part that is changed, and every foreign origin or key, is refused.
        let changed = [
            address.replace("doc_a", "doc_b"),
            address.replace("pty_a", "pty_b"),
            address.replace("/1300000/", "/9300000/"),
            address.replace("files.example", "files.example.org"),
            format!("{address}/x"),
            format!("{address}00"),
            address.get(..address.len() - 2).unwrap().to_owned(),
        ];
        for other in changed {
            assert_eq!(open(&other, "pty_a", 0), None, "{other}");
            assert_eq!(open(&other, "pty_b", 0), None, "{other}");
        }
        let foreign = FileAddresses::new(origin, &[8; 32]).unwrap();
        assert_eq!(foreign.open(&address, "pty_a", start), None);
        let long = LONGEST + Duration::from_millis(1);
        assert_eq!(files.address("pty_a", "doc_a", start, long), None);
        assert_eq!(files.address("pty_a", "a/b", start, LONGEST), None);
        assert_eq!(files.address("pty\na", "doc_a", start, LONGEST), None);
        assert!(FileAddresses::new("http://files.example", &[7; 32]).is_none());
        assert!(FileAddresses::new("https://files.example/x", &[7; 32]).is_none());
        assert!(FileAddresses::new(origin, &[7; 31]).is_none());
    }
}
