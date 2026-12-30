// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The master keys of persons, in the file `persons` of the folder of keys: one line
//! `<version> <64 hex>` for each version.

use std::collections::BTreeMap;
use std::path::Path;

use kit_program::part::hex;
use zeroize::Zeroizing;

/// The keys by version; nothing for a file of any other form.
pub(crate) fn masters(folder: &Path) -> Option<BTreeMap<i32, Zeroizing<[u8; 32]>>> {
    let text = Zeroizing::new(std::fs::read_to_string(folder.join("persons")).ok()?);
    let mut found = BTreeMap::new();
    for line in text.lines().filter(|line| !line.is_empty()) {
        let (version, value) = line.split_once(' ')?;
        let version = version.parse::<i32>().ok().filter(|version| *version > 0)?;
        let key = Zeroizing::new(<[u8; 32]>::try_from(hex(value)?).ok()?);
        if found.insert(version, key).is_some() {
            return None;
        }
    }
    (!found.is_empty()).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::masters;

    // Verifies: PTY-018.
    #[test]
    fn a_file_of_any_other_form_gives_no_key() {
        let folder = std::env::temp_dir().join(format!("persons-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let key = "0a".repeat(32);
        let write = |text: String| std::fs::write(folder.join("persons"), text).unwrap();
        write(format!("1 {key}\n2 {key}\n"));
        assert_eq!(masters(&folder).unwrap().len(), 2);
        for bad in [
            String::new(),
            format!("0 {key}\n"),
            format!("1 {key}\n1 {key}\n"),
            "1 0a\n".to_owned(),
            key.clone(),
        ] {
            write(bad);
            assert!(masters(&folder).is_none());
        }
    }
}
