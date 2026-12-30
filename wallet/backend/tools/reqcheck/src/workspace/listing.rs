// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The files of the repository as git sees them: held, or new and not ignored.

use std::io;
use std::path::Path;

/// Entries of a repository, with paths from its root.
#[derive(Debug, Default)]
pub struct Listing {
    /// Plain files, sorted.
    pub files: Vec<String>,
    /// Links, and folders that are repositories of their own.
    pub others: Vec<String>,
}

/// Lists a repository. No name is left out, so a crate in a folder `build` is found once git
/// holds it.
///
/// # Errors
/// Refuses a folder that is no repository, and a machine without git.
#[expect(
    clippy::disallowed_types,
    reason = "a tool of the repository asks git; it is no part of a cell"
)]
pub fn list(root: &Path) -> io::Result<Listing> {
    let run = std::process::Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z", "--cached", "--others", "--exclude-standard"])
        // Set inside a git hook, where they can name another repository or a part of the files.
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()?;
    if !run.status.success() {
        return Err(io::Error::other("git cannot list the files"));
    }
    let mut listing = Listing::default();
    for name in String::from_utf8_lossy(&run.stdout).split_terminator('\0') {
        let kind = match root.join(name).symlink_metadata() {
            Ok(data) => data.file_type(),
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error),
        };
        if kind.is_file() {
            listing.files.push(name.to_owned());
        } else {
            listing.others.push(name.trim_end_matches('/').to_owned());
        }
    }
    listing.files.sort();
    listing.files.dedup();
    Ok(listing)
}
