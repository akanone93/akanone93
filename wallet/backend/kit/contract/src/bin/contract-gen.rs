// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the registers, the interface and the fake of every module that has a `.proto` file.
//!
//! `contract-gen <wallet folder> <image>` writes the files; with `--check` it only compares
//! them. The image is the output of `buf build` in JSON. Document and `.proto` file have to
//! name the same operations, callers, permissions and events; a difference is refused.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

#[path = "contract-gen/agree.rs"]
mod agree;
#[path = "contract-gen/document.rs"]
mod document;
#[path = "contract-gen/fakes.rs"]
mod fakes;
#[path = "contract-gen/image.rs"]
mod image;
#[path = "contract-gen/output.rs"]
mod output;
#[path = "contract-gen/registers.rs"]
mod registers;
#[path = "contract-gen/render.rs"]
mod render;
#[path = "contract-gen/tables.rs"]
mod tables;

/// Generated files by their path below the wallet folder.
type Files = BTreeMap<String, String>;

fn run(arguments: &[String]) -> Result<String, String> {
    let (root, image, check) = match arguments {
        [root, image] => (root, image, false),
        [root, image, flag] if flag == "--check" => (root, image, true),
        _ => return Err("usage: contract-gen <wallet folder> <image> [--check]".to_owned()),
    };
    let root = Path::new(root);
    let interfaces = image::read(&output::load(Path::new(image))?)?;
    let map = output::load(&root.join("docs/module-map.md"))?;
    let mut files = Files::new();
    for interface in &interfaces {
        let file = format!("docs/modules/{}.md", interface.module);
        let text = output::load(&root.join(&file))?;
        let document = document::read(&interface.module, &file, &text, &map)?;
        agree::check(root, &document, interface)?;
        registers::render(&document, &mut files)?;
        render::render(&document, interface, &mut files)?;
    }
    fakes::check(root)?;
    if check {
        output::check(root, &files)?;
    } else {
        output::write(root, &files)?;
    }
    Ok(format!(
        "{} files of {} modules",
        files.len(),
        interfaces.len()
    ))
}

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (text, code) = match run(&arguments) {
        Ok(summary) => (summary, ExitCode::SUCCESS),
        Err(fault) => (fault, ExitCode::FAILURE),
    };
    let _ignored = writeln!(std::io::stderr(), "contract-gen: {text}");
    code
}
