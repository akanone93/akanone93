// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The files that one run of the program judges.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// Text files by their path from the root of the repository, with `/` as separator.
#[derive(Debug, Default)]
pub struct Tree {
    /// Path and content of every file that is read.
    pub files: BTreeMap<String, String>,
    /// Root on disk, used only to ask whether a linked file exists.
    pub root: Option<PathBuf>,
}

const SKIPPED: [&str; 6] = [
    "target",
    "node_modules",
    ".git",
    ".dart_tool",
    "build",
    "results",
];
/// Documents with faults on purpose; a run over the repository does not judge them.
const SAMPLES: &str = "wallet/backend/tools/reqcheck/tests/samples";
const READ: [&str; 12] = [
    "md", "rs", "ts", "tsx", "dart", "tla", "js", "mk", "proto", "json", "toml", "sh",
];

impl Tree {
    /// Reads every text file of a known kind under `wallet/` of `root`.
    ///
    /// # Errors
    /// Refuses a folder or a file of a known kind that cannot be read.
    pub fn load(root: &Path) -> io::Result<Self> {
        let mut tree = Self {
            files: BTreeMap::new(),
            root: Some(root.to_path_buf()),
        };
        tree.walk(root, "wallet")?;
        Ok(tree)
    }

    fn walk(&mut self, root: &Path, folder: &str) -> io::Result<()> {
        for entry in std::fs::read_dir(root.join(folder))? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = format!("{folder}/{name}");
            let kind = entry.file_type()?;
            if kind.is_dir() && !SKIPPED.contains(&name.as_str()) && path != SAMPLES {
                self.walk(root, &path)?;
            } else if kind.is_file() && is_read(&name) {
                let text = std::fs::read_to_string(entry.path())
                    .map_err(|e| io::Error::new(e.kind(), format!("{path}: {e}")))?;
                self.files.insert(path, text);
            }
        }
        Ok(())
    }

    /// Whether a file or folder of this path exists.
    #[must_use]
    pub fn exists(&self, path: &str) -> bool {
        let folder = format!("{path}/");
        self.files.contains_key(path)
            || self.files.keys().any(|k| k.starts_with(&folder))
            || self.root.as_ref().is_some_and(|r| r.join(path).exists())
    }

    /// The content of a file, read from disk if it was not loaded.
    #[must_use]
    pub fn text(&self, path: &str) -> Option<String> {
        match self.files.get(path) {
            Some(text) => Some(text.clone()),
            None => std::fs::read_to_string(self.root.as_ref()?.join(path)).ok(),
        }
    }
}

/// Whether the path ends in this extension, written as here.
#[must_use]
pub fn has_extension(path: &str, extension: &str) -> bool {
    Path::new(path).extension().is_some_and(|e| e == extension)
}

fn is_read(name: &str) -> bool {
    name == "Makefile"
        || name
            .rsplit_once('.')
            .is_some_and(|(_, e)| READ.contains(&e))
}
