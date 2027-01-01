// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Ways to loosen lints and settings, each refused.

use super::expected::{DISALLOWED, LINTS};
use super::files;
use crate::workspace::exceptions::exception_findings;
use crate::workspace::libraries::{LISTS, library_findings};
use crate::workspace::manifests::{
    differing_lints, gate_findings, manifest_findings, membership_findings,
};
use crate::workspace::settings::{
    SHARED_SETTINGS, cargo_settings_findings, clippy_findings, settings_findings, unproven_findings,
};

const CRATE: &str = "[package]\nname = \"a\"\n[lints]\nworkspace = true\n";
const CLIPPY: &str = include_str!("../../../../../../clippy.toml");

// Verifies: ARC-090.
#[test]
fn refuses_a_crate_or_workspace_that_loosens_the_rules() {
    let own = "[package]\nname = \"a\"\n[lints.rust]\nunsafe_code = \"allow\"\n";
    assert_eq!(manifest_findings("a", own).len(), 1);
    let off = "[package]\n[lints]\n# workspace = true\n";
    assert_eq!(manifest_findings("b", off).len(), 1);
    let deny = "[workspace]\n[workspace.lints.rust]\nunsafe_code = \"deny\"\n";
    assert_eq!(manifest_findings("c", deny).len(), 1);
    assert_eq!(manifest_findings("d", "[workspace]\n").len(), 1);
    assert_eq!(manifest_findings("e", CRATE), Vec::<String>::new());
}

// Verifies: ARC-090.
#[test]
fn refuses_a_manifest_that_hides_its_form() {
    for text in [
        "[package] # identifiers\nname = \"a\"\n",
        "[ package ]\nname = \"a\"\n",
        "package.name = \"a\"\n",
        "package = { name = \"a\" }\n",
        "[package]\nname = \"\\u0061\"\n[lints]\nworkspace = true\n",
        "[lib]\nname = \"a\"\n",
    ] {
        assert_eq!(manifest_findings("a", text).len(), 1, "{text}");
    }
    for more in [
        "[patch.crates-io]\n",
        "[lib]\npath = \"tests/a.rs\"\n",
        "[[bin]]\npath = \"src/../tests/a.rs\"\n",
    ] {
        let text = format!("{CRATE}{more}");
        assert_eq!(manifest_findings("a", &text).len(), 1, "{text}");
    }
    let left_out = format!("[workspace]\nexclude = [\"kit/a\"]\n{LINTS}");
    assert_eq!(manifest_findings("a", &left_out).len(), 1);
}

// Verifies: ARC-090.
#[test]
fn refuses_code_that_no_gate_compiles() {
    let backend = format!("[workspace]\nmembers = [\"kit/*\", \"tools/a\"]\n{LINTS}");
    let member = |path| membership_findings(&files(&[("backend/Cargo.toml", &backend), path]));
    assert_eq!(
        member(("backend/kit/a/Cargo.toml", CRATE)),
        Vec::<String>::new()
    );
    assert_eq!(
        member(("backend/tools/a/Cargo.toml", CRATE)),
        Vec::<String>::new()
    );
    for path in [
        "backend/modules/ledger/Cargo.toml",
        "backend/tools/build/Cargo.toml",
        "backend/kit/a/b/Cargo.toml",
        "backend/kit/Cargo.toml",
        "connectors/x/Cargo.toml",
        "guard/Cargo.toml",
    ] {
        assert_eq!(member((path, CRATE)).len(), 1, "{path}");
    }
    assert_eq!(member(("connectors/x/Cargo.toml", &backend)).len(), 1);
    // A workspace may name crates beside itself, and then only those.
    let beside = backend.replace("\"kit/*\"", "\"../connectors/*\"");
    let member = |path| membership_findings(&files(&[("backend/Cargo.toml", &beside), path]));
    for (path, wrong) in [
        ("connectors/x/Cargo.toml", 0),
        ("connectors/x/y/Cargo.toml", 1),
        ("guard/Cargo.toml", 1),
        ("backend/connectors/x/Cargo.toml", 1),
    ] {
        assert_eq!(member((path, CRATE)).len(), wrong, "{path}");
    }
    let member = |path| membership_findings(&files(&[("backend/Cargo.toml", &backend), path]));
    assert_eq!(member(("backend/kit/a/Cargo.toml", &backend)).len(), 1);
}

// Verifies: ARC-090.
// Verifies: QLT-052.
#[test]
fn refuses_gates_that_leave_a_workspace_out() {
    let line = "WALLET_WORKSPACES := wallet/proofs wallet/backend wallet/guard wallet/watch wallet/recovery";
    let used = "for ws in $(WALLET_WORKSPACES); do x=1; done";
    let good = format!("{line}\n{used}\n");
    assert_eq!(gate_findings(&good), Vec::<String>::new());
    let shorter = good.replace(" wallet/guard", "");
    let again = format!("{good}override WALLET_WORKSPACES = wallet/proofs\n");
    for text in [shorter.as_str(), again.as_str(), ""] {
        assert_eq!(gate_findings(text).len(), 1, "{text}");
    }
}

// Verifies: ARC-090, QLT-051.
#[test]
fn refuses_settings_of_cargo() {
    let flags = "[build]\nrustflags = [\"--cap-lints=allow\"]\n";
    for path in [
        "wallet/.cargo/config.toml",
        "wallet/backend/kit/ids/.cargo/config",
        ".cargo/config.toml",
    ] {
        assert_eq!(cargo_settings_findings(path, flags).len(), 1, "{path}");
        assert_eq!(cargo_settings_findings(path, "?").len(), 1, "{path}");
        assert_eq!(
            cargo_settings_findings(path, "# none\n"),
            Vec::<String>::new()
        );
    }
}

// Verifies: ARC-090.
#[test]
fn refuses_a_library_that_stands_in_no_list() {
    let entry = |name: &str| {
        format!("[[package]]\nname = \"{name}\"\nversion = \"1.0.0\"\nsource = \"registry\"\n")
    };
    let lock = format!(
        "{}{}[[package]]\nname = \"own\"\nversion = \"0.0.0\"\n",
        entry("a"),
        entry("b")
    );
    let locks = files(&[("backend/Cargo.lock", &lock)]);
    let [(approved, _), (known, _)] = LISTS;
    let both = files(&[
        (approved, "[libraries]\na = 1\n"),
        (known, "[crates]\nb = 1\n"),
    ]);
    assert_eq!(library_findings(&locks, &both), Vec::<String>::new());
    let short = files(&[(approved, "[libraries]\na = 1\n"), (known, "[crates]\n")]);
    assert_eq!(library_findings(&locks, &short).len(), 1);
    let missing = library_findings(&locks, &[]);
    assert_eq!(missing.iter().filter(|f| f.contains("missing")).count(), 2);
    let unread = files(&[("backend/Cargo.lock", "?")]);
    assert_eq!(library_findings(&unread, &both).len(), 1);
}

// Verifies: QLT-051.
#[test]
fn refuses_missing_overriding_or_differing_settings() {
    let mut paths: Vec<String> = SHARED_SETTINGS.map(str::to_owned).to_vec();
    paths.push("backend/clippy.toml".to_owned());
    paths.push("guard/.rustfmt.toml".to_owned());
    assert_eq!(settings_findings(&paths).len(), 2);
    assert_eq!(settings_findings(&[]).len(), 3);
    let strict = format!("[workspace]\n{LINTS}");
    let loose = strict.replace("panic = \"deny\"", "panic = \"warn\"");
    let less = strict.replace("float_arithmetic = \"deny\"\n", "");
    let more = format!("{strict}too_many_lines = \"allow\"\n");
    let all = files(&[("a", &strict), ("b", &loose), ("c", &less), ("d", &more)]);
    assert_eq!(differing_lints(&all, LINTS).len(), 3);
    assert_eq!(
        differing_lints(&files(&[("b", &less), ("c", &less)]), LINTS).len(),
        2
    );
    assert_eq!(differing_lints(&[], LINTS).len(), 1);
}

// Verifies: QLT-051.
#[test]
fn refuses_a_shorter_or_changed_list_of_disallowed_paths() {
    assert_eq!(clippy_findings("", &DISALLOWED).len(), DISALLOWED.len());
    let line = |path: &str| {
        let has = |line: &&str| line.contains(&format!("\"{path}\""));
        CLIPPY.lines().find(has).unwrap()
    };
    let exit = line("std::process::exit");
    let spawn = line("tokio::spawn");
    for (old, new) in [
        (exit, String::new()),
        (exit, exit.replace("exit", "exits")),
        (exit, exit.replace(" },", ", allow-invalid = true },")),
        (exit, format!("{exit}\n{exit}")),
        (
            spawn,
            spawn.replace(
                "start tasks through kit jobs, which keeps and ends them",
                "",
            ),
        ),
        ("allow-expect-in-tests", "allow-panic-in-tests".to_owned()),
    ] {
        let text = CLIPPY.replace(old, &new);
        assert_ne!(
            clippy_findings(&text, &DISALLOWED),
            Vec::<String>::new(),
            "{new}"
        );
    }
}

// Verifies: QLT-051.
#[test]
fn refuses_a_disallowed_path_that_nobody_has_seen_to_work() {
    let lock = |version: &str| {
        let text = format!(
            "[[package]]\nname = \"tokio\"\nversion = \"{version}\"\nsource = \"registry\"\n"
        );
        files(&[("backend/Cargo.lock", &text)])
    };
    let none = files(&[("a", CRATE)]);
    let own = files(&[("a", "[dev-dependencies]\ntokio = \"2\"\n")]);
    let renamed = files(&[(
        "a",
        "[target.'cfg(unix)'.dependencies]\nt = { package = \"tokio\", version = \"2\" }\n",
    )]);
    let entries = DISALLOWED.iter().filter(|e| e.path.starts_with("tokio::"));
    let entries = entries.count();
    assert_eq!(
        unproven_findings(&DISALLOWED, &own, &lock("1.9.0")),
        Vec::<String>::new()
    );
    assert_eq!(
        unproven_findings(&DISALLOWED, &none, &lock("2.0.0")),
        Vec::<String>::new()
    );
    assert_eq!(
        unproven_findings(&DISALLOWED, &own, &lock("2.0.0")).len(),
        entries
    );
    assert_eq!(
        unproven_findings(&DISALLOWED, &renamed, &lock("11.0.0")).len(),
        entries
    );
}

/// The number of findings for one file.
fn faults(path: &str, text: &str) -> usize {
    exception_findings(&files(&[(path, text)])).len()
}

// Verifies: QLT-051.
#[test]
fn refuses_an_exception_without_reason_or_on_more_than_an_item() {
    for text in [
        "#![allow(clippy::unwrap_used, clippy::as_conversions)]",
        "#![allow(clippy::unwrap_used, reason = \"short\")]",
        "#![expect(clippy::unwrap_used, reason = \"short\")]",
        "#[allow(clippy::unwrap_used)]\nfn a() {}",
        "#[allow(clippy::unwrap_used, reason = \"short\")]\nfn a() {}",
        "#[expect(clippy::unwrap_used)]\nfn a() {}",
        "#[expect(clippy::unwrap_used, reason = \" \")]\nfn a() {}",
        "#[ /* a */ allow\n(clippy::panic)]\nfn a() {}",
        "#[cfg_attr(not(test), allow(clippy::panic))]\nfn a() {}",
        "#[expect(clippy::panic, reason = \"short\")]\npub(crate) mod a {}",
        "#[expect(missing_docs, reason = \"short\")]\nmod a;",
        "#[cfg(test)]\nmod tests { fn a() { {} } }\n#[allow(clippy::panic)]\nfn b() {}",
        "#[cfg(not(test))]\nmod a { #![allow(clippy::panic)] }",
        "#[path = \"../tests/a.rs\"]\nmod a;",
        "include!(\"a.txt\");",
    ] {
        assert_eq!(faults("backend/kit/a/src/lib.rs", text), 1, "{text}");
        assert_eq!(faults("backend/kit/a/src/tests/b.rs", text), 1, "{text}");
    }
    for text in [
        "#[expect(clippy::panic, reason = \"the one place\")]\nfn a() {}",
        "#[expect(non_snake_case, reason = \"names of columns\")]\nmod a {}",
        "#[cfg(test)]\nmod tests {\n#![allow(clippy::unwrap_used, clippy::panic)]\n}",
        "// #[allow(clippy::panic)]\nconst A: &str = \"#![allow(clippy::panic)]\";",
    ] {
        assert_eq!(faults("backend/kit/a/src/lib.rs", text), 0, "{text}");
    }
}

// Verifies: QLT-051.
#[test]
fn only_real_tests_and_generated_code_have_other_rules() {
    let usual = "#![allow(clippy::unwrap_used, dead_code)]";
    assert_eq!(faults("backend/kit/a/tests/b.rs", usual), 0);
    assert_eq!(
        faults("backend/kit/a/tests/b.rs", "#![allow(clippy::all)]"),
        1
    );
    let reason = "#![allow(clippy::all, reason = \"a server\")]";
    assert_eq!(faults("backend/kit/a/tests/b.rs", reason), 0);
    let source = "backend/kit/a/src/b.rs";
    let other = "#[path = \"c.rs\"]\nmod c;";
    let pair = |path| exception_findings(&files(&[(source, other), (path, "fn a() {}")]));
    assert_eq!(pair("backend/kit/a/src/c.rs").len(), 0);
    assert_eq!(pair("backend/kit/a/src/c.txt").len(), 1);
    let declared = |text| {
        exception_findings(&files(&[
            (source, text),
            ("backend/kit/a/src/b/c.rs", usual),
        ]))
    };
    assert_eq!(declared("#[cfg(test)]\nmod c;").len(), 0);
    assert_eq!(declared("mod c;").len(), 1);
    assert_eq!(declared("#[cfg(test)]\nmod d;").len(), 1);
    let nested = files(&[
        (source, "#[cfg(test)]\n#[path = \"b_tests.rs\"]\nmod c;"),
        ("backend/kit/a/src/b_tests.rs", "mod d;"),
        ("backend/kit/a/src/b_tests/d.rs", usual),
    ]);
    assert_eq!(exception_findings(&nested), Vec::<String>::new());
    let generated =
        "#[allow(clippy::all, reason = \"x\")]\n#[path = \"gen/messages/mod.rs\"]\nmod a;";
    assert_eq!(faults("backend/kit/proto/src/lib.rs", generated), 0);
    assert_eq!(
        faults("backend/kit/proto/src/gen/a.rs", "#[allow(clippy::all)]"),
        0
    );
    assert_eq!(faults("backend/kit/a/src/lib.rs", generated), 2);
    let around = generated.replace("gen/", "gen/../");
    assert_eq!(faults("backend/kit/proto/src/lib.rs", &around), 2);
}
