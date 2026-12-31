// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

use super::{Known, Operations, read};
use crate::map::Map;

const MAP: &str = "\
| Module | Prefix | Package and schema | Part | Errors `WLT-` | May call | Responsible for |
|---|---|---|---|---|---|---|
| [ledger](modules/ledger.md) | `LED` | `ledger` | `engine` | 1000–1049 | — | a |
| [movement](modules/movement.md) | `MOV` | `movement` | `engine` | 1100–1149 | ledger | b |
| [transfers](modules/transfers.md) | `TRF` | `transfer` | `service` | 1800–1849 | movement | c |
| [cards](modules/cards.md) | `CRD` | `card` | `service` | 1900–1949 | — | d |
";

fn known(module: &str, changes: bool, by_person: bool, named_passes: bool) -> Known {
    Known {
        module: module.to_owned(),
        changes,
        by_person,
        named_passes: Vec::from_iter(named_passes.then(|| "a.Pass".to_owned())),
    }
}

fn operations() -> Operations {
    let known = [
        ("transfer.Create", known("transfers", true, true, false)),
        ("transfer.Look", known("transfers", false, true, false)),
        ("transfer.Run", known("transfers", true, false, false)),
        ("movement.Submit", known("movement", true, true, false)),
        ("movement.Get", known("movement", false, true, false)),
        ("ledger.Post", known("ledger", true, false, false)),
        ("ledger.Named", known("ledger", true, false, true)),
        ("card.Freeze", known("cards", true, true, false)),
    ];
    known.map(|(name, one)| (name.to_owned(), one)).into()
}

fn check(text: &str) -> Result<usize, String> {
    let map = Map::read(MAP)?;
    let table = read("transfers", text, &operations(), &map)?;
    Ok(table.values().map(std::collections::BTreeSet::len).sum())
}

fn refused(text: &str, why: &str) {
    let fault = check(text).expect_err(text);
    assert!(fault.contains(why), "{text}: {fault}");
}

// Verifies: ARC-087.
#[test]
fn a_line_names_two_known_operations_that_change() {
    let sound = "# why\n\ntransfer.Create\tmovement.Submit\n";
    assert_eq!(check(sound), Ok(1));
    refused("transfer.Create movement.Submit", "tab");
    refused("transfer.Create\tmovement.Nothing", "unknown");
    refused("transfer.Nothing\tmovement.Submit", "unknown");
    refused("transfer.Look\tmovement.Submit", "changes nothing");
    refused("transfer.Create\tmovement.Get", "changes nothing");
    refused("transfer.Run\tmovement.Submit", "no person");
    refused("movement.Submit\tledger.Post", "another module first");
    refused("transfer.Create\ttransfer.Run", "no operation of another");
    let twice = "transfer.Create\tmovement.Submit\ntransfer.Create\tmovement.Submit\n";
    refused(twice, "twice");
}

// Verifies: ARC-087.
#[test]
fn a_third_module_stands_only_behind_a_line_to_the_second() {
    let through = "transfer.Create\tledger.Post\ntransfer.Create\tmovement.Submit\n";
    assert_eq!(check(through), Ok(2));
    refused("transfer.Create\tledger.Post\n", "does not let call");
    refused("transfer.Create\tcard.Freeze\n", "does not let call");
    let named = "transfer.Create\tmovement.Submit\ntransfer.Create\tledger.Named\n";
    refused(named, "names its passes");
}
