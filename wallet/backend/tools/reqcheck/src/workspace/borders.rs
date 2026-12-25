// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The border between the wallet system and the plugin platform (`ARC-006`). Both live in one
//! repository; a path that is put together from pieces while a program runs is not seen here.

use crate::tree::has_extension;

/// Dart packages of the wallet system, by which outside code could import it.
const DART_PACKAGES: [&str; 1] = ["superapp"];

/// Source code, where the bare text `wallet/` is no import. Every other file outside, for example
/// a manifest, may not name a path into the wallet system at all.
const SOURCE_EXTENSIONS: [&str; 14] = [
    "rs", "go", "dart", "ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs", "proto", "kt",
    "swift",
];

/// Files outside that name the wallet system in order to check, license or build it.
const GATES: [&str; 7] = [
    ".github/dependabot.yml",
    ".github/workflows/",
    "LICENSES/",
    "Makefile",
    "REUSE.toml",
    "ci/affected.json",
    "mk/wallet",
];

/// Folders of the repository, outside `wallet/`, that its code may read: published documents.
const PUBLISHED: [&str; 1] = ["docs"];

fn is_document(path: &str) -> bool {
    path.starts_with("docs/") || path.starts_with("coordination/") || has_extension(path, "md")
}

/// Whether a sign continues a name in a path.
fn in_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.')
}

/// Findings for one file outside `wallet/`: each line that imports or depends on it (`ARC-006`).
/// Every kind of file is read, except documents and the gates of the wallet system itself.
#[must_use]
pub fn outside_findings(path: &str, text: &str) -> Vec<String> {
    let of_gate = GATES.iter().any(|gate| path.starts_with(gate));
    let mentioned = text.contains("wallet") || DART_PACKAGES.iter().any(|p| text.contains(p));
    if is_document(path) || of_gate || !mentioned {
        return Vec::new();
    }
    let extension = path.rsplit_once('.').map(|(_, extension)| extension);
    let source = extension.is_some_and(|e| SOURCE_EXTENSIONS.contains(&e));
    (1_usize..)
        .zip(text.lines())
        .filter(|(_, line)| !(source && is_comment(line)) && refers_to_wallet(line, source))
        .map(|(number, _)| format!("{path}:{number}: depends on the wallet system"))
        .collect()
}

/// A plain comment line of source code. `///`, `//go:` and `// #include` can have an effect.
fn is_comment(line: &str) -> bool {
    line.trim_start()
        .strip_prefix("// ")
        .is_some_and(|comment| !comment.trim_start().starts_with('#'))
}

fn refers_to_wallet(line: &str, source: bool) -> bool {
    let package = DART_PACKAGES.iter().any(|name| {
        line.contains(&format!("package:{name}/"))
            || !source && line.trim_start().starts_with(&format!("{name}:"))
    });
    package
        || places(line, "wallet").any(|(before, after)| {
            let folder = after.starts_with('/');
            let start = before.strip_suffix('/').unwrap_or(before);
            let path = before.ends_with("./") || before.ends_with("plux3/");
            let scope = folder && before.ends_with('@');
            let from_root = !source && folder && !start.ends_with(|c| in_name(c) || c == '/');
            !after.starts_with(in_name) && (path || scope || from_root)
        })
}

/// What stands before and after each occurrence of a word.
fn places<'a>(line: &'a str, word: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
    line.match_indices(word).filter_map(move |(start, _)| {
        let (before, rest) = line.split_at_checked(start)?;
        Some((before, rest.strip_prefix(word)?))
    })
}

/// Findings for one file of the wallet system, given with its path from the root of the
/// repository and the folder of its package: each line that uses the platform otherwise than
/// through a published package or document (`ARC-006`): by a path out of `wallet/`, by the name of
/// the repository, or by the inner files of a package. `tops` holds the names at the root of the
/// repository.
#[must_use]
pub fn inside_findings(path: &str, package: &str, text: &str, tops: &[&str]) -> Vec<String> {
    let own = ["wallet/docs/", "wallet/notes/", "wallet/test/reviews/"];
    if has_extension(path, "md") || own.iter().any(|folder| path.starts_with(folder)) {
        return Vec::new();
    }
    let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
    let closed = |top: &str| tops.contains(&top) && top != "wallet" && !PUBLISHED.contains(&top);
    let leaves = |line: &str| {
        let mut tops = paths_upwards(line, folder, package);
        tops.any(closed)
    };
    (1_usize..)
        .zip(text.lines())
        .filter(|(_, line)| leaves(line) || names_repository(line) || opens_package(line))
        .map(|(number, _)| format!("{path}:{number}: uses the platform past its published form"))
        .collect()
}

/// For each path in a line that goes upwards, the name at the root of the repository under which
/// it ends. A path that is joined to a package starts there, every other one beside its file.
fn paths_upwards<'a>(
    line: &'a str,
    folder: &'a str,
    package: &'a str,
) -> impl Iterator<Item = &'a str> {
    line.split(|c| !in_name(c) && !matches!(c, '/' | '@'))
        .filter(|token| token.split('/').any(|part| part == ".."))
        .filter_map(move |token| {
            let of_package = token.starts_with('/') || line.contains("CARGO_MANIFEST_DIR");
            let start = if of_package { package } else { folder };
            resolve(start, token).first().copied()
        })
}

/// The folders of a path from the root of the repository; it never goes above the root.
fn resolve<'a>(folder: &'a str, path: &'a str) -> Vec<&'a str> {
    let mut place = Vec::new();
    for part in folder.split('/').chain(path.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                place.pop();
            }
            name => place.push(name),
        }
    }
    place
}

fn names_repository(line: &str) -> bool {
    places(line, "plux3").any(|(before, after)| {
        let git = after.starts_with(".git");
        let own = after
            .strip_prefix("/wallet")
            .is_some_and(|rest| !rest.starts_with(in_name));
        before.ends_with('/') && (git || !own && !after.starts_with(in_name))
    })
}

fn opens_package(line: &str) -> bool {
    places(line, "package:plux_").any(|(_, after)| {
        let mut parts = after.split('/');
        parts.next().is_some() && parts.next() == Some("src")
    })
}

/// Findings for entries that are no plain files: a link or a foreign repository would lead past
/// every other check (`ARC-006`).
#[must_use]
pub fn link_findings(others: &[String]) -> Vec<String> {
    others
        .iter()
        .map(|path| format!("{path}: links and nested repositories are not permitted"))
        .collect()
}
