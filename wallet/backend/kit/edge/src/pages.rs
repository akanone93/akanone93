// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The pages of an origin: files that came with the release, read whole before the first request
//! and compared with the list of their hashes (`SCR-070`). Nothing else is ever served.

use std::collections::BTreeMap;
use std::path::Path;

use aws_lc_rs::digest::{SHA256, digest};
use kit_wire::public::Reply;

use crate::setup::hex;

/// The most files and the most bytes of one.
const MOST_FILES: usize = 2_000;
const LARGEST: usize = 8 << 20;

/// The types that pages have.
const TYPES: [(&str, &str); 8] = [
    ("html", "text/html; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("json", "application/json"),
    ("woff2", "font/woff2"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("ico", "image/x-icon"),
];

/// The files by their paths.
pub struct Pages {
    files: BTreeMap<String, (&'static str, Vec<u8>)>,
    policy: String,
}

/// A path that stays inside the folder and needs no decoding.
fn plain(path: &str) -> bool {
    let word = |part: &str| {
        let fits = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.');
        !part.is_empty() && !part.starts_with('.') && part.bytes().all(fits)
    };
    path.split('/').all(word)
}

fn kind(path: &str) -> Option<&'static str> {
    let (_, end) = path.rsplit_once('.')?;
    let mut all = TYPES.iter();
    all.find(|(name, _)| *name == end).map(|(_, kind)| *kind)
}

impl Pages {
    /// Reads the files that `<folder>/files` lists, one in each line as `<sha256> <path>`.
    /// `pictures` is the origin that shows files from outside (`SCR-061`), or empty. Nothing if
    /// a file is missing, differs from its hash, or has a type that pages do not have.
    #[must_use]
    pub fn read(folder: &Path, pictures: &str) -> Option<Self> {
        let text = std::fs::read_to_string(folder.join("files")).ok()?;
        let mut files = BTreeMap::new();
        for line in text.lines() {
            let (hash, path) = line.split_once(' ')?;
            let kind = kind(path).filter(|_| plain(path))?;
            let content = std::fs::read(folder.join(path)).ok()?;
            let same = digest(&SHA256, &content).as_ref() == hex(hash, 32)?;
            let fits = same && content.len() <= LARGEST && files.len() < MOST_FILES;
            let new = files.insert(format!("/{path}"), (kind, content)).is_none();
            (fits && new).then_some(())?;
        }
        files.contains_key("/index.html").then_some(())?;
        let fits = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.');
        let host = pictures.strip_prefix("https://");
        let own = host.is_some_and(|host| !host.is_empty() && host.bytes().all(fits));
        (pictures.is_empty() || own).then_some(())?;
        let policy = format!(
            "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; \
             img-src 'self' {pictures}; connect-src 'self'; base-uri 'none'; form-action 'none'; \
             frame-ancestors 'none'; require-trusted-types-for 'script'; trusted-types wallet"
        );
        Some(Self { files, policy })
    }

    /// The file of this path; `/` is the first page.
    #[must_use]
    pub fn get(&self, path: &str) -> Reply {
        let path = if path == "/" { "/index.html" } else { path };
        let Some((kind, content)) = self.files.get(path) else {
            return Reply::plain(404);
        };
        let headers = [
            ("content-type", *kind),
            ("content-security-policy", &self.policy),
            // A script or style without the hash in its page is not run.
            ("integrity-policy", "blocked-destinations=(script style)"),
            ("cross-origin-opener-policy", "same-origin"),
            ("cross-origin-resource-policy", "same-origin"),
            ("referrer-policy", "no-referrer"),
            (
                "permissions-policy",
                "camera=(), geolocation=(), microphone=(), payment=(), usb=()",
            ),
        ];
        let headers = headers.map(|(name, value)| (name.to_owned(), value.to_owned()));
        Reply {
            status: 200,
            headers: headers.to_vec(),
            body: content.clone(),
        }
    }
}
