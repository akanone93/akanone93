// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which operations need two persons of the staff, in which class of `staff.md` §4.4, and with
//! which permissions the second person signs (`STF-027`, `STF-033`). The classes stand in the
//! table of sensitive actions of `operations.md`; an operation that is not in it has the class of
//! its approval.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use kit_contract::{Approval, Caller, Effect};

use crate::Files;
use crate::document::{Document, Grant};
use crate::fields::Message;
use crate::image::Interface;
use crate::tables::{rows, terms};

pub(crate) const DOCUMENT: &str = "docs/modules/operations.md";
const ACTIONS: [&str; 6] = [
    "Action",
    "Operation",
    "Prepares",
    "Approves",
    "Class",
    "Message",
];
/// Two persons.
const TWO: u8 = 2;
/// One person.
const ONE: u8 = 1;
/// Nobody: what only stops.
const STOPS: u8 = 0;
/// Types that JSON writes as a mark or as a number.
const PLAIN: [&str; 3] = ["bool", "u32", "i32"];
/// A share, whose one member is a number.
const SHARE: &str = "kit_money::Ppm";

#[derive(Default)]
pub(crate) struct Signing {
    /// The classes of the table, the lowest with two persons and the highest.
    classes: BTreeMap<String, (u8, u8)>,
    /// Every operation of the documents.
    known: BTreeSet<String>,
    /// The operations that need two persons, always or under a condition.
    two: BTreeSet<String>,
    /// The permissions that sign an operation.
    signs: BTreeMap<String, BTreeSet<String>>,
    /// The operations that one person signs.
    alone: BTreeSet<String>,
    /// The operations that only stop something.
    stops: BTreeSet<String>,
    /// The members of a request of staff that JSON does not write as a text.
    plain: BTreeMap<String, Vec<String>>,
}

/// The type inside `Option`, `Vec` or `Box`, and whether it is a list.
fn inner(kind: &str) -> (&str, bool) {
    let (mut kind, mut list) = (kind, false);
    while let Some((around, rest)) = kind.split_once('<') {
        list |= around.ends_with("Vec");
        kind = rest.strip_suffix('>').unwrap_or(rest);
    }
    (kind.strip_prefix("super::").unwrap_or(kind), list)
}

/// The members of a message that are marks or numbers, by their path in JSON. `*` stands for the
/// place in a list. A message inside itself is not followed.
fn plain(messages: &[Message], of: &str, path: &str, above: &[&str], found: &mut Vec<String>) {
    let Some(message) = messages.iter().find(|one| one.name == of) else {
        return;
    };
    for field in &message.fields {
        let (kind, list) = inner(&field.kind);
        let name = camel(&field.name);
        let path = format!("{path}{name}{}", if list { ".*" } else { "" });
        if PLAIN.contains(&kind) {
            found.push(path);
        } else if kind == SHARE {
            found.push(format!("{path}.value"));
        } else if !above.contains(&kind) {
            let above: Vec<&str> = above.iter().copied().chain([of]).collect();
            plain(messages, kind, &format!("{path}."), &above, found);
        }
    }
}

/// The name of a field in JSON.
fn camel(name: &str) -> String {
    let mut words = name.split('_');
    let mut out = words.next().unwrap_or_default().to_owned();
    for word in words {
        let mut letters = word.chars();
        out.extend(letters.next().map(|first| first.to_ascii_uppercase()));
        out.push_str(letters.as_str());
    }
    out
}

fn class(term: &str) -> Option<u8> {
    let digit = term.strip_prefix('S')?;
    digit.parse().ok().filter(|class| *class <= 4)
}

/// The operations of every clause that begins with "signs". A name without a package belongs to
/// the package before it, and words about kinds are no names.
fn signed(package: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    for clause in text.split(';').map(str::trim) {
        let Some(named) = clause
            .strip_prefix("Signs ")
            .or_else(|| clause.strip_prefix("signs "))
        else {
            continue;
        };
        let named = named.split(" for the kind").next().unwrap_or_default();
        let mut package = package.to_owned();
        for term in terms(named) {
            match term.split_once('.') {
                Some((of, _)) => {
                    of.clone_into(&mut package);
                    found.push(term);
                }
                None => found.push(format!("{package}.{term}")),
            }
        }
    }
    found
}

impl Signing {
    /// Reads the classes. A row without an operation is no row of the interfaces.
    pub(crate) fn read(text: &str) -> Result<Self, String> {
        let mut signing = Self::default();
        for row in rows(DOCUMENT, text, &ACTIONS)? {
            let classes: BTreeSet<u8> =
                terms(row.cell(4)).iter().filter_map(|t| class(t)).collect();
            let Some(highest) = classes.last().copied() else {
                return Err(format!("{DOCUMENT}:{}: no class", row.line));
            };
            if classes.contains(&STOPS) {
                let names = terms(row.cell(1)).into_iter().filter(|t| t.contains('.'));
                signing.stops.extend(names);
            }
            if classes.contains(&ONE) {
                let names = terms(row.cell(1)).into_iter().filter(|t| t.contains('.'));
                signing.alone.extend(names);
            }
            let Some(lowest) = classes.range(TWO..).next().copied() else {
                continue;
            };
            for name in terms(row.cell(1)).into_iter().filter(|t| t.contains('.')) {
                let held = signing.classes.entry(name).or_insert((lowest, highest));
                *held = (held.0.min(lowest), held.1.max(highest));
            }
        }
        Ok(signing)
    }

    /// Adds the operations and the permissions of one document.
    pub(crate) fn add(&mut self, document: &Document, interface: &Interface) {
        let package = &document.package;
        for operation in &document.operations {
            let name = format!("{package}.{}", operation.name);
            self.known.insert(name.clone());
            let mut staff = operation
                .access
                .iter()
                .filter(|a| a.caller == Caller::Staff);
            let mut methods = interface.methods.iter();
            let method = methods.find(|method| method.name == operation.name);
            let changes = method.is_some_and(|method| method.effect != Effect::Reads);
            if changes && staff.clone().next().is_some() {
                let request = format!("{}Request", operation.name);
                let mut found = Vec::new();
                plain(&interface.messages, &request, "", &[], &mut found);
                if !found.is_empty() {
                    found.sort();
                    self.plain.insert(name.clone(), found);
                }
            }
            let two = staff.any(|access| {
                let heavier = access.heavier.iter().flat_map(|(needs, _)| needs);
                let mut needs = access.needs.iter().chain(heavier);
                needs.any(|need| *need == Approval::FourEyes)
            });
            if two {
                self.two.insert(name);
            }
        }
        for Grant { name, text, .. } in &document.permissions {
            for operation in signed(package, text) {
                self.signs
                    .entry(operation)
                    .or_default()
                    .insert(name.clone());
            }
        }
    }

    /// The tables as `kit-contract` holds them. An operation that no interface has is refused,
    /// since a mistyped name would take away the right to sign or the class without a word.
    pub(crate) fn render(&self, files: &mut Files) -> Result<(), String> {
        let named = self
            .signs
            .keys()
            .chain(self.classes.keys())
            .chain(&self.alone)
            .chain(&self.stops);
        if let Some(name) = named.into_iter().find(|name| !self.known.contains(*name)) {
            return Err(format!("no module has the operation {name} that is signed"));
        }
        let mut out = String::from(
            "// SPDX-FileCopyrightText: 2026 Plux contributors\n\
             // SPDX-License-Identifier: LicenseRef-Wallet-Proprietary\n\n\
             // Generated by contract-gen from operations.md and the permissions. Do not edit.\n\n\
             //! The operations that persons of the staff sign.\n\n\
             /// Each operation with its lowest and its highest class of two persons (staff.md\n\
             /// §4.4) and the permissions with which the approving person signs; without one\n\
             /// any permission of the operation counts. Sorted.\n\
             #[rustfmt::skip]\n\
             pub const SIGNING: &[(&str, u8, u8, &[&str])] = &[\n",
        );
        let listed: BTreeSet<&String> = self.two.iter().chain(self.classes.keys()).collect();
        for name in listed {
            let (lowest, highest) = self.classes.get(name).copied().unwrap_or((TWO, TWO));
            let signs = self.signs.get(name).into_iter().flatten();
            let signs: Vec<&String> = signs.collect();
            writeln!(out, "    ({name:?}, {lowest}, {highest}, &{signs:?}),")
                .map_err(|e| e.to_string())?;
        }
        out.push_str(
            "];\n\n\
             /// The operations that one person signs (class `S1`), also where another direction\n\
             /// needs two. Sorted.\n\
             #[rustfmt::skip]\n\
             pub const SIGNING_ALONE: &[&str] = &[\n",
        );
        for name in &self.alone {
            writeln!(out, "    {name:?},").map_err(|e| e.to_string())?;
        }
        out.push_str(
            "];\n\n\
             /// The operations that only stop something and need no signature (class `S0`), with\n\
             /// those of which another direction needs one. Sorted.\n\
             #[rustfmt::skip]\n\
             pub const STOPPING: &[&str] = &[\n",
        );
        for name in &self.stops {
            writeln!(out, "    {name:?},").map_err(|e| e.to_string())?;
        }
        out.push_str(
            "];\n\n\
             /// The members of the requests with which staff change something that JSON writes as a\n\
             /// mark or as a number and the signed content as a text. `*` stands for the place in a list. Sorted.\n\
             #[rustfmt::skip]\n\
             pub const PLAIN_MEMBERS: &[(&str, &[&str])] = &[\n",
        );
        for (name, members) in &self.plain {
            writeln!(out, "    ({name:?}, &{members:?}),").map_err(|e| e.to_string())?;
        }
        out.push_str("];\n");
        files.insert("backend/kit/contract/src/signing.rs".to_owned(), out);
        Ok(())
    }
}

#[cfg(test)]
#[path = "signing_tests.rs"]
mod tests;
