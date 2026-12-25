// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes the registers, the interface and the fake of every module that has a `.proto` file.
//!
//! `contract-gen <wallet folder> <image>` writes the files; with `--check` it only compares
//! them. The image is the output of `buf build` in JSON. Document and `.proto` file have to
//! name the same operations, callers, permissions and events; a difference is refused.
//!
//! `contract-gen --fakes <metadata>...` refuses a program that contains a fake. Each file is the
//! output of `cargo metadata` for one workspace.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

#[path = "contract-gen/access.rs"]
mod access;
#[path = "contract-gen/acts.rs"]
mod acts;
#[path = "contract-gen/agree.rs"]
mod agree;
#[path = "contract-gen/content.rs"]
mod content;
#[path = "contract-gen/document.rs"]
mod document;
#[path = "contract-gen/fakes.rs"]
mod fakes;
#[path = "contract-gen/fields.rs"]
mod fields;
#[path = "contract-gen/image.rs"]
mod image;
#[path = "contract-gen/library.rs"]
mod library;
#[path = "contract-gen/map.rs"]
mod map;
#[path = "contract-gen/operations.rs"]
mod operations;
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

fn interfaces(root: &Path, image: &Path, check: bool) -> Result<String, String> {
    let interfaces = image::read(&output::load(image)?)?;
    let map = map::Map::read(&output::load(&root.join("docs/module-map.md"))?)?;
    let proofs = "docs/contracts/proofs.md";
    let acts = acts::Acts::read(proofs, &output::load(&root.join(proofs))?)?;
    let mut files = Files::new();
    let mut purposes = Vec::new();
    for module in map.modules() {
        let file = format!("docs/modules/{}.md", module.name);
        let text = output::load(&root.join(&file))?;
        purposes.push(document::purposes(&module.package, &file, &text)?);
    }
    let mut declared = acts::Declared::default();
    // The module that holds an operation, and the full name of each that changes something.
    let mut changing = Vec::new();
    for interface in &interfaces {
        let home = document::home(&interface.module);
        let holder = home.map_or(interface.module.as_str(), |home| home.module);
        let file = format!("docs/modules/{holder}.md");
        let text = output::load(&root.join(&file))?;
        let document = match home {
            Some(home) => home.read(&file, &text, &map)?,
            None => document::read(&interface.module, &file, &text, &map)?,
        };
        agree::check(root, &document, interface)?;
        for own in &document.operations {
            let name = format!("{}.{}", document.package, own.name);
            access::check_passes(&name, &own.access, &map, &purposes)?;
        }
        for method in &interface.methods {
            if method.effect != kit_contract::Effect::Reads {
                let name = format!("{}.{}", document.package, method.name);
                changing.push((holder.to_owned(), name));
            }
        }
        registers::render(&document, &mut files)?;
        render::render(&document, interface, &mut files)?;
        for method in interface.methods.iter().filter(|m| !m.acts.is_empty()) {
            let name = format!("{}.{}", document.package, method.name);
            declared.add(name, method.acts.clone());
        }
    }
    library::render(&map, &purposes, &changing, &acts, &mut files)?;
    changing.sort();
    declared.check(&acts)?;
    declared.render(&mut files)?;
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

fn run(arguments: &[String]) -> Result<String, String> {
    match arguments {
        [flag, files @ ..] if flag == "--fakes" && !files.is_empty() => fakes::check(files),
        [root, image] => interfaces(Path::new(root), Path::new(image), false),
        [root, image, flag] if flag == "--check" => {
            interfaces(Path::new(root), Path::new(image), true)
        }
        _ => Err(
            "usage: contract-gen <wallet folder> <image> [--check] | --fakes <metadata>..."
                .to_owned(),
        ),
    }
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
