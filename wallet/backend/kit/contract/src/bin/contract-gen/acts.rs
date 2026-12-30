// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What a person confirms with each operation, over all modules (`contracts/proofs.md` §2.1).

use std::collections::BTreeMap;

use kit_contract::Value;
use serde_json::json;

use crate::Files;
use crate::tables::{rows, terms};

/// Stands for every act of a payment.
const PAYMENT: &str = "payment";

/// The act that names its subject and type.
const CHANGE: &str = "change";

/// The types of a row that a person is shown.
const TYPES: [&str; 11] = [
    "amount", "account", "phone", "date", "instant", "schedule", "percent", "number", "code",
    "name", "text",
];

/// The acts of the document.
#[derive(Debug)]
pub(crate) struct Acts {
    /// Those that follow from the movement type.
    pub(crate) payments: Vec<String>,
    /// All others.
    pub(crate) others: Vec<String>,
}

impl Acts {
    /// Reads the two tables of acts.
    pub(crate) fn read(file: &str, text: &str) -> Result<Self, String> {
        let named = |header: &[&str]| -> Result<Vec<String>, String> {
            let rows = rows(file, text, header)?;
            Ok(rows.iter().flat_map(|row| terms(row.cell(0))).collect())
        };
        let payments = named(&["`act`", "Movement types"])?;
        let others = named(&["`act`", "Used for", "Rows: `key` (`type`)", "USSD"])?;
        if payments.is_empty() || !others.iter().any(|act| act == CHANGE) {
            return Err(format!("{file}: the tables of acts have another header"));
        }
        Ok(Self { payments, others })
    }

    /// Why an act cannot be declared.
    fn fault(&self, act: &str) -> Option<String> {
        let known = |all: &[String]| all.iter().any(|known| known == act);
        if act == PAYMENT || known(&self.payments) || act != CHANGE && known(&self.others) {
            return None;
        }
        let mut words = act.split(':');
        let (change, subject, kind) = (words.next(), words.next(), words.next());
        if change != Some(CHANGE) || words.next().is_some() {
            return Some(format!("no act \"{act}\""));
        }
        let plain = |word: &str| {
            let mut bytes = word.bytes();
            !word.is_empty() && bytes.all(|b| b.is_ascii_lowercase() || b == b'_')
        };
        if !subject.is_some_and(plain) {
            return Some(format!(
                "\"{act}\": the subject is written in lower snake_case"
            ));
        }
        let known = kind.is_some_and(|kind| TYPES.contains(&kind));
        (!known).then(|| format!("\"{act}\": the type must be one of {}", TYPES.join(", ")))
    }
}

/// The operations of all modules with their acts.
#[derive(Debug, Default)]
pub(crate) struct Declared(Vec<(String, Vec<String>)>);

impl Declared {
    /// Adds an operation that a person approves.
    pub(crate) fn add(&mut self, operation: String, acts: Vec<String>) {
        self.0.push((operation, acts));
    }

    /// Refuses an unknown act, and a subject that two operations have.
    pub(crate) fn check(&self, acts: &Acts) -> Result<(), String> {
        let mut found = Vec::new();
        let mut subjects: BTreeMap<&str, &str> = BTreeMap::new();
        for (operation, own) in &self.0 {
            for act in own {
                found.extend(acts.fault(act).map(|fault| format!("{operation}: {fault}")));
                let subject = act.split(':').nth(1).unwrap_or_default();
                if subject.is_empty() {
                    continue;
                }
                if let Some(first) = subjects.insert(subject, operation) {
                    found.push(format!(
                        "{operation}: {first} has the subject {subject} too"
                    ));
                }
            }
        }
        if found.is_empty() {
            Ok(())
        } else {
            Err(found.join("\n"))
        }
    }

    /// Adds the register of all acts.
    pub(crate) fn render(&self, files: &mut Files) -> Result<(), String> {
        let mut all: Vec<&(String, Vec<String>)> = self.0.iter().collect();
        all.sort();
        let one = |(operation, acts): &&(String, Vec<String>)| json!({ "operation": operation, "acts": acts });
        let operations: Value = all.iter().map(one).collect();
        let register = json!({ "operations": operations });
        let text = serde_json::to_string_pretty(&register).map_err(|e| e.to_string())?;
        files.insert("registers/acts.json".to_owned(), text + "\n");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(all: &[(&str, &str)]) -> String {
        let acts = Acts {
            payments: vec!["payment_send".to_owned()],
            others: vec!["mandate".to_owned(), "change".to_owned()],
        };
        let mut declared = Declared::default();
        for (operation, act) in all {
            declared.add((*operation).to_owned(), vec![(*act).to_owned()]);
        }
        declared.check(&acts).err().unwrap_or_default()
    }

    // Verifies: ARC-036, PRF-001.
    #[test]
    fn only_acts_of_the_document_are_declared_and_a_subject_once() {
        for act in ["payment", "payment_send", "mandate", "change:phone:phone"] {
            assert_eq!(found(&[("note.Write", act)]), "", "{act}");
        }
        for (act, wanted) in [
            ("change", "lower snake_case"),
            ("chance:phone:phone", "no act"),
            ("change:phone:phone:more", "no act"),
            ("change:Phone:phone", "lower snake_case"),
            ("change::phone", "lower snake_case"),
            ("change:phone", "the type must be one of"),
            ("change:phone:thing", "the type must be one of"),
        ] {
            let fault = found(&[("note.Write", act)]);
            assert!(fault.contains(wanted), "{act}: {fault}");
        }
        assert_eq!(found(&[("a.A", "mandate"), ("b.B", "mandate")]), "");
        let twice = found(&[("a.A", "change:name:name"), ("b.B", "change:name:text")]);
        assert_eq!(twice, "b.B: a.A has the subject name too");
    }

    // Verifies: PRF-001.
    #[test]
    fn a_changed_table_of_acts_is_refused() {
        let text = "| `act` | Movement types |\n|---|---|\n| `cash_in`, `cash_out` | a |\n\n\
                    | `act` | Used for | Rows: `key` (`type`) | USSD |\n|---|---|---|---|\n\
                    | `change` | b | c | Yes |\n";
        let acts = Acts::read("p.md", text).map(|acts| (acts.payments, acts.others));
        let wanted = (
            vec!["cash_in".to_owned(), "cash_out".to_owned()],
            vec!["change".to_owned()],
        );
        assert_eq!(acts, Ok(wanted));
        assert!(Acts::read("p.md", &text.replace("Used for", "For")).is_err());
        assert!(Acts::read("p.md", &text.replace("Movement types", "Types")).is_err());
    }
}
