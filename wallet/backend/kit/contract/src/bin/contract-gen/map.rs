// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The module map: the modules, the parts in which they run, and whom each may call.

use crate::tables::{cells, parts, terms, without_links};

/// Words with which a module may call every other one.
pub(crate) const EVERY: &str = "every module of the cell";

/// Words that bind such a module to the staff person who asks: it never calls as itself.
const WITH_PASS: &str = "only with the pass of the staff person";

/// Words before operations that a module may read beside its calls: they call nothing further,
/// so they are no calls of the order of dependency.
const ONE_READ: &str = "One read beside the calls: ";

/// A module that may be called.
#[derive(Debug)]
struct Call {
    module: String,
    note: Option<String>,
}

/// One row of the map.
#[derive(Debug)]
pub(crate) struct Module {
    pub(crate) name: String,
    pub(crate) package: String,
    /// The parts in which it runs.
    parts: Vec<String>,
    calls: Vec<Call>,
    /// The operations that it may read without calling the module.
    reads: Vec<String>,
    /// The words about calls to every module, if it has such a right.
    every: Option<String>,
}

/// A module that may call another one, with the limit that the map states.
#[derive(Debug)]
pub(crate) struct Neighbour {
    pub(crate) module: String,
    pub(crate) only: Option<String>,
    /// Whether it may call every module and therefore only read.
    pub(crate) reads: bool,
    /// Whether it calls only with the pass of a staff person.
    pub(crate) with_pass: bool,
}

/// All modules in the order of the map.
#[derive(Debug)]
pub(crate) struct Map(Vec<Module>);

fn module(header: &[String], row: &[String]) -> Option<Result<Module, String>> {
    let column = |name: &str| {
        let place = header.iter().position(|h| h.starts_with(name));
        place.and_then(|place| row.get(place)).map(String::as_str)
    };
    let (_, path) = column("Module")?.split_once("](modules/")?;
    let name = path.split_once(".md)")?.0.to_owned();
    let package = column("Package")?;
    let calls = column("May call")?;
    let noted = package.split_once("(part ").map(|(_, rest)| terms(rest));
    let parts = noted.or_else(|| column("Part").map(terms));
    let every = calls.starts_with(EVERY).then(|| without_links(calls));
    let own = terms(package).into_iter().next();
    let beside = calls
        .split(". ")
        .filter_map(|part| part.strip_prefix(ONE_READ));
    let reads = beside.flat_map(terms).collect();
    Some(match own {
        Some(package) => calls_of(calls).map(|calls| Module {
            name,
            package,
            parts: parts.unwrap_or_else(|| vec!["service".to_owned()]),
            calls,
            reads,
            every,
        }),
        None => Err(format!("docs/module-map.md: no package of {name}")),
    })
}

/// The modules of a cell; a sentence behind them is no name.
fn calls_of(cell: &str) -> Result<Vec<Call>, String> {
    let listed = cell.split(". ").next().unwrap_or_default();
    if listed.starts_with(EVERY) || ["—", ""].contains(&listed) {
        return Ok(Vec::new());
    }
    let one = |part: String| {
        let part = part.trim_start_matches("for upcoming items also ");
        let (name, note) = part.split_once(" (").unwrap_or((part, ""));
        let plain = |b: u8| b.is_ascii_lowercase() || b == b'-';
        if name.is_empty() || !name.bytes().all(plain) {
            return Err(format!("docs/module-map.md: {part} is no module"));
        }
        let note = without_links(note.trim_end_matches(')'));
        Ok(Call {
            module: name.to_owned(),
            note: Some(note).filter(|note| !note.is_empty()),
        })
    };
    parts(listed).into_iter().map(one).collect()
}

impl Module {
    /// The operations that it reads beside its calls.
    pub(crate) fn reads(&self) -> &[String] {
        &self.reads
    }

    /// The parts in which it runs, the first being its home.
    pub(crate) fn parts(&self) -> &[String] {
        &self.parts
    }
}

impl Map {
    /// Reads the map and refuses a call to a module that it does not hold.
    pub(crate) fn read(text: &str) -> Result<Self, String> {
        let mut header: Option<Vec<String>> = None;
        let mut all = Vec::new();
        for line in text.lines() {
            let Some(row) = cells(line) else {
                header = None;
                continue;
            };
            match &header {
                None => header = Some(row),
                Some(header) => all.extend(module(header, &row)),
            }
        }
        let all: Vec<Module> = all.into_iter().collect::<Result<_, _>>()?;
        let map = Self(all);
        let mut calls = map.0.iter().flat_map(|module| &module.calls);
        match calls.find(|call| map.module(&call.module).is_none()) {
            Some(call) => Err(format!("docs/module-map.md: no module {}", call.module)),
            None => Ok(map),
        }
    }

    /// All modules.
    pub(crate) fn modules(&self) -> &[Module] {
        &self.0
    }

    /// The module of this name.
    pub(crate) fn module(&self, name: &str) -> Option<&Module> {
        self.0.iter().find(|module| module.name == name)
    }

    /// The modules that run in this part.
    pub(crate) fn of_part(&self, part: &str) -> Vec<String> {
        let runs = |module: &&Module| module.parts.iter().any(|own| own == part);
        self.0.iter().filter(runs).map(|m| m.name.clone()).collect()
    }

    /// The modules whose interface this one may use.
    pub(crate) fn may_call(&self, module: &Module) -> Vec<String> {
        let calls = |other: &&Module| {
            other.name != module.name
                && (module.every.is_some() || module.calls.iter().any(|c| c.module == other.name))
        };
        self.0
            .iter()
            .filter(calls)
            .map(|m| m.name.clone())
            .collect()
    }

    /// Whether the map lets `from` read something of `module` without calling it.
    pub(crate) fn reads_of(&self, from: &str, module: &str) -> bool {
        let package = self.module(module).map(|m| format!("{}.", m.package));
        let reads = self.module(from).map(|m| m.reads.as_slice());
        let into = |read: &String| package.as_ref().is_some_and(|p| read.starts_with(p));
        reads.unwrap_or_default().iter().any(into)
    }

    /// The first module of `callers` that has none of these operations of `module` as a call or
    /// as a read of its own: a read beside the calls opens no other operation.
    pub(crate) fn beyond_reads(
        &self,
        module: &str,
        operations: &[String],
        callers: &[String],
    ) -> Option<String> {
        let called = self.callers(module);
        let only_reads = |from: &&String| {
            self.reads_of(from, module) && !called.iter().any(|c| c.module == **from)
        };
        let package = self.module(module).map(|m| m.package.as_str());
        let named = |from: &&String| {
            let reads = self.module(from).map(|m| m.reads.as_slice());
            operations.iter().all(|operation| {
                let full = package.map(|p| format!("{p}.{operation}"));
                full.is_some_and(|full| reads.unwrap_or_default().contains(&full))
            })
        };
        let mut limited = callers.iter().filter(only_reads);
        limited.find(|from| !named(from)).cloned()
    }

    /// The modules that may use the interface of this one.
    pub(crate) fn callers(&self, module: &str) -> Vec<Neighbour> {
        let others = self.0.iter().filter(|other| other.name != module);
        others
            .filter_map(|other| {
                let own = other.calls.iter().find(|call| call.module == module);
                let only = own.map(|call| call.note.clone());
                let only = only.or_else(|| other.every.clone().map(Some))?;
                Some(Neighbour {
                    module: other.name.clone(),
                    with_pass: only.as_ref().is_some_and(|note| note.contains(WITH_PASS)),
                    reads: own.is_none(),
                    only,
                })
            })
            .collect()
    }
}
