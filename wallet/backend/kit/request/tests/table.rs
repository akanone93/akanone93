// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The call table against the module map, and callers by their certificates.
#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing
)]

use std::collections::{BTreeMap, BTreeSet};

use kit_contract::shared::{closure, queue, wallet_use};
use kit_contract::{CALLS, Module, NAMED_PASSES};
use kit_errors::GeneralError;
use kit_ids::{CellId, FixedClock, Instant, SeededRandom};
use kit_request::{Certificate, EdgePart, Home, Part, admit, may_call, permits, shares};
use proofs::Env;

const MAP: &str = include_str!("../../../../docs/module-map.md");

fn cells(line: &str) -> Vec<&str> {
    line.trim_matches('|').split('|').map(str::trim).collect()
}

/// The module rows of §1 by name: the "May call" cell and the part cell.
fn rows() -> BTreeMap<&'static str, Vec<&'static str>> {
    let section = MAP.split("## 2. ").next().unwrap();
    let rows = section.lines().filter(|line| line.starts_with("| ["));
    rows.map(|line| {
        let all = cells(line);
        let name = all[0].split_once('[').unwrap().1.split(']').next().unwrap();
        (name, all)
    })
    .collect()
}

/// The names of a list, without the words in brackets and after the first sentence.
fn names(cell: &str) -> BTreeSet<String> {
    let mut depth = 0;
    let plain: String = cell
        .chars()
        .filter(|c| {
            depth += i32::from(*c == '(') - i32::from(*c == ')');
            depth == 0 && *c != ')'
        })
        .collect();
    let listed = plain.split(". ").next().unwrap().replace(';', ",");
    listed
        .split(',')
        .map(|part| {
            part.trim()
                .trim_start_matches("for upcoming items also ")
                .trim()
        })
        .filter(|part| !part.is_empty() && *part != "—")
        .map(str::to_owned)
        .collect()
}

// Verifies: ARC-004.
#[test]
fn the_table_has_the_calls_of_the_module_map() {
    let rows = rows();
    assert_eq!(rows.len(), Module::ALL.len());
    for module in Module::ALL {
        let row = &rows[module.name()];
        // The columns "May call" differ in their place between the tables.
        let may = row[row.len() - 2];
        let wanted: BTreeSet<String> = if may.contains("every module of the cell") {
            let others = Module::ALL.iter().filter(|m| *m != module);
            others.map(|m| m.name().to_owned()).collect()
        } else {
            names(may)
        };
        let have = module.may_call().iter().map(|m| m.name().to_owned());
        assert_eq!(have.collect::<BTreeSet<_>>(), wanted, "{}", module.name());
    }
}

// Verifies: ARC-004.
#[test]
fn the_calls_have_no_cycle() {
    fn walk(module: Module, path: &mut Vec<Module>, done: &mut BTreeSet<Module>) {
        assert!(!path.contains(&module), "cycle: {path:?} {module:?}");
        if done.contains(&module) {
            return;
        }
        path.push(module);
        for callee in Module::ALL.iter().filter(|c| may_call(module, **c)) {
            walk(*callee, path, done);
        }
        path.pop();
        done.insert(module);
    }
    let mut done = BTreeSet::new();
    for module in Module::ALL {
        walk(*module, &mut Vec::new(), &mut done);
    }
    // The one direction of the map that is left out to have no cycle.
    assert!(Module::Reporting.may_call().contains(&Module::Operations));
    assert!(!may_call(Module::Operations, Module::Reporting));
}

// Verifies: ARC-004, SCR-041.
#[test]
fn the_edge_reaches_what_the_map_lists_and_no_inner_money_part() {
    let section = MAP
        .split("## 4. Who may be reached from outside")
        .nth(1)
        .unwrap();
    let row = |part: &str| {
        let start = format!("| `{part}` |");
        let found = section.lines().find(|line| line.contains(&start));
        names(cells(found.unwrap())[2])
    };
    for (name, edge) in [
        ("business", EdgePart::Business),
        ("portal", EdgePart::Portal),
    ] {
        let listed = row(name);
        for module in Module::ALL {
            let to = Part::home(*module).unwrap();
            let shares = listed.iter().any(|n| to.hosts(Module::named(n).unwrap()));
            assert_eq!(
                permits(Part::Edge(edge), to),
                shares,
                "{name} {}",
                module.name()
            );
        }
    }
    let part = |name| Part::named(name).unwrap();
    for inner in ["engine", "risk", "staff/staff", "guard", "pin"] {
        assert!(!permits(part("api"), part(inner)), "{inner}");
    }
    assert!(permits(part("api"), part("identity")));
    assert!(permits(part("api"), part("service/cards")));
    assert!(!permits(part("api"), part("staff/operations")));
    assert!(!permits(part("ussd"), part("identity")));
    assert!(permits(part("callback"), part("connector")));
    assert!(!permits(part("callback"), part("engine")));
}

// Verifies: ARC-004, SCR-041.
#[test]
fn a_part_reaches_only_its_neighbours() {
    let part = |name| Part::named(name).unwrap();
    for (from, to) in [
        ("service/transfers", "engine"),
        ("service/cards", "people"),
        ("service/cards", "staff/configuration"),
        ("engine", "guard"),
        ("identity", "pin"),
        ("pin", "guard"),
        ("service/accounts", "engine"),
        ("service/trust", "staff/operations"),
        // Only for the question whether a wallet is still tied to something (WAL-080).
        ("engine", "service/transfers"),
    ] {
        assert!(permits(part(from), part(to)), "{from} {to}");
    }
    for (from, to) in [
        ("service/cards", "guard"),
        ("service/cards", "identity"),
        ("guard", "engine"),
        ("people", "engine"),
        ("pin", "people"),
        ("engine", "service/marketplace"),
        ("engine", "service/onboarding"),
        ("engine", "service/support"),
        ("connector", "guard"),
        ("engine", "engine"),
    ] {
        assert!(!permits(part(from), part(to)), "{from} {to}");
    }
    for known in Part::all() {
        assert_eq!(Part::named(&known.name()), Some(known));
    }
}

// Verifies: ARC-004, ONB-081.
#[test]
fn a_shared_interface_is_open_to_its_callers_at_the_modules_of_the_map_and_nothing_more() {
    let section = MAP.split("### 3.1 ").nth(1).unwrap();
    let section = section.split("## 4. ").next().unwrap();
    for (name, operations) in [
        ("StaffQueue", queue::OPERATIONS),
        ("ClosureParticipant", closure::OPERATIONS),
        ("WalletUse", wallet_use::OPERATIONS),
    ] {
        let start = format!("| `{name}` |");
        let row = section.lines().find(|line| line.starts_with(&start));
        let have = names(cells(row.unwrap())[1]);
        for operation in operations {
            let callers = operation.access.iter().flat_map(|access| access.modules);
            let callers: BTreeSet<&Module> = callers.collect();
            assert!(!callers.is_empty(), "{}", operation.full_name);
            for (from, to) in pairs() {
                let open = callers.contains(&from) && have.contains(to.name());
                let found = shares(from, to, operation.full_name);
                assert_eq!(found, open, "{} {from:?} {to:?}", operation.full_name);
                let (from, to) = (Part::home(from).unwrap(), Part::home(to).unwrap());
                assert!(!open || from == to || permits(from, to), "{from:?} {to:?}");
            }
        }
    }
    // The name of a shared interface opens no operation of the module, and the other way round.
    assert!(!shares(Module::Onboarding, Module::Operations, "ops.Put"));
    assert!(!shares(Module::Onboarding, Module::Cards, "StaffQueue.Put"));
    assert!(!may_call(Module::Onboarding, Module::Cards));
    assert!(!may_call(Module::Wallets, Module::Transfers));
}

fn pairs() -> impl Iterator<Item = (Module, Module)> {
    let all = Module::ALL.iter();
    all.flat_map(|from| Module::ALL.iter().map(move |to| (*from, *to)))
}

struct Cert(Vec<String>, i64, i64);

impl Certificate for Cert {
    fn names(&self) -> &[String] {
        &self.0
    }
    fn not_before(&self) -> Instant {
        Instant::from_unix_millis(self.1).unwrap()
    }
    fn not_after(&self) -> Instant {
        Instant::from_unix_millis(self.2).unwrap()
    }
}

const NOW: i64 = 1_900_000_000_000;
const HOUR: i64 = 3_600_000;

fn cell(seed: u64) -> CellId {
    let clock = FixedClock::new(Instant::from_unix_millis(NOW).unwrap());
    CellId::new(&clock, &SeededRandom::new(seed))
}

// Verifies: ARC-084, SCR-041.
#[test]
fn a_caller_is_what_its_certificate_names_for_at_most_an_hour() {
    let home = Home {
        cell: cell(1),
        env: Env::Test,
        part: Part::named("engine").unwrap(),
    };
    let now = Instant::from_unix_millis(NOW).unwrap();
    let transfers = Part::named("service/transfers").unwrap();
    let name = home.identity(transfers);
    let good = |names: Vec<String>, from, until| admit(&Cert(names, from, until), home, now);
    let peer = good(vec![name.clone()], NOW, NOW + HOUR).unwrap();
    assert_eq!(peer.part(), transfers);
    let elsewhere = Home {
        cell: cell(2),
        ..home
    }
    .identity(transfers);
    let live = Home {
        env: Env::Live,
        ..home
    }
    .identity(transfers);
    let guard = home.identity(Part::named("guard").unwrap());
    for (names, from, until) in [
        (vec![name.clone()], NOW, NOW + HOUR + 1),
        (vec![name.clone()], NOW + 1, NOW + HOUR),
        (vec![name.clone()], NOW - HOUR, NOW),
        (vec![name.clone(), name.clone()], NOW, NOW + HOUR),
        (vec![], NOW, NOW + HOUR),
        (vec![elsewhere], NOW, NOW + HOUR),
        (vec![live], NOW, NOW + HOUR),
        (vec![guard], NOW, NOW + HOUR),
        (vec![format!("{name}x")], NOW, NOW + HOUR),
    ] {
        assert_eq!(good(names, from, until), Err(GeneralError::NotAllowed));
    }
    // The message cannot name another module than the certificate.
    let own = peer.module(Module::Transfers, "transfer.ListPayees");
    assert_eq!(own.unwrap().calling_module(), Some(Module::Transfers));
    let claimed = peer.module(Module::Cards, "card.List");
    assert_eq!(claimed.err(), Some(GeneralError::NotAllowed));
    let purpose = peer.module(Module::Transfers, "card.List");
    assert_eq!(purpose.err(), Some(GeneralError::NotAllowed));
}

// Verifies: ARC-004, MSG-005.
#[test]
fn messages_reaches_cards_for_its_one_read_and_nothing_back() {
    let messages = Part::home(Module::Messages).unwrap();
    let cards = Part::home(Module::Cards).unwrap();
    assert!(permits(messages, cards));
    assert!(!permits(cards, messages) || may_call(Module::Cards, Module::Messages));
    assert!(!may_call(Module::Messages, Module::Cards));
    let reaching: Vec<Module> = Module::ALL
        .iter()
        .copied()
        .filter(|from| !from.reads_beside().is_empty())
        .collect();
    assert_eq!(reaching, [Module::Messages]);
    assert_eq!(Module::Messages.reads_beside(), ["card.GetMasked"]);
}

/// `belongs` searches the register, so it has to be sorted, and a line names two operations
/// that change something, of two modules.
// Verifies: ARC-087, ARC-004.
#[test]
fn the_register_of_calls_is_sorted_and_names_only_changes_of_other_modules() {
    let changing: BTreeSet<&str> = Module::ALL
        .iter()
        .flat_map(|m| m.changing())
        .copied()
        .collect();
    assert!(CALLS.is_sorted_by(|(a, _), (b, _)| a < b));
    for (operation, called) in CALLS {
        assert!(changing.contains(operation), "{operation}");
        assert!(called.is_sorted_by(|a, b| a < b), "{operation}");
        let package = |name: &str| name.split_once('.').map(|(package, _)| package.to_owned());
        for name in *called {
            assert!(changing.contains(name), "{operation} {name}");
            assert_ne!(package(name), package(operation), "{operation} {name}");
        }
    }
}

/// The sender hands a pass on exactly where the receiver takes it.
// Verifies: ARC-087.
#[test]
fn a_named_pass_is_handed_on_and_no_other_one() {
    let end = "settlement.EndPayoutAccount";
    assert!(kit_request::hands_on("merchant.EndPayoutAccount", end));
    assert!(kit_request::hands_on("agent.EndPayoutAccount", end));
    for pass in ["merchant.Close", "agent.Apply", end, ""] {
        assert!(!kit_request::hands_on(pass, end), "{pass}");
    }
    // Every other operation follows the register of calls.
    assert!(kit_request::hands_on("savings.CreateGoal", "wallet.Open"));
    assert!(!kit_request::hands_on("savings.CreateGoal", "wallet.Close"));
    assert!(NAMED_PASSES.is_sorted_by(|(a, _), (b, _)| a < b));
    for (called, passes) in NAMED_PASSES {
        assert!(passes.is_sorted_by(|a, b| a < b), "{called}");
    }
}

// Verifies: IDN-120.
#[test]
fn only_a_program_at_the_edge_says_where_a_request_came_from() {
    let home = Home {
        cell: cell(1),
        env: Env::Test,
        part: Part::home(Module::Identity).unwrap(),
    };
    let now = Instant::from_unix_millis(NOW).unwrap();
    let peer = |name: &str| {
        let certificate = Cert(
            vec![home.identity(Part::named(name).unwrap())],
            NOW,
            NOW + HOUR,
        );
        admit(&certificate, home, now).unwrap()
    };
    let hash = "a".repeat(64);
    let said = kit_request::network(&peer("api"), Some(&hash)).unwrap();
    assert_eq!(said.map(|h| h.as_str().to_owned()), Some(hash.clone()));
    assert_eq!(kit_request::network(&peer("api"), None), Ok(None));
    // A module or a service that states an address is refused, not ignored.
    let other = peer("engine");
    let refused = kit_request::network(&other, Some(&hash));
    assert_eq!(refused, Err(GeneralError::NotAllowed));
    // An address in clear text is no hash and goes no further.
    assert!(kit_request::network(&peer("api"), Some("192.0.2.7")).is_err());
}

/// A list of ended sessions goes to the programs that serve those persons, and to no other.
// Verifies: IDN-054.
#[test]
fn each_edge_fetches_only_the_lists_of_the_sessions_that_it_serves() {
    for (edge, owner) in [
        (EdgePart::Api, Some(Module::Identity)),
        (EdgePart::Business, Some(Module::Identity)),
        (EdgePart::Portal, Some(Module::Staff)),
        (EdgePart::Callback, None),
        (EdgePart::Ussd, None),
    ] {
        for module in Module::ALL {
            let follows = kit_request::follows_at_edge(edge, *module);
            assert_eq!(follows, Some(*module) == owner, "{edge:?} {module:?}");
        }
    }
}

// Verifies: ARC-004, SCR-041.
#[test]
fn only_the_connector_part_speaks_as_the_connectors_and_never_as_a_connector() {
    let now = Instant::from_unix_millis(NOW).unwrap();
    let connector = Part::named("connector").unwrap();
    let engine = Part::named("engine").unwrap();
    let mut reached = BTreeSet::new();
    for to in Part::all() {
        let home = Home {
            cell: cell(1),
            env: Env::Test,
            part: to,
        };
        for from in Part::all() {
            let cert = Cert(vec![home.identity(from)], NOW, NOW + HOUR);
            let Ok(peer) = admit(&cert, home, now) else {
                continue;
            };
            for purpose in Module::Connectors.purposes() {
                let Ok(principal) = peer.module(Module::Connectors, purpose) else {
                    continue;
                };
                assert_eq!(from, connector, "{} to {}", from.name(), to.name());
                assert_eq!(principal.caller(), kit_contract::Caller::System);
                reached.insert(to.name());
            }
        }
    }
    assert!(reached.contains(&engine.name()), "{reached:?}");
    // Beside the engine only what every module of the backend may ask: settings and parties.
    let open = [Module::Configuration, Module::Parties];
    let open: BTreeSet<String> = open
        .iter()
        .filter_map(|m| Part::all().into_iter().find(|p| p.hosts(*m)))
        .map(Part::name)
        .collect();
    let others: BTreeSet<&String> = reached.iter().filter(|p| **p != engine.name()).collect();
    assert!(others.iter().all(|p| open.contains(*p)), "{reached:?}");
}
