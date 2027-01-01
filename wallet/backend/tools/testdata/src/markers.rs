// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The marker values of `testing.md` §4.3 and the search for them: each run plants them, and
//! afterwards none may stand in any place.

use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use crate::{Rng, account};

/// One planted value.
#[derive(Clone, PartialEq, Eq)]
pub struct Marker {
    /// What it is.
    pub kind: &'static str,
    /// The value.
    pub value: String,
    /// Whether it is a secret, which may stand nowhere at all; the others may stand sealed in
    /// the one module that keeps them.
    pub secret: bool,
}

/// The markers of a run. They are as long as to be found by chance nowhere.
#[must_use]
pub fn markers(seed: u64) -> Vec<Marker> {
    let mut rng = Rng::new(seed ^ 0x6d61_726b);
    let mut digits = |count: usize| -> String {
        let digit = || char::from_digit(u32::try_from(rng.below(10)).unwrap_or(0), 10);
        std::iter::repeat_with(digit)
            .flatten()
            .take(count)
            .collect()
    };
    let open = [
        ("name", format!("Zz-Probe-Name-{}", digits(6))),
        ("address", format!("Zz Probe Street {}", digits(6))),
        ("phone", format!("+9995{}", digits(8))),
        ("identity_number", format!("SIM99-{}", digits(8))),
        ("account", account(digits(12).parse().unwrap_or(0))),
    ];
    let secret = [
        ("one_time_code", digits(8)),
        ("recovery_value", format!("zzprobe{}", digits(16))),
        ("access_token", format!("zzprobetoken{}", digits(20))),
        ("card_number", "4000000000000002".to_owned()),
    ];
    let all = open.into_iter().map(|one| (one, false));
    let all = all.chain(secret.into_iter().map(|one| (one, true)));
    all.map(|((kind, value), secret)| Marker {
        kind,
        value,
        secret,
    })
    .collect()
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// What stays of this value in Base64 when it begins `before` bytes after a group of three: the
/// letters at both ends mix with the neighbours and are left out.
fn base64(value: &[u8], before: usize) -> Vec<u8> {
    let mut bytes = vec![0; before];
    bytes.extend(value);
    let mut out = Vec::new();
    for group in bytes.as_chunks::<3>().0 {
        let number = group.iter().fold(0_u32, |n, b| (n << 8) | u32::from(*b));
        for shift in [18_u32, 12, 6, 0] {
            let at = usize::try_from((number >> shift) & 63).unwrap_or(0);
            out.extend(BASE64.get(at));
        }
    }
    let skip = if before == 0 {
        0
    } else {
        before.saturating_add(1)
    };
    out.split_off(skip.min(out.len()))
}

/// The forms in which a value may hide: plain, in two bytes for each letter, with escaped signs,
/// in hexadecimal and in Base64 at each of its three places.
fn forms(value: &str) -> Vec<Vec<u8>> {
    let bytes = value.as_bytes();
    let digits = bytes.iter().flat_map(|b| [b >> 4, b & 15]);
    let hex: String = digits
        .filter_map(|d| char::from_digit(d.into(), 16))
        .collect();
    let wide = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let escaped = value.replace('+', "%2B").replace(' ', "%20");
    let mut forms = vec![
        bytes.to_vec(),
        wide,
        escaped.into_bytes(),
        hex.to_uppercase().into_bytes(),
        hex.into_bytes(),
    ];
    forms.extend((0..3).map(|before| base64(bytes, before)));
    forms.sort();
    forms.dedup();
    forms
}

fn holds(text: &[u8], form: &[u8]) -> bool {
    let Some((first, _)) = form.split_first() else {
        return false;
    };
    let mut rest = text;
    while let Some(at) = rest.iter().position(|byte| byte == first) {
        rest = rest.get(at..).unwrap_or_default();
        if rest.starts_with(form) {
            return true;
        }
        rest = rest.get(1..).unwrap_or_default();
    }
    false
}

/// The kinds of the markers that stand in these bytes, in any form.
#[must_use]
pub fn found(markers: &[Marker], text: &[u8]) -> Vec<&'static str> {
    let stands = |marker: &&Marker| forms(&marker.value).iter().any(|form| holds(text, form));
    markers.iter().filter(stands).map(|one| one.kind).collect()
}

const PART: usize = 1 << 20;
/// Longer than each form of each marker.
const OVERLAP: usize = 256;

/// The kinds in one file, which is read in parts that overlap.
fn in_file(markers: &[Marker], path: &Path) -> io::Result<Vec<&'static str>> {
    let mut file = fs::File::open(path)?;
    let (mut held, mut all) = (Vec::new(), Vec::new());
    loop {
        let limit = u64::try_from(PART).unwrap_or(u64::MAX);
        if file.by_ref().take(limit).read_to_end(&mut held)? == 0 {
            all.sort_unstable();
            all.dedup();
            return Ok(all);
        }
        all.extend(found(markers, &held));
        let keep = held.len().saturating_sub(OVERLAP);
        held.drain(..keep);
    }
}

/// Every file below this folder whose name or content holds a marker, with the kinds and never
/// with the value. A link is not followed.
///
/// # Errors
/// A file that cannot be read: what was not searched is not clean.
pub fn search(markers: &[Marker], folder: &Path) -> io::Result<Vec<(PathBuf, Vec<&'static str>)>> {
    let (mut open, mut hits) = (vec![folder.to_owned()], Vec::new());
    while let Some(at) = open.pop() {
        for entry in fs::read_dir(at)? {
            let entry = entry?;
            let (path, kind) = (entry.path(), entry.file_type()?);
            let mut kinds = found(markers, entry.file_name().as_encoded_bytes());
            if kind.is_dir() {
                open.push(path.clone());
            } else if kind.is_file() {
                kinds.extend(in_file(markers, &path)?);
            }
            if !kinds.is_empty() {
                hits.push((path, kinds));
            }
        }
    }
    hits.sort();
    Ok(hits)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    // Verifies: VER-023.
    #[test]
    fn a_marker_is_found_in_every_form_and_place() {
        let all = markers(7);
        assert!(all == markers(7));
        for marker in &all {
            let value = marker.value.as_bytes();
            let digits = value.iter().flat_map(|b| [b >> 4, b & 15]);
            let hex: String = digits
                .filter_map(|d| char::from_digit(d.into(), 16))
                .collect();
            for text in [marker.value.clone(), hex.to_uppercase(), hex] {
                let hidden = format!("before {text} after");
                let kinds = found(&all, hidden.as_bytes());
                assert!(kinds.contains(&marker.kind), "{}", marker.kind);
            }
            for before in 0..3_usize {
                let mut inner = vec![b'q'; before];
                inner.extend(value);
                inner.extend(b"qq");
                // The place in the group changes with what stands before.
                let whole = base64(&inner, 0);
                assert!(found(&all, &whole).contains(&marker.kind), "{before}");
            }
        }
        assert_eq!(found(&all, b"Zz-Probe and nothing else"), [""; 0]);
    }

    #[test]
    fn the_search_reads_names_and_long_files_and_reports_no_value() {
        let all = markers(8);
        let value = |kind: &str| all.iter().find(|m| m.kind == kind).unwrap().value.clone();
        let folder = std::env::temp_dir().join(format!("testdata-{}", std::process::id()));
        fs::create_dir_all(folder.join("deep")).unwrap();
        // The value lies across the end of a part.
        let mut long = vec![b'.'; PART.saturating_sub(4)];
        long.extend(value("identity_number").bytes());
        fs::write(folder.join("deep/long"), long).unwrap();
        fs::write(folder.join(value("account")), b"clean").unwrap();
        fs::write(folder.join("clean"), b"nothing").unwrap();
        let hits = search(&all, &folder).unwrap();
        fs::remove_dir_all(&folder).unwrap();
        let kinds: Vec<_> = hits.iter().flat_map(|hit| hit.1.clone()).collect();
        assert_eq!(hits.len(), 2);
        assert!(kinds.contains(&"identity_number") && kinds.contains(&"account"));
        assert!(search(&all, &folder).is_err(), "what is gone is not clean");
    }
}
