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

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use kit_contract::Caller;

#[path = "contract-gen/access.rs"]
mod access;
#[path = "contract-gen/acts.rs"]
mod acts;
#[path = "contract-gen/agree.rs"]
mod agree;
#[path = "contract-gen/calls.rs"]
mod calls;
#[path = "contract-gen/content.rs"]
mod content;
#[path = "contract-gen/declared.rs"]
mod declared;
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
#[path = "contract-gen/rights.rs"]
mod rights;
#[path = "contract-gen/signing.rs"]
mod signing;
#[path = "contract-gen/tables.rs"]
mod tables;

/// Generated files by their path below the wallet folder.
type Files = BTreeMap<String, String>;

/// What the register of calls has to know about the operations of one interface.
fn known(
    document: &document::Document,
    interface: &image::Interface,
    holder: &str,
    operations: &mut calls::Operations,
) {
    let programs = [Caller::System, Caller::Connector];
    for method in &interface.methods {
        let row = document.operations.iter().find(|o| o.name == method.name);
        let access = row.map_or(&[][..], |row| row.access.as_slice());
        let one = calls::Known {
            module: holder.to_owned(),
            changes: method.effect != kit_contract::Effect::Reads,
            by_person: access.iter().any(|a| !programs.contains(&a.caller)),
            named_passes: access.iter().flat_map(|a| a.passes.clone()).collect(),
        };
        operations.insert(format!("{}.{}", document.package, method.name), one);
    }
}

/// Reads every register of calls; a file that is named after no module is refused.
fn calls_table(
    root: &Path,
    map: &map::Map,
    operations: &calls::Operations,
    files: &mut Files,
) -> Result<(), String> {
    let folder = root.join("registers/calls");
    let mut table = calls::Table::new();
    for name in output::names(&folder) {
        let module = name.strip_suffix(".tsv");
        let Some(module) = module.filter(|m| map.module(m).is_some()) else {
            return Err(format!(
                "registers/calls/{name}: not the register of a module"
            ));
        };
        let text = output::load(&folder.join(&name))?;
        table.extend(calls::read(module, &text, operations, map)?);
    }
    let text = calls::render(&table, operations).map_err(|e| e.to_string())?;
    files.insert("backend/kit/contract/src/calls.rs".to_owned(), text);
    Ok(())
}

fn interfaces(root: &Path, image: &Path, check: bool) -> Result<String, String> {
    let interfaces = image::read(&output::load(image)?)?;
    let map = map::Map::read(&output::load(&root.join("docs/module-map.md"))?)?;
    let proofs = "docs/contracts/proofs.md";
    let acts = acts::Acts::read(proofs, &output::load(&root.join(proofs))?)?;
    let mut files = Files::new();
    let mut purposes = Vec::new();
    let mut texts = Vec::new();
    for module in map.modules() {
        let file = format!("docs/modules/{}.md", module.name);
        let text = output::load(&root.join(&file))?;
        purposes.push(document::purposes(&module.package, &file, &text)?);
        texts.push((&module.package, file, text));
    }
    let all: BTreeSet<&str> = purposes.iter().flatten().map(String::as_str).collect();
    let mut rights = Vec::new();
    for (package, file, text) in &texts {
        rights.extend(rights::read(package, file, text, &all)?);
    }
    let mut declared = acts::Declared::default();
    // The module that holds an operation, and the full name of each that changes something.
    let mut changing = Vec::new();
    let mut operations = calls::Operations::new();
    let mut edge = declared::Declared::default();
    let mut signing = signing::Signing::read(&output::load(&root.join(signing::DOCUMENT))?)?;
    for interface in &interfaces {
        let home = document::home(&interface.module);
        let holder = home.map_or(interface.module.as_str(), |home| home.module);
        let file = format!("docs/modules/{holder}.md");
        let text = output::load(&root.join(&file))?;
        let mut document = match home {
            Some(home) => home.read(&file, &text, &map)?,
            None => document::read(&interface.module, &file, &text, &map)?,
        };
        rights::add(&mut document, &rights);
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
        known(&document, interface, holder, &mut operations);
        signing.add(&document, interface);
        registers::render(&document, &mut files)?;
        render::render(&document, interface, &mut files)?;
        if home.is_none() {
            edge.add(&document, interface, &mut files)?;
        }
        for method in interface.methods.iter().filter(|m| !m.acts.is_empty()) {
            let name = format!("{}.{}", document.package, method.name);
            declared.add(name, method.acts.clone());
        }
    }
    library::render(&map, &purposes, &changing, &acts, &mut files)?;
    calls_table(root, &map, &operations, &mut files)?;
    changing.sort();
    declared.check(&acts)?;
    declared.render(&mut files)?;
    edge.render(&mut files)?;
    signing.render(&mut files)?;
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
