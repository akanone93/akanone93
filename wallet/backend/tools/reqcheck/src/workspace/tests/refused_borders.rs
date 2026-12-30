// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Ways across the border between wallet system and platform, each refused.

use std::fs;
use std::path::{Path, PathBuf};

use crate::workspace::borders::{inside_findings, link_findings, outside_findings};
use crate::workspace::listing::list;

// Verifies: ARC-006.
#[test]
fn refuses_imports_and_dependencies_from_outside() {
    let samples = [
        ("backend/a.go", "\t\"github.com/x/plux3/wallet/proofs\""),
        (
            "studio/a.ts",
            "import { a } from '../../wallet/portal/kit';",
        ),
        ("apps/a.dart", "import 'package:superapp/superapp.dart';"),
        ("tools/a.rs", "#[path = \"../../wallet/proofs/src/lib.rs\"]"),
        ("x/Cargo.toml", "proofs = { path = \"../wallet/proofs\" }"),
        ("go.work", "\t./wallet/backend"),
        ("pubspec.yaml", "  - wallet/app/superapp"),
        ("apps/pubspec.yaml", "  superapp: any"),
    ];
    for (path, text) in samples {
        assert_eq!(outside_findings(path, text).len(), 1, "{path}: {text}");
    }
    for (path, text) in [
        ("Makefile", "include wallet/x.mk"),
        ("docs/a.md", "see ../wallet/README.md"),
        ("tools/a.go", "// see ../wallet/README.md"),
        ("tools/a.go", "skip := \"wallet/\""),
        ("studio/a.ts", "import { a } from './wallet-card';"),
        ("site/a.yaml", "icon: account_balance_wallet"),
        ("apps/a.yaml", "path: lib/wallet/a.dart"),
    ] {
        let findings = outside_findings(path, text);
        assert_eq!(findings, Vec::<String>::new(), "{path}: {text}");
    }
}

// Verifies: ARC-006.
#[test]
fn refuses_every_kind_of_file_and_import_from_outside() {
    for path in [
        "studio/a.jsx",
        "studio/a.mts",
        "studio/a.cts",
        "studio/a.cjs",
        "apps/a.vue",
        "apps/build.gradle",
        "apps/a",
    ] {
        let text = "\nimport a from \"../wallet/portal/kit\"";
        assert_eq!(outside_findings(path, text).len(), 1, "{path}");
    }
    for (path, text) in [
        ("tools/trial.go", "import \"github.com/x/plux3/wallet\""),
        ("studio/b.ts", "  #kit = import('../../wallet/portal/kit');"),
        ("studio/b.ts", "import a from `../wallet`;"),
        ("studio/b.ts", "/// <reference path=\"../wallet/a.d.ts\" />"),
        ("studio/b.ts", "import a from '@wallet/portal-kit';"),
        ("tools/c.go", "// #include \"../wallet/a.h\""),
        ("apps/build.gradle", "implementation files('wallet/a.jar')"),
        ("apps/settings.json", "\"${workspaceFolder}/wallet/portal\""),
        ("deploy/Dockerfile", "COPY wallet/backend /src"),
        ("scripts/a.sh", "# wallet/a"),
    ] {
        assert_eq!(outside_findings(path, text).len(), 1, "{path}: {text}");
    }
}

// Verifies: ARC-006.
#[test]
fn refuses_the_platform_past_its_published_form() {
    let kit = "wallet/portal/kit";
    let tops = ["backend", "docs", "packages", "schema", "studio", "wallet"];
    let found = |path: &str, text: &str| inside_findings(path, kit, text, &tops).len();
    let repository = format!("github.com/x/{}", "plux3");
    for text in [
        format!("import \"{repository}/backend/internal/signing\""),
        format!("a = {{ git = \"https://{repository}\" }}"),
        format!("a = {{ git = \"https://{repository}.git\" }}"),
        "import a from '../../../studio/src/a';".to_owned(),
        "import a from '../../../../../studio/src/a';".to_owned(),
        "  path: ../../../packages/plux_flutter".to_owned(),
        format!("import 'package:{}/src/sync.dart';", "plux_flutter"),
        "concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../../schema/a.json\")".to_owned(),
    ] {
        assert_eq!(found("wallet/portal/kit/a.ts", &text), 1, "{text}");
    }
    for text in [
        format!("import \"{repository}/wallet/plugins/a\""),
        "import a from '../operations/a';".to_owned(),
        "read('../../../docs/reference/a.json')".to_owned(),
        "import 'package:plux_flutter/plux_flutter.dart';".to_owned(),
        "  plux_flutter: ^1.0.0".to_owned(),
        "concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/../../..\")".to_owned(),
        "for a in 0..10 { [..] }".to_owned(),
        "serde = { path = \"../../../../outside\" }".to_owned(),
    ] {
        assert_eq!(found("wallet/portal/kit/a.ts", &text), 0, "{text}");
    }
    let document = "see ../../studio/README.md";
    assert_eq!(found("wallet/docs/a.md", document), 0);
}

/// A new repository in the folder for temporary files; the last value removes it at the end.
struct Repository(PathBuf);

impl Repository {
    #[expect(
        clippy::disallowed_types,
        reason = "the sample repository is made by git"
    )]
    fn git(&self, args: &[&str]) {
        let run = std::process::Command::new("git")
            .arg("-C")
            .arg(&self.0)
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()
            .unwrap();
        assert!(run.status.success(), "{args:?}");
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// Verifies: ARC-006, ARC-090.
#[test]
fn sees_every_file_that_git_holds_and_refuses_links() {
    let name = format!("reqcheck-listing-{}", std::process::id());
    let repository = Repository(std::env::temp_dir().join(name));
    repository.write(".gitignore", "build/\n");
    repository.git(&["init", "--quiet"]);
    repository.write("wallet/tools/build/Cargo.toml", "[package]\n");
    repository.write("wallet/other/build/ignored.rs", "");
    repository.write("wallet/new.rs", "");
    repository.git(&["add", "--force", "wallet/tools/build/Cargo.toml"]);
    let listing = list(&repository.0).unwrap();
    let expected = [
        ".gitignore",
        "wallet/new.rs",
        "wallet/tools/build/Cargo.toml",
    ];
    assert_eq!(listing.files, expected);
    assert_eq!(link_findings(&listing.others), Vec::<String>::new());

    std::os::unix::fs::symlink("wallet", repository.0.join("shared")).unwrap();
    let nested = Repository(repository.0.join("inner"));
    fs::create_dir(&nested.0).unwrap();
    nested.git(&["init", "--quiet"]);
    nested.write("a.rs", "");
    let others = list(&repository.0).unwrap().others;
    assert_eq!(others, ["inner", "shared"]);
    assert_eq!(link_findings(&others).len(), 2);
    assert!(list(Path::new("/nowhere")).is_err());
}
