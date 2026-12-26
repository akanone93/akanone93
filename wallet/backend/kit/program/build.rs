// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Lists the migrations of this source tree, so that a program knows those it was built with.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use aws_lc_rs::digest::{SHA256, digest};

/// Where migrations stand, seen from this crate. `bootstrap.sql` has no number and is none.
const FOLDERS: [&str; 4] = [
    "../../migrations",
    "../request/migrations",
    "../record/migrations",
    "migrations",
];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for folder in FOLDERS {
        let folder = here.join(folder);
        println!("cargo::rerun-if-changed={}", folder.display());
        for entry in std::fs::read_dir(&folder)? {
            let path = entry?.path();
            let name = path.file_stem().and_then(|name| name.to_str());
            let number = name.and_then(|name| name.split_once('_'));
            let number = number.and_then(|(number, _)| number.parse::<i32>().ok());
            if let (Some(name), Some(number)) = (name, number) {
                found.push((number, name.to_owned(), path.clone()));
            }
        }
    }
    found.sort();
    let mut list = String::new();
    for (number, name, path) in found {
        write!(list, "{number} {name} ")?;
        for byte in digest(&SHA256, &std::fs::read(path)?).as_ref() {
            write!(list, "{byte:02x}")?;
        }
        list.push('\n');
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "cargo gives a build script its output folder only this way"
    )]
    let out = std::env::var_os("OUT_DIR").ok_or("no output folder")?;
    std::fs::write(Path::new(&out).join("migrations.txt"), list)?;
    Ok(())
}
