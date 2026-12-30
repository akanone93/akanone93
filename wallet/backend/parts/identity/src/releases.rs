// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The approved releases of the plugins, until the snapshot of `configuration` brings them: a
//! file that carries the signature of the release line beside it, as the country pack does.
//!
//! The first line is `wallet-releases.v1 <cell> <environment>`, so that neither the list of
//! another cell nor another signed file passes. Each further line is
//! `<digest> <language>[,<language>...]`.

use std::path::{Path, PathBuf};

use aws_lc_rs::signature::{ED25519, UnparsedPublicKey};
use kit_program::part::hex;
use proofs::{Release, Releases, Word as _};

/// Longer lists are not read.
const MAX_BYTES: usize = 64 * 1024;

/// Where the signature of this file stands.
pub(crate) fn signature(of: &Path) -> PathBuf {
    let mut name = of.as_os_str().to_owned();
    name.push(".sig");
    PathBuf::from(name)
}

/// The releases of this text; nothing unless the release line has signed exactly these bytes
/// for this cell and environment and every line can be read.
fn signed(bytes: &[u8], signature: &[u8], line_key: &[u8], scope: &str) -> Option<Vec<Release>> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let key = UnparsedPublicKey::new(&ED25519, line_key);
    key.verify(bytes, signature).ok()?;
    let mut lines = std::str::from_utf8(bytes)
        .ok()?
        .strip_suffix('\n')?
        .split('\n');
    if lines.next()?.strip_prefix("wallet-releases.v1 ")? != scope {
        return None;
    }
    let release = |line: &str| {
        let (digest, languages) = line.split_once(' ')?;
        let languages = languages
            .split(',')
            .map(|tag| proofs::Language::read(tag).ok());
        Some(Release {
            digest: proofs::Text::read(digest).ok()?,
            languages: languages.collect::<Option<_>>()?,
        })
    };
    let releases = lines.map(release).collect::<Option<Vec<_>>>()?;
    // Two entries for one release are refused.
    Releases::new(releases.clone()).ok()?;
    Some(releases)
}

/// The releases of the file, with the public key of the release line from the file
/// `release-line` in the folder of keys.
pub(crate) fn load(file: &Path, keys: &Path, cell: &str, env: &str) -> Option<Vec<Release>> {
    let line = |path: &Path| {
        let text = std::fs::read_to_string(path).ok()?;
        hex(text.strip_suffix('\n').unwrap_or(&text))
    };
    signed(
        &std::fs::read(file).ok()?,
        &line(&signature(file))?,
        &line(&keys.join("release-line"))?,
        &format!("{cell} {env}"),
    )
}

#[cfg(test)]
mod tests {
    use aws_lc_rs::signature::{Ed25519KeyPair, KeyPair as _};

    use super::*;

    const SCOPE: &str = "cel_01m8qedc00e008000000000001 test";

    fn taken(text: &str, signer: u8, trusted: u8) -> Option<usize> {
        let pair = |seed: u8| Ed25519KeyPair::from_seed_unchecked(&[seed; 32]).unwrap();
        let signature = pair(signer).sign(text.as_bytes());
        let key = pair(trusted).public_key().as_ref().to_vec();
        signed(text.as_bytes(), signature.as_ref(), &key, SCOPE).map(|list| list.len())
    }

    // Verifies: IDN-026.
    #[test]
    fn only_a_list_of_the_release_line_for_this_cell_counts() {
        let head = format!("wallet-releases.v1 {SCOPE}\n");
        let good = format!("{head}sha256:a en,am\nsha256:b en\n");
        assert_eq!(taken(&good, 1, 1), Some(2));
        assert_eq!(taken(&good, 2, 1), None, "another signer");
        assert_eq!(taken(&good.replace(" test", " live"), 1, 1), None);
        assert_eq!(taken("sha256:a en\n", 1, 1), None, "no head");
        assert_eq!(taken(&format!("{head}sha256:a\n"), 1, 1), None);
        assert_eq!(taken(&format!("{head}sha256:a EN\n"), 1, 1), None);
        let twice = format!("{head}sha256:a en\nsha256:a am\n");
        assert_eq!(taken(&twice, 1, 1), None);
        assert_eq!(taken(good.trim_end(), 1, 1), None, "cut off");
        assert_eq!(taken(&head, 1, 1), Some(0));
    }
}
