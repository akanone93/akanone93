// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The settings of a program: one file, `name value` in each line, read once (`ARC-042`). What is
//! not known, not private or not complete stops the start.

use std::collections::BTreeMap;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

/// The bytes of a file that only the user of this program can read.
///
/// # Errors
/// The path, for a file that is missing, belongs to another user or is open to others.
pub fn private(path: &Path) -> Result<Vec<u8>, String> {
    let refused = || format!("not a private file: {}", path.display());
    let own = std::fs::metadata("/proc/self")
        .map_err(|_| refused())?
        .uid();
    let file = std::fs::metadata(path).map_err(|_| refused())?;
    if !file.is_file() || file.mode() & 0o077 != 0 || file.uid() != own {
        return Err(refused());
    }
    std::fs::read(path).map_err(|_| refused())
}

/// The values by their names. Every value must be taken.
pub struct Settings {
    folder: PathBuf,
    values: BTreeMap<String, Vec<String>>,
}

impl Settings {
    /// Reads the file.
    ///
    /// # Errors
    /// What is wrong with it, without a value.
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = String::from_utf8(private(path)?).map_err(|_| "settings: not UTF-8")?;
        let mut values: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let (name, value) = line
                .split_once(' ')
                .ok_or("settings: a line has no value")?;
            let held = values.entry(name.to_owned()).or_default();
            held.push(value.trim().to_owned());
        }
        let folder = path.parent().map_or_else(PathBuf::new, Path::to_owned);
        Ok(Self { folder, values })
    }

    /// Every line of a name; none if there is none.
    pub fn all(&mut self, name: &str) -> Vec<String> {
        self.values.remove(name).unwrap_or_default()
    }

    /// The one value of a name.
    ///
    /// # Errors
    /// The name, if it is missing or given twice.
    pub fn one(&mut self, name: &str) -> Result<String, String> {
        let mut all = self.all(name);
        match (all.pop(), all.is_empty()) {
            (Some(value), true) => Ok(value),
            _ => Err(format!("settings: {name} must stand once")),
        }
    }

    /// The one value, read by `read`.
    ///
    /// # Errors
    /// The name, if missing or not of its form.
    pub fn parsed<T>(
        &mut self,
        name: &str,
        read: impl FnOnce(&str) -> Option<T>,
    ) -> Result<T, String> {
        let value = self.one(name)?;
        read(&value).ok_or_else(|| format!("settings: {name} is invalid"))
    }

    /// A path, taken from the folder of the settings.
    #[must_use]
    pub fn path(&self, value: &str) -> PathBuf {
        self.folder.join(value)
    }

    /// Refuses names that nobody has taken.
    ///
    /// # Errors
    /// The first of them.
    pub fn done(self) -> Result<(), String> {
        match self.values.keys().next() {
            Some(name) => Err(format!("settings: unknown name {name}")),
            None => Ok(()),
        }
    }
}
