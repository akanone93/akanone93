// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Closes tables for named persons in the standard form CMS, so that each of them can open the
//! files with a common program and without this system (`WAL-094`):
//! `openssl cms -decrypt -inform DER -in claims.csv.0001.p7m -inkey own.key -recip own.crt`.
//!
//! A table of any length is cut between two lines into parts that fit into memory. The list of all
//! parts with their hashes is written last: without it nothing is complete.

use std::collections::BTreeMap;
use std::sync::Arc;

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use aws_lc_rs::digest::{SHA256, digest};
use aws_lc_rs::rsa::{OAEP_SHA256_MGF1SHA256, OaepPublicEncryptingKey, PublicEncryptingKey};
use kit_ids::Random;
use zeroize::Zeroizing;

use crate::cms::{self, Recipient};

/// The name of the list of all parts.
pub const LIST: &str = "contents.csv";

/// A part is closed when it has reached this size.
const PART: usize = 8 << 20;
/// The longest single line.
const LINE: usize = 1 << 20;
const LEAST_BITS: usize = 3_072;
/// One person can be ill, and a file for everybody is for nobody.
const PERSONS: core::ops::RangeInclusive<usize> = 2..=20;
const KEY: usize = 32;

/// Why nothing was closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ClosedFault {
    /// Fewer than two persons, too many, or one of them twice.
    #[error("a pack is closed for 2 to 20 different persons")]
    Persons,
    /// The certificate at this place cannot be used: it has no key for RSA of 3,072 bits or more.
    #[error("certificate {0} has no key that can be used")]
    Certificate(usize),
    /// A name that is not plain, or a line that is too long or has no end.
    #[error("a name or a line has the wrong form")]
    Form,
    /// The place for the files did not take one.
    #[error("the folder did not take a file")]
    Folder,
    /// The cipher gave nothing.
    #[error("the cipher gave nothing")]
    Cipher,
}

/// The persons who can open it.
pub struct Readers {
    certificates: Vec<Vec<u8>>,
}

impl Readers {
    /// Takes the certificates of the persons, as DER. Whether one has run out does not count: its
    /// person can still open the files, and no pack at all would be worse.
    ///
    /// # Errors
    /// `Persons` or `Certificate`.
    pub fn new(certificates: Vec<Vec<u8>>) -> Result<Self, ClosedFault> {
        let mut keys = Vec::new();
        for (at, certificate) in certificates.iter().enumerate() {
            let recipient = Recipient::read(certificate);
            let key = recipient.map(|recipient| recipient.key.to_vec());
            let key = key.filter(|key| public(key).is_some());
            keys.push(key.ok_or(ClosedFault::Certificate(at))?);
        }
        let all = keys.len();
        keys.sort();
        keys.dedup();
        if keys.len() != all || !PERSONS.contains(&all) {
            return Err(ClosedFault::Persons);
        }
        Ok(Self { certificates })
    }

    /// One closed file. Key and nonce are used for it alone.
    fn close(&self, random: &dyn Random, mut content: Vec<u8>) -> Result<Vec<u8>, ClosedFault> {
        let mut key = Zeroizing::new([0; KEY]);
        let mut nonce = [0; NONCE_LEN];
        random.fill(key.as_mut_slice());
        random.fill(&mut nonce);
        let cipher = UnboundKey::new(&AES_256_GCM, key.as_slice());
        let cipher = LessSafeKey::new(cipher.map_err(|_| ClosedFault::Cipher)?);
        let once = Nonce::assume_unique_for_key(nonce);
        let tag = cipher
            .seal_in_place_separate_tag(once, Aad::empty(), &mut content)
            .map_err(|_| ClosedFault::Cipher)?;
        let mut infos = Vec::new();
        for (at, certificate) in self.certificates.iter().enumerate() {
            let recipient = Recipient::read(certificate).ok_or(ClosedFault::Certificate(at))?;
            let public = public(recipient.key).ok_or(ClosedFault::Certificate(at))?;
            let mut closed = vec![0; public.ciphertext_size()];
            let closed = public
                .encrypt(&OAEP_SHA256_MGF1SHA256, key.as_slice(), &mut closed, None)
                .map_err(|_| ClosedFault::Cipher)?;
            infos.push(recipient.info(closed));
        }
        Ok(cms::closed(infos, &nonce, &content, tag.as_ref()))
    }
}

fn public(key: &[u8]) -> Option<OaepPublicEncryptingKey> {
    let key = PublicEncryptingKey::from_der(key).ok()?;
    let key = OaepPublicEncryptingKey::new(key).ok()?;
    (key.key_size_bits() >= LEAST_BITS).then_some(key)
}

/// Where the closed files go.
pub trait Folder: Send {
    /// Keeps one file under this name and answers whether it is there for good.
    fn put(&mut self, name: &str, content: &[u8]) -> bool;
}

/// Tables that are being closed. Whatever was put before a fault is worth nothing: the list is
/// missing. Lines name persons, so it has no `Debug`.
pub struct Closed<F> {
    readers: Readers,
    folder: F,
    random: Arc<dyn Random>,
    part: usize,
    open: BTreeMap<String, (u32, Vec<u8>)>,
    list: Vec<String>,
}

impl<F: Folder> Closed<F> {
    /// Nothing yet.
    #[must_use]
    pub fn new(readers: Readers, folder: F, random: Arc<dyn Random>) -> Self {
        Self {
            readers,
            folder,
            random,
            part: PART,
            open: BTreeMap::new(),
            list: Vec::new(),
        }
    }

    /// Takes one line of a table, with its end.
    ///
    /// # Errors
    /// `Form`, or why a full part could not be put away.
    pub fn line(&mut self, table: &str, line: &str) -> Result<(), ClosedFault> {
        let plain = |b: u8| b.is_ascii_lowercase() || b == b'_' || b == b'.';
        let fits = (1..=60).contains(&table.len())
            && table.bytes().all(plain)
            && !table.starts_with('.')
            && table != LIST
            && line.ends_with('\n')
            && line.len() <= LINE;
        if !fits {
            return Err(ClosedFault::Form);
        }
        let (_, content) = self.open.entry(table.to_owned()).or_default();
        if !content.is_empty() && content.len().saturating_add(line.len()) > self.part {
            self.put(table)?;
        }
        let (_, content) = self.open.entry(table.to_owned()).or_default();
        content.extend_from_slice(line.as_bytes());
        Ok(())
    }

    fn put(&mut self, table: &str) -> Result<(), ClosedFault> {
        let Some((number, content)) = self.open.get_mut(table) else {
            return Ok(());
        };
        *number = number.checked_add(1).ok_or(ClosedFault::Form)?;
        let content = std::mem::take(content);
        let name = format!("{table}.{number:04}");
        let size = content.len();
        let sha256 = hex(digest(&SHA256, &content).as_ref());
        self.list
            .push(format!("\"{name}\",\"{size}\",\"{sha256}\"\r\n"));
        let closed = self.readers.close(self.random.as_ref(), content)?;
        let kept = self.folder.put(&format!("{name}.p7m"), &closed);
        kept.then_some(()).ok_or(ClosedFault::Folder)
    }

    /// Puts away what is left, and last of all the list of every part with its size and hash.
    ///
    /// # Errors
    /// Why something could not be put away. Then nothing is complete.
    pub fn finish(mut self) -> Result<(), ClosedFault> {
        let tables: Vec<String> = self.open.keys().cloned().collect();
        for table in tables {
            self.put(&table)?;
        }
        let head = "\"part\",\"size\",\"sha256\"\r\n".to_owned();
        let list = [head, self.list.concat()].concat();
        let closed = self
            .readers
            .close(self.random.as_ref(), list.into_bytes())?;
        let kept = self.folder.put(&format!("{LIST}.p7m"), &closed);
        kept.then_some(()).ok_or(ClosedFault::Folder)
    }
}

fn hex(bytes: &[u8]) -> String {
    let nibbles = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    nibbles
        .filter_map(|nibble| char::from_digit(u32::from(nibble), 16))
        .collect()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::disallowed_types,
        reason = "a test fails loudly, and a program that knows nothing of this system opens the files"
    )]

    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::sync::Mutex;

    use kit_ids::SystemRandom;

    use super::*;

    /// Files in memory; it takes only so many.
    #[derive(Clone, Default)]
    struct Shelf(Arc<Mutex<Vec<File>>>, Option<usize>);

    type File = (String, Vec<u8>);

    impl Folder for Shelf {
        fn put(&mut self, name: &str, content: &[u8]) -> bool {
            let mut files = self.0.lock().unwrap();
            if self.1 == Some(files.len()) {
                return false;
            }
            files.push((name.to_owned(), content.to_vec()));
            true
        }
    }

    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let at = std::env::temp_dir().join(format!("closed-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&at).unwrap();
            Self(at)
        }

        fn run(&self, words: &str) -> Option<Vec<u8>> {
            let mut command = Command::new("openssl");
            let out = command.args(words.split(' ')).current_dir(&self.0);
            let out = out.output().unwrap();
            out.status.success().then_some(out.stdout)
        }

        /// A person with a key of this kind; the certificate as DER.
        fn person(&self, name: &str, kind: &str) -> Vec<u8> {
            self.run(&format!(
                "req -x509 -newkey {kind} -nodes -subj /CN={name} -days 2 -outform DER \
                 -keyout {name}.key -out {name}.crt"
            ))
            .unwrap();
            std::fs::read(self.0.join(format!("{name}.crt"))).unwrap()
        }

        /// What this person reads in the file with a program that knows nothing of this system.
        fn open(&self, name: &str, closed: &[u8]) -> Option<Vec<u8>> {
            std::fs::write(self.0.join("in.p7m"), closed).unwrap();
            self.run(&format!(
                "cms -decrypt -binary -inform DER -in in.p7m -inkey {name}.key -recip {name}.crt"
            ))
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all::<&Path>(&self.0);
        }
    }

    // Verifies: WAL-094.
    #[test]
    fn each_named_person_reads_every_part_with_a_common_program_and_nobody_else_does() {
        let home = Home::new("read");
        let certificates = vec![home.person("a", "rsa:3072"), home.person("b", "rsa:4096")];
        home.person("c", "rsa:3072");
        let shelf = Shelf::default();
        let mut closed = Closed::new(
            Readers::new(certificates).unwrap(),
            shelf.clone(),
            Arc::new(SystemRandom),
        );
        closed.part = 40;
        for n in 0..5 {
            closed
                .line("claims.csv", &format!("\"ደንበኛ {n}\"\r\n"))
                .unwrap();
        }
        closed.line("agents.csv", "\"agent\"\r\n").unwrap();
        closed.finish().unwrap();
        let files = shelf.0.lock().unwrap().clone();
        let names: Vec<&str> = files.iter().map(|(name, _)| name.as_str()).collect();
        let expected = [
            "claims.csv.0001.p7m",
            "claims.csv.0002.p7m",
            "agents.csv.0001.p7m",
            "claims.csv.0003.p7m",
            "contents.csv.p7m",
        ];
        assert_eq!(names, expected);
        for person in ["a", "b"] {
            let mut claims = Vec::new();
            let mut list = String::new();
            for (name, file) in &files {
                let plain = home.open(person, file).unwrap();
                if name.starts_with("claims") {
                    claims.extend(plain);
                } else if name.starts_with(LIST) {
                    list = String::from_utf8(plain).unwrap();
                }
            }
            let claims = String::from_utf8(claims).unwrap();
            assert_eq!(claims.lines().count(), 5);
            assert!(claims.starts_with("\"ደንበኛ 0\"\r\n"), "{claims}");
            assert_eq!(list.lines().count(), 5);
            assert!(list.contains("\"claims.csv.0003\""), "{list}");
        }
        let (_, one) = files.first().unwrap();
        assert!(home.open("c", one).is_none());
        // One bit that is changed on the way is noticed.
        let mut changed = one.clone();
        let at = changed.len().checked_sub(30).unwrap();
        *changed.get_mut(at).unwrap() ^= 1;
        assert!(home.open("a", &changed).is_none());
        assert!(!one.windows(5).any(|five| five == "ደን".as_bytes()));
    }

    #[test]
    fn a_pack_is_for_two_persons_or_more_with_good_keys() {
        let home = Home::new("keys");
        let (a, b) = (home.person("a", "rsa:3072"), home.person("b", "rsa:3072"));
        let weak = home.person("w", "rsa:2048");
        let other = home.person("e", "ec -pkeyopt ec_paramgen_curve:P-256");
        let refused = |all: Vec<Vec<u8>>| Readers::new(all).err();
        assert_eq!(refused(Vec::new()), Some(ClosedFault::Persons));
        assert_eq!(refused(vec![a.clone()]), Some(ClosedFault::Persons));
        let twice = vec![a.clone(), a.clone()];
        assert_eq!(refused(twice), Some(ClosedFault::Persons));
        for wrong in [weak, other, Vec::new(), b"no certificate".to_vec()] {
            let refused = refused(vec![a.clone(), wrong]);
            assert_eq!(refused, Some(ClosedFault::Certificate(1)));
        }
        assert_eq!(refused(vec![a, b]), None);
    }

    #[test]
    fn without_every_file_there_is_no_list_and_a_wrong_line_is_refused() {
        let home = Home::new("faults");
        let all = vec![home.person("a", "rsa:3072"), home.person("b", "rsa:3072")];
        let shelf = Shelf(Arc::default(), Some(1));
        let mut closed = Closed::new(
            Readers::new(all.clone()).unwrap(),
            shelf.clone(),
            Arc::new(SystemRandom),
        );
        for (table, line) in [
            ("../claims", "x\n"),
            (".x", "x\n"),
            (LIST, "x\n"),
            ("", "x\n"),
            ("claims.csv", "no end"),
        ] {
            assert_eq!(closed.line(table, line), Err(ClosedFault::Form), "{table}");
        }
        let long = format!("{}\n", "x".repeat(LINE));
        assert_eq!(closed.line("claims.csv", &long), Err(ClosedFault::Form));
        closed.line("a.csv", "x\n").unwrap();
        closed.line("b.csv", "x\n").unwrap();
        assert_eq!(closed.finish(), Err(ClosedFault::Folder));
        assert_eq!(shelf.0.lock().unwrap().len(), 1);
    }
}
