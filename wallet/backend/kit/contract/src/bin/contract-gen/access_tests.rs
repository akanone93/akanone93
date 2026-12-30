// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! How the columns `Caller` and `Approval` are read, and what is refused in them.

#![allow(clippy::unwrap_used)]

use kit_contract::{Approval as A, Caller};

use super::{Access, read};
use crate::map::Map;

const MAP: &str = "\
| Module | Prefix | Package and schema | Part | May call | For |
|---|---|---|---|---|---|
| [notes](modules/notes.md) | `NOT` | `note` | `engine` | — | Notes |
| [movement](modules/movement.md) | `MOV` | `movement` | `engine` | notes, pay-outs | Money |
| [pay-outs](modules/pay-outs.md) | `PAY` | `payout` | `gate` | — | Out |

| Module | Prefix | Package and schema | May call | For |
|---|---|---|---|---|
| [cards](modules/cards.md) | `CRD` | `card` | notes (only `Get`); for upcoming items also pay-outs. It ends one day, or later | Cards |
| [operations](modules/operations.md) | `OPS` | `ops` (part `staff`) | every module of the cell, only with the pass of the staff person who asks | Staff |
| [reporting](modules/reporting.md) | `RPT` | `report` (part `staff`) | every module of the cell, only totals | Reports |
";

fn row(callers: &str, approvals: &str) -> Result<Vec<Access>, String> {
    read("notes", callers, approvals, false, &Map::read(MAP).unwrap())
}

/// What one caller has to show, always and by content.
fn shown(callers: &str, approvals: &str, caller: Caller) -> (Vec<A>, Vec<(Vec<A>, String)>) {
    let all = row(callers, approvals).unwrap();
    let own = all.into_iter().find(|a| a.caller == caller).unwrap();
    (own.needs, own.heavier)
}

// Verifies: SAF-061.
#[test]
fn every_module_of_the_cell_does_not_mean_the_watch() {
    let watch = "| [watch](modules/watch.md) | `SAF` | `watch` | `watch` | — | Second look |\n";
    let text = MAP.replacen("\n\n", &format!("\n{watch}\n"), 1);
    let map = Map::read(&text).unwrap();
    let modules = |callers: &str| {
        let all = read("notes", callers, "`none`", false, &map).unwrap();
        all.into_iter().next().unwrap().modules
    };
    let named = |modules: Vec<String>| modules.iter().any(|name| name == "watch");
    assert!(named(modules("`system` (every module)")));
    let inside = modules("`system` (every module of the cell)");
    assert_eq!(inside.len(), 6);
    assert!(!named(inside));
}

// Verifies: DLV-004, ARC-036.
#[test]
fn the_lightest_approval_stands_first_and_the_others_keep_their_words() {
    let above = |set: &[A], words: &str| vec![(set.to_vec(), words.to_owned())];
    let reason = [A::Permission, A::Reason];
    let four = [A::FourEyes, A::Reason];
    for (approvals, caller, needs, heavier) in [
        ("`session`", Caller::Customer, &[A::Session][..], vec![]),
        ("`permission`+`reason`", Caller::Staff, &reason[..], vec![]),
        (
            "`permission+reason`, `four-eyes+reason` above `note.max` (`NOT-1`, `NOT-2`)",
            Caller::Staff,
            &reason[..],
            above(&four, "above `note.max` (`NOT-1`, `NOT-2`)"),
        ),
        (
            "`approve+`, `session` to refuse",
            Caller::Customer,
            &[A::Session][..],
            above(&[A::ApprovePlus], "in every other case"),
        ),
        (
            "`approve` to allow, `none` otherwise",
            Caller::Customer,
            &[A::None][..],
            above(&[A::Approve], "to allow"),
        ),
        (
            "`session`; `approve` or `approve+` where the [quote](x.md) says so",
            Caller::Customer,
            &[A::Session][..],
            vec![
                (vec![A::Approve], "where the quote says so".to_owned()),
                (vec![A::ApprovePlus], "where the quote says so".to_owned()),
            ],
        ),
    ] {
        let callers = format!("`{}`", caller.word());
        let found = shown(&callers, approvals, caller);
        assert_eq!(found, (needs.to_vec(), heavier), "{approvals}");
    }
}

// Verifies: DLV-004, ARC-036.
#[test]
fn each_caller_gets_the_approvals_of_its_own_side() {
    let callers = "`customer`, `agent`, `staff`, `system`, `connector` (`core`), `public`";
    let approvals = "`none` for `customer`, `session` for `agent`, `permission`, `none`";
    for (caller, needs) in [
        (Caller::Customer, A::None),
        (Caller::Agent, A::Session),
        (Caller::Staff, A::Permission),
        (Caller::System, A::None),
        (Caller::Connector, A::None),
        (Caller::Public, A::None),
    ] {
        let found = shown(callers, approvals, caller);
        assert_eq!(found, (vec![needs], vec![]), "{caller:?}");
    }
    let session = shown(
        "`customer`, `system`",
        "`session`, `none`",
        Caller::Customer,
    );
    assert_eq!(session.0, [A::Session]);
    // Where only modules call, an approval is the confirmation that they hand on.
    let handed = shown("`system` (`movement`)", "`approve`", Caller::System);
    assert_eq!(handed.0, [A::Approve]);
    let beside = shown("`customer`, `system`", "`approve`", Caller::System);
    assert_eq!(beside.0, [A::None]);
}

// Verifies: DLV-004, ARC-004.
#[test]
fn brackets_name_modules_and_the_map_has_the_last_word() {
    let system =
        |note: &str| row(&format!("`system`{note}"), "`none`").map(|mut all| all.remove(0));
    let plain = system("").unwrap();
    assert_eq!(plain.modules, ["movement", "cards", "notes"]);
    assert_eq!(plain.readers, ["reporting"]);
    assert_eq!(system(" (`cards`)").unwrap().modules, ["cards"]);
    assert_eq!(
        system(" (`engine`)").unwrap().modules,
        ["movement", "notes"]
    );
    assert_eq!(system(" (every part)").unwrap().modules.len(), 6);
    let noted = system(" (`movement`; `cards` only for sums)").unwrap();
    assert_eq!(noted.modules, ["cards", "movement"]);
    assert_eq!(noted.condition.as_deref(), Some("`cards` only for sums"));
    for (note, wanted) in [
        (
            " (`pay-outs`)",
            "the module map does not let pay-outs call notes",
        ),
        (" (`gate`)", "gate is no module, and no part with a caller"),
        (" (recovery)", "\"recovery\" is no module"),
    ] {
        let fault = system(note).unwrap_err();
        assert!(fault.contains(wanted), "{note}: {fault}");
    }
}

// Verifies: DLV-004, ARC-036.
#[test]
fn what_the_vocabulary_does_not_hold_is_refused() {
    for (callers, approvals, wanted) in [
        ("`robot`", "`none`", "unknown caller"),
        (
            "`customer` (old)",
            "`session`",
            "\"old\" behind the caller customer",
        ),
        ("`customer`", "`maybe`", "unknown approval maybe"),
        ("`customer`", "session", "unknown approval session"),
        ("`staff`", "`reason`", "unknown approval reason"),
        (
            "`customer`",
            "`session`, `approve`",
            "two approvals without words",
        ),
        (
            "`staff`",
            "`permission`, `four-eyes`",
            "two approvals without words",
        ),
        (
            "`staff`",
            "`permission+reason`, `four-eyes` above",
            "no approval is the lightest",
        ),
        ("`customer`", "`approve` above a limit", "approve has words"),
        (
            "`customer`",
            "`permission`",
            "no approval for the caller customer",
        ),
        ("`public`", "`session`", "no approval for the caller public"),
        (
            "`customer`, `system`",
            "`session`, `permission`",
            "permission belongs to no caller",
        ),
        ("`system`", "`session`", "session belongs to no caller"),
        (
            "`staff`",
            "`permission`, `none`",
            "none belongs to no caller",
        ),
    ] {
        let fault = row(callers, approvals).unwrap_err();
        assert!(fault.contains(wanted), "{callers} {approvals}: {fault}");
    }
}

// Verifies: DLV-004, ARC-036.
#[test]
fn staff_need_only_a_session_in_the_row_for_every_person_signed_in_and_nowhere_else() {
    let map = Map::read(MAP).unwrap();
    let read = |callers, approvals, signed_in| read("notes", callers, approvals, signed_in, &map);
    let open = read("`staff`, `system`", "`session`", true).unwrap();
    let staff = open.iter().find(|a| a.caller == Caller::Staff).unwrap();
    assert_eq!((&staff.needs, staff.heavier.len()), (&vec![A::Session], 0));
    for (callers, approvals, signed_in, wanted) in [
        (
            "`staff`",
            "`session`",
            false,
            "no approval for the caller staff",
        ),
        (
            "`staff`",
            "`session` for `staff`",
            false,
            "needs the row for every person signed in",
        ),
        (
            "`staff`",
            "`permission`",
            true,
            "no approval for the caller staff",
        ),
        (
            "`staff`",
            "`none`",
            true,
            "no approval for the caller staff",
        ),
        (
            "`staff`",
            "`permission` for `staff`",
            true,
            "has the approval `session`",
        ),
        ("`customer`", "`session`", true, "staff do not call"),
    ] {
        let fault = read(callers, approvals, signed_in).unwrap_err();
        assert!(fault.contains(wanted), "{callers} {approvals}: {fault}");
    }
}

// Verifies: ARC-004.
#[test]
fn a_map_that_names_a_stranger_is_refused() {
    let stranger = MAP.replace("| — | Notes |", "| nobody | Notes |");
    assert!(
        Map::read(&stranger)
            .unwrap_err()
            .contains("no module nobody")
    );
    let words = MAP.replace("| — | Notes |", "| All of them | Notes |");
    assert!(Map::read(&words).unwrap_err().contains("is no module"));
    let map = Map::read(MAP).unwrap();
    let cards = map.module("cards").unwrap();
    assert_eq!(map.may_call(cards), ["notes", "pay-outs"]);
    let reporting = map.module("reporting").unwrap();
    assert_eq!(map.may_call(reporting).len(), 5);
}

// Verifies: ARC-004, ARC-036.
#[test]
fn a_read_beside_the_calls_opens_its_operation_only_and_is_no_call() {
    let beside =
        "| notes (only `Get`); for upcoming items also pay-outs. It ends one day, or later |";
    let with = beside.replace("later |", "later. One read beside the calls: `note.Peek` |");
    let text = MAP.replace(beside, &with);
    let map = Map::read(&text).unwrap();
    assert!(map.reads_of("cards", "notes") && !map.reads_of("cards", "movement"));
    assert!(!map.reads_of("movement", "cards"));
    assert_eq!(
        map.may_call(map.module("cards").unwrap()),
        ["notes", "pay-outs"]
    );
    let text = MAP.replace(
        "| — | Out |",
        "| —. One read beside the calls: `note.Peek` | Out |",
    );
    let map = Map::read(&text).unwrap();
    let pay_outs = map.module("pay-outs").unwrap();
    assert_eq!(map.may_call(pay_outs), Vec::<String>::new());
    let note = "`system` (`pay-outs`)";
    let access = read("notes", note, "`none`", false, &map).unwrap();
    assert_eq!(access.first().unwrap().modules, ["pay-outs"]);
    let callers = ["pay-outs".to_owned()];
    let beyond = |names: &[&str]| {
        let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
        map.beyond_reads("notes", &names, &callers)
    };
    assert_eq!(beyond(&["Peek"]), None);
    assert_eq!(beyond(&["Peek", "Get"]).as_deref(), Some("pay-outs"));
    assert_eq!(beyond(&["Get"]).as_deref(), Some("pay-outs"));
    let bare = read("notes", "`system`", "`none`", false, &map).unwrap();
    let bare = bare.first().unwrap();
    assert!(!bare.modules.contains(&"pay-outs".to_owned()));
}

// Verifies: ARC-087.
#[test]
fn session_of_names_the_passes_of_the_caller_system_and_of_nobody_else() {
    let written = "`session` of `merchant.EndPayoutAccount`, `agent.EndPayoutAccount` for `system`";
    let found = super::columns(written);
    assert_eq!(found.len(), 1);
    let items = super::items(found.first().map_or("", String::as_str)).unwrap();
    let item = items.first().unwrap();
    assert_eq!(
        item.passes,
        ["merchant.EndPayoutAccount", "agent.EndPayoutAccount"]
    );
    assert_eq!(item.only_for, Some(kit_contract::Caller::System));
    let two = super::columns("`session` of `a.B`, `permission`");
    assert_eq!(two.len(), 2);
    for wrong in [
        "`approve` of `a.B`",
        "`session` of `a`",
        "`session` of `a.B` for `customer`",
    ] {
        assert!(super::items(wrong).is_err(), "{wrong}");
    }
}
