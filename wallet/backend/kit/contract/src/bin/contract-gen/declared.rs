// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Writes `kit/declared`: the declarations of every operation that a person can call, without
//! a module. The programs of the edge know them from there, because they hold no module
//! (`ARC-080`).

use std::fmt::Write as _;

use kit_contract::Caller;

use crate::Files;
use crate::document::{Document, Operation};
use crate::image::Interface;
use crate::library::variant;
use crate::operations;
use crate::render::HEAD;

const FOLDER: &str = "backend/kit/declared/src";

/// What stands in the list of all services.
#[derive(Default)]
pub(crate) struct Declared(Vec<One>);

struct One {
    module: String,
    service: String,
    constants: Vec<String>,
}

/// Whether a person calls it, in any role; the edge passes nothing else on.
fn by_a_person(operation: &Operation) -> bool {
    let programs = [Caller::System, Caller::Connector];
    let mut access = operation.access.iter();
    access.any(|one| !programs.contains(&one.caller))
}

impl Declared {
    /// Adds the file of one module. `home` is the module whose program serves it; an interface
    /// that is described with another one (`pin`) is none of the edge.
    pub(crate) fn add(
        &mut self,
        document: &Document,
        interface: &Interface,
        files: &mut Files,
    ) -> Result<(), String> {
        let own = |method: &str| {
            let mut all = document.operations.iter();
            all.any(|o| o.name == method && by_a_person(o))
        };
        let names = interface.methods.iter().map(|method| &method.name);
        let constants: Vec<String> = names
            .filter(|name| own(name))
            .map(|name| operations::constant(name))
            .collect();
        if constants.is_empty() {
            return Ok(());
        }
        let text = operations::file(document, interface, by_a_person);
        let text = text.map_err(|e| e.to_string())?;
        let module = document.module.replace('-', "_");
        files.insert(format!("{FOLDER}/{module}.rs"), text);
        self.0.push(One {
            module: document.module.clone(),
            service: interface.service.clone(),
            constants,
        });
        Ok(())
    }

    fn list(&self) -> Result<String, std::fmt::Error> {
        let mut out = HEAD.to_owned();
        writeln!(
            out,
            "\n//! Every operation that a person can call, by the module that serves it. The programs of the\n\
             //! edge know them from here, because they hold no module (`ARC-080`).\n"
        )?;
        for one in &self.0 {
            writeln!(out, "mod {};", one.module.replace('-', "_"))?;
        }
        writeln!(
            out,
            "\nuse kit_contract::{{Module, Operation}};\n\n\
             /// The interface of one module, as far as persons call it.\n\
             #[derive(Clone, Copy, Debug)]\n\
             pub struct Service {{\n    \
             /// The module.\n    \
             pub module: Module,\n    \
             /// The full name of the service on the wire.\n    \
             pub name: &'static str,\n    \
             /// Its operations.\n    \
             pub operations: &'static [Operation],\n\
             }}\n\n\
             /// Every service, in the order of the files of the interfaces.\n\
             #[rustfmt::skip]\n\
             pub const SERVICES: &[Service] = &["
        )?;
        for one in &self.0 {
            writeln!(
                out,
                "    Service {{\n        module: Module::{},\n        \
                 name: \"wallet.v1.{}\",\n        operations: &[",
                variant(&one.module),
                one.service
            )?;
            let module = one.module.replace('-', "_");
            for constant in &one.constants {
                writeln!(out, "            {module}::{constant},")?;
            }
            writeln!(out, "        ],\n    }},")?;
        }
        writeln!(out, "];")?;
        Ok(out)
    }

    pub(crate) fn render(&self, files: &mut Files) -> Result<(), String> {
        let text = self.list().map_err(|e| e.to_string())?;
        files.insert(format!("{FOLDER}/lib.rs"), text);
        Ok(())
    }
}
