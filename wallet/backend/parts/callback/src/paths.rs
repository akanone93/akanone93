// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The callback addresses of the cell: the file `callbacks` in the folder of keys, with one line
//! `<path> <public key of the program, 64 hex> <header>,<header>` for each address; `-` stands
//! for no header. Which connector it is, and whether its address still counts, is decided by
//! the part `connector`.

use std::collections::BTreeMap;

/// The fewest signs of the random part of an address; it is no secret, but nobody finds it by
/// trying.
const SHORTEST: usize = 22;
const LONGEST: usize = 64;
const MOST_HEADERS: usize = 8;

/// One callback address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Path {
    /// The public key of the connector program.
    pub(crate) program: [u8; 32],
    /// The headers that the program needs to prove the sender, in lower case.
    pub(crate) headers: Vec<String>,
}

/// Every address by its random part.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Paths(BTreeMap<String, Path>);

fn is_path(text: &str) -> bool {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    (SHORTEST..=LONGEST).contains(&text.len()) && text.bytes().all(plain)
}

/// A public key of 32 bytes as 64 digits.
pub(crate) fn key(text: &str) -> Option<[u8; 32]> {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    (text.len() == 64 && text.bytes().all(hex)).then_some(())?;
    let bytes = text.as_bytes().chunks(2).map(|pair| {
        let pair = core::str::from_utf8(pair).ok()?;
        u8::from_str_radix(pair, 16).ok()
    });
    bytes.collect::<Option<Vec<_>>>()?.try_into().ok()
}

fn headers(text: &str) -> Option<Vec<String>> {
    if text == "-" {
        return Some(Vec::new());
    }
    let plain = |name: &str| {
        let mut signs = name.bytes();
        !name.is_empty() && signs.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    // What a browser or a proxy sends about itself proves nobody.
    let about = |name: &str| ["cookie", "authorization", "host"].contains(&name);
    let all: Vec<String> = text.split(',').map(str::to_owned).collect();
    let sound = all.len() <= MOST_HEADERS && all.iter().all(|name| plain(name) && !about(name));
    sound.then_some(all)
}

impl Paths {
    /// The addresses of this text; nothing where one line has another form or an address stands
    /// twice.
    #[must_use]
    pub(crate) fn read(text: &str) -> Option<Self> {
        let mut all = BTreeMap::new();
        let lines = text.lines().map(str::trim);
        for line in lines.filter(|line| !line.is_empty() && !line.starts_with('#')) {
            let words: Vec<&str> = line.split(' ').collect();
            let [path, program, names] = words.as_slice() else {
                return None;
            };
            let one = Path {
                program: key(program)?,
                headers: headers(names)?,
            };
            if !is_path(path) || all.insert((*path).to_owned(), one).is_some() {
                return None;
            }
        }
        Some(Self(all))
    }

    /// The address with this random part.
    #[must_use]
    pub(crate) fn get(&self, path: &str) -> Option<&Path> {
        self.0.get(path)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    const ONE: &str = "aaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn a_list_is_taken_whole_or_not_at_all() {
        let key = "0a".repeat(32);
        let good = format!("# the bank\n{ONE} {key} x-time,x-signature\n\n");
        let paths = Paths::read(&good).unwrap();
        let one = paths.get(ONE).unwrap();
        assert_eq!((one.program, one.headers.len()), ([10; 32], 2));
        assert!(paths.get("b").is_none());
        for wrong in [
            format!("{ONE} {key}"),
            format!("{ONE} {key} - more"),
            format!("short {key} -"),
            format!("{ONE}/.. {key} -"),
            format!("{ONE} {} -", "0A".repeat(32)),
            format!("{ONE} 0a -"),
            format!("{ONE} {key} X-Time"),
            format!("{ONE} {key} cookie"),
            format!("{ONE} {key} a,,b"),
            format!("{good}{ONE} {key} -"),
        ] {
            assert_eq!(Paths::read(&wrong), None, "{wrong}");
        }
    }
}
