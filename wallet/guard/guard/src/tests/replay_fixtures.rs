// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Rows that a test has put down without the ceremonies that make them. No such entry is read by
//! the program that is built.

use proofs::Instant;

use super::{Entry, Proven, Version, key};

pub(super) fn take(proven: &mut Proven, entry: &Entry) -> Option<()> {
    match entry.register.as_str() {
        "fixture_key" => {
            key(proven, entry)?;
            let (phone, public) = entry.proof::<(u64, Vec<u8>)>()?;
            let kind = if phone == 0 { "approval" } else { "phone" };
            let thumb = entry.name.split(' ').next()?;
            proven.fixtures.insert(thumb.to_owned(), (kind, public));
        }
        "fixture_release" => {
            let languages = vec!["en".to_owned()];
            let held = (languages, false);
            proven.releases.insert(entry.name.clone(), held);
        }
        _ => {
            let version = Version {
                content: entry.proof()?,
                effective: Instant::from_millis(0).ok()?,
                loosens: false,
                objected: false,
            };
            proven.policies.insert(1, version);
        }
    }
    Some(())
}
