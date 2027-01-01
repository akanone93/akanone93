// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The keys that an agent of the installation keeps current in a folder, as it does for the
//! certificates: the program itself can write nothing (`SCR-045`).

use std::path::PathBuf;

use api::{KeyService, Material, PublishedKeys};
use kit_edge::setup::hex;
use kit_ids::Instant;
use zeroize::Zeroizing;

/// The most files that are read.
const MOST: usize = 8;

/// The channel keys (K-02): one file for each, named `<instant in milliseconds>`, with the
/// lines `private <64 hex>` and `public <130 hex>`. The agent makes the next one and destroys
/// those that have ended; a program that finds none has none to publish and opens nothing.
pub(crate) struct ChannelFolder(pub(crate) PathBuf);

fn material(name: &str, text: &str) -> Option<Material> {
    let mut lines = text.lines();
    let (private, public) = (lines.next()?, lines.next()?);
    lines.next().is_none().then_some(())?;
    Some(Material {
        created: name.parse().ok().filter(|created| *created > 0)?,
        private: Zeroizing::new(hex(private.strip_prefix("private ")?, 32)?),
        public: hex(public.strip_prefix("public ")?, 65)?,
    })
}

impl KeyService for ChannelFolder {
    fn make(&self, _: Instant) -> Option<Material> {
        None
    }

    fn kept(&self) -> Option<Vec<Material>> {
        let mut all = Vec::new();
        for entry in std::fs::read_dir(&self.0).ok()? {
            let entry = entry.ok()?;
            let name = entry.file_name().into_string().ok()?;
            // A file that is being written has another name until it is whole.
            if name.parse::<i64>().is_err() {
                continue;
            }
            let text = Zeroizing::new(std::fs::read_to_string(entry.path()).ok()?);
            all.push(material(&name, &text)?);
            (all.len() <= MOST).then_some(())?;
        }
        Some(all)
    }

    /// Only the agent destroys; the key is out of the memory in every case.
    fn destroy(&self, _: [u8; 8]) -> bool {
        false
    }

    /// The document of the keys is signed and numbered outside this program (K-01).
    fn next_number(&self) -> Option<u64> {
        None
    }
}

/// The published key set of the platform, which the agent fetches from its registered address.
pub(crate) struct PlatformFile(pub(crate) PathBuf);

impl PublishedKeys for PlatformFile {
    fn fetch(&self) -> impl Future<Output = Option<Vec<u8>>> + Send {
        std::future::ready(std::fs::read(&self.0).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_read_whole_or_not_at_all() {
        let (private, public) = ("ab".repeat(32), "04".repeat(65));
        let good = format!("private {private}\npublic {public}\n");
        let key = material("1800000000000", &good);
        assert!(key.is_some_and(|key| key.created == 1_800_000_000_000 && key.public.len() == 65));
        for (name, text) in [
            ("0", good.clone()),
            ("-5", good.clone()),
            ("1", format!("private {private}\n")),
            ("1", format!("public {public}\nprivate {private}\n")),
            ("1", format!("{good}more\n")),
            ("1", format!("private ab\npublic {public}\n")),
            (
                "1",
                format!("private {private}\npublic {}\n", "0g".repeat(65)),
            ),
        ] {
            assert!(material(name, &text).is_none(), "{name}: {text}");
        }
    }
}
