// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The call table (`ARC-004`): which program may call which, derived from the module map. The
//! modules, their parts and whom each may call are generated into `kit-contract`; here stand the
//! rows of the module map that name programs of the edge. A test compares both with the document.

use kit_contract::shared::{closure, queue, wallet_use};
use kit_contract::{CALLS, Caller, Module, NAMED_PASSES, Operation};

/// A program of the edge. It holds no module.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Edge {
    /// For the app and the server of the platform.
    Api,
    /// The gateway for USSD.
    Ussd,
    /// For companies, merchants and partners.
    Business,
    /// For staff.
    Portal,
    /// For external systems that call back.
    Callback,
}

/// A program of a cell, as its certificate names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// A program of the edge.
    Edge(Edge),
    /// A part with one program for all its modules, such as `engine`.
    Shared(&'static str),
    /// One process of `service` or `staff`, for one module.
    Own(&'static str, Module),
}

const EDGES: [(&str, Edge); 5] = [
    ("api", Edge::Api),
    ("ussd", Edge::Ussd),
    ("business", Edge::Business),
    ("portal", Edge::Portal),
    ("callback", Edge::Callback),
];

/// The parts whose processes run one module each.
const PER_MODULE: [&str; 2] = ["service", "staff"];

/// The modules that the edge for companies passes calls to.
const BUSINESS: &[Module] = &[
    Module::Identity,
    Module::Parties,
    Module::Business,
    Module::Accounts,
    Module::Transfers,
    Module::Payments,
    Module::Lending,
    Module::Merchants,
    Module::Marketplace,
    Module::Onboarding,
    Module::Support,
    Module::Trust,
    Module::Messages,
    Module::Reach,
];

const PORTAL: &[Module] = &[
    Module::Staff,
    Module::Operations,
    Module::Configuration,
    Module::Reporting,
    Module::Migration,
];

/// The modules that hand the registers of the guard to it (`GRD-042`).
const REGISTERS_GUARD: &[Module] = &[Module::Identity, Module::Business, Module::Staff];

/// Which service passes the calls of a person on to which module.
const PASSED_ON: &[(Module, Module)] = &[
    (Module::Accounts, Module::Movement),
    (Module::Accounts, Module::Wallets),
    (Module::Accounts, Module::PricingLimits),
    (Module::Merchants, Module::Settlement),
    (Module::Agents, Module::Settlement),
    (Module::Trust, Module::Risk),
    (Module::Trust, Module::Operations),
];

/// The interfaces that many modules have, with the modules that have them (module map §3.1).
/// Who calls one, its own declaration says.
const SHARED: &[(&[Operation], &[Module])] = &[
    (queue::OPERATIONS, &[Module::Operations]),
    (
        closure::OPERATIONS,
        &[
            Module::Wallets,
            Module::Movement,
            Module::Transfers,
            Module::Payments,
            Module::Cards,
            Module::Lending,
            Module::Savings,
            Module::Agents,
            Module::Merchants,
            Module::Business,
            Module::Marketplace,
            Module::Support,
            Module::Trust,
            Module::Reach,
        ],
    ),
    (
        wallet_use::OPERATIONS,
        &[
            Module::Cards,
            Module::Lending,
            Module::Savings,
            Module::Transfers,
            Module::Payments,
            Module::Agents,
            Module::Merchants,
            Module::Business,
        ],
    ),
];

impl Part {
    /// The program in which a module runs; nothing for a module without a part.
    #[must_use]
    pub fn home(module: Module) -> Option<Self> {
        let first = module.parts().first().copied()?;
        Some(if PER_MODULE.contains(&first) {
            Self::Own(first, module)
        } else {
            Self::Shared(first)
        })
    }

    /// Every program that the table knows.
    #[must_use]
    pub fn all() -> Vec<Self> {
        let mut all: Vec<Self> = EDGES.iter().map(|(_, edge)| Self::Edge(*edge)).collect();
        for module in Module::ALL {
            for name in module.parts() {
                let part = if PER_MODULE.contains(name) {
                    Self::Own(name, *module)
                } else {
                    Self::Shared(name)
                };
                if !all.contains(&part) {
                    all.push(part);
                }
            }
        }
        all
    }

    /// The path of the identity of the program, such as `engine` or `service/cards`.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Edge(edge) => {
                let found = EDGES.iter().find(|(_, known)| *known == edge);
                found.map_or_else(String::new, |(name, _)| (*name).to_owned())
            }
            Self::Shared(name) => name.to_owned(),
            Self::Own(part, module) => format!("{part}/{}", module.name()),
        }
    }

    /// The program of this path; nothing for every other text.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Self::all().into_iter().find(|part| part.name() == name)
    }

    /// Whether the module runs in this program.
    #[must_use]
    pub fn hosts(self, module: Module) -> bool {
        match self {
            Self::Edge(_) => false,
            Self::Shared(part) => module.parts().contains(&part),
            Self::Own(_, own) => own == module,
        }
    }

    /// The modules whose home this program is. A second program of a module, such as `pin`
    /// or `tap`, takes no connection by the rows of the module map.
    pub fn homed(self) -> impl Iterator<Item = Module> {
        let all = Module::ALL.iter().copied();
        all.filter(move |m| Self::home(*m) == Some(self))
    }
}

/// Whether a module may use the interface of another one. The map lets `operations` and
/// `reporting` call "every module", which is a cycle between the two; reports are built on the
/// work of operations and not the reverse, so that direction alone stands.
#[must_use]
pub fn may_call(from: Module, to: Module) -> bool {
    let back = from == Module::Operations && to == Module::Reporting;
    !back && from.may_call().contains(&to)
}

/// Whether the map lets one module read an operation of another without calling it. Which
/// operation that is, the declaration of the called module says.
#[must_use]
pub(crate) fn reads(from: Module, to: Module) -> bool {
    let mut read = from.reads_beside().iter();
    read.any(|name| module_of(name) == Some(to))
}

/// The operations of the shared interfaces that one module may call at another one.
fn shared(from: Module, to: Module) -> impl Iterator<Item = &'static Operation> {
    let at = SHARED.iter().filter(move |(_, have)| have.contains(&to));
    let all = at.flat_map(|(operations, _)| operations.iter());
    all.filter(move |one| one.access.iter().any(|a| a.modules.contains(&from)))
}

/// Whether a module may call this operation of a shared interface at another one. The called
/// module stands above the calling one in the map, so this opens the interface and nothing else.
#[must_use]
pub fn shares(from: Module, to: Module, operation: &str) -> bool {
    shared(from, to).any(|one| one.full_name == operation)
}

/// Whether a module calls any shared interface of another one.
#[must_use]
pub fn shares_any(from: Module, to: Module) -> bool {
    shared(from, to).next().is_some()
}

/// Whether a module passes any call of a person on to another one.
#[must_use]
pub fn passes_to(via: Module, target: Module) -> bool {
    PASSED_ON.contains(&(via, target))
}

/// Whether a module passes the calls of a person on to the module of this operation.
#[must_use]
pub fn passes_on(via: Module, operation: &str) -> bool {
    let Some(target) = module_of(operation) else {
        return false;
    };
    let listed = PASSED_ON.contains(&(via, target));
    listed && (target != Module::Operations || operation == "ops.ListViews")
}

/// Whether a program hands on this operation of a person, because one of its modules does.
#[must_use]
pub fn relays(from: Part, operation: &str) -> bool {
    from.homed().any(|via| passes_on(via, operation))
}

/// Whether a program at the edge fetches the signed lists of this owner (proofs.md §2.4): each
/// one of the sessions that it serves, and `callback` none.
#[must_use]
pub fn follows_at_edge(edge: Edge, owner: Module) -> bool {
    match edge {
        Edge::Api | Edge::Business => owner == Module::Identity,
        Edge::Portal => owner == Module::Staff,
        Edge::Callback | Edge::Ussd => false,
    }
}

/// Whether a program of the edge brings calls to a module itself (module map §4).
#[must_use]
pub fn edge_reaches(edge: Edge, module: Module) -> bool {
    match edge {
        Edge::Api => {
            let inner = [Module::Identity, Module::Parties, Module::Consent];
            inner.contains(&module) || module.parts().contains(&"service")
        }
        Edge::Business => BUSINESS.contains(&module),
        Edge::Portal => PORTAL.contains(&module),
        Edge::Callback => module == Module::Connectors,
        Edge::Ussd => false,
    }
}

/// Settings and the right to act are open to every module of this backend; guard and watch have
/// databases of their own and are not among them.
fn open_to(from: Part, to: Part) -> bool {
    let inside = |m: Module| !matches!(m, Module::Guard | Module::Watch);
    let open = [Module::Configuration, Module::Parties].map(Part::home);
    open.contains(&Some(to)) && from.homed().any(inside)
}

/// The connections that the map states beside the column "May call".
fn fixed(from: Part, to: Part) -> bool {
    let registers = to == Part::Shared("guard")
        && (from == Part::Shared("pin") || from.homed().any(|m| REGISTERS_GUARD.contains(&m)));
    let pin = from == Part::Shared("identity") && to == Part::Shared("pin");
    let reports = from == Part::Shared("connector") && to == Part::Shared("engine");
    let passed = PASSED_ON
        .iter()
        .any(|(via, target)| Part::home(*via) == Some(from) && Part::home(*target) == Some(to));
    let read = from
        .homed()
        .any(|reader| to.homed().any(|read| reads(reader, read)));
    let shared = from
        .homed()
        .any(|caller| to.homed().any(|callee| shares_any(caller, callee)));
    registers || pin || reports || passed || read || shared
}

/// Whether a program may open a connection to another one. What is not listed is refused.
#[must_use]
pub fn permits(from: Part, to: Part) -> bool {
    if from == to {
        return false;
    }
    if let Part::Edge(edge) = from {
        return to.homed().any(|module| edge_reaches(edge, module));
    }
    // The PIN service runs beside `identity` and calls no module.
    if from == Part::Shared("pin") {
        return fixed(from, to);
    }
    let calls = from
        .homed()
        .any(|caller| to.homed().any(|callee| may_call(caller, callee)));
    calls || open_to(from, to) || fixed(from, to)
}

/// The module whose interface holds an operation.
fn module_of(operation: &str) -> Option<Module> {
    let (package, _) = operation.split_once('.')?;
    if package == "pin" {
        return Some(Module::Identity);
    }
    Module::ALL.iter().copied().find(|m| m.package() == package)
}

fn reaches(from: Module, to: Module) -> bool {
    let mut seen = vec![from];
    let mut next = vec![from];
    while let Some(module) = next.pop() {
        for callee in module.may_call() {
            if !may_call(module, *callee) {
                continue;
            }
            if *callee == to {
                return true;
            }
            if !seen.contains(callee) {
                seen.push(*callee);
                next.push(*callee);
            }
        }
    }
    false
}

/// Whether the register of calls has the line that lets `pass` lead to `called`.
#[must_use]
pub fn registered(pass: &str, called: &str) -> bool {
    let row = CALLS.binary_search_by(|(operation, _)| (*operation).cmp(pass));
    let found = row.ok().and_then(|place| CALLS.get(place));
    found.is_some_and(|(_, names)| names.binary_search(&called).is_ok())
}

/// Whether a program may hand the pass of `pass` on to `called`: by the register of calls, or
/// because the document of `called` names this pass. The receiver checks both again.
#[must_use]
pub fn hands_on(pass: &str, called: &str) -> bool {
    let row = NAMED_PASSES.binary_search_by(|(operation, _)| (*operation).cmp(called));
    match row.ok().and_then(|place| NAMED_PASSES.get(place)) {
        Some((_, passes)) => passes.binary_search(&pass).is_ok(),
        None => registered(pass, called),
    }
}

/// Whether carrying out `operation` in this program belongs to the operation that a pass names
/// (`ARC-087`): it is that operation, or one of a module that the module of the pass reaches by
/// the table. An operation whose document names passes takes those only. Another one that
/// changes something is carried out below a pass only if the register of calls names it for the
/// operation of the pass, whatever it asks for besides.
#[must_use]
pub fn belongs(pass: &str, operation: &Operation, here: Part) -> bool {
    let (Some(asked), Some(owner)) = (module_of(pass), module_of(operation.full_name)) else {
        return false;
    };
    if let Part::Edge(edge) = here {
        // The edge passes a request on unchanged: only the operation of the pass itself.
        let through = |m: &Module| edge_reaches(edge, *m) && passes_on(*m, pass);
        let reached = edge_reaches(edge, owner) || Module::ALL.iter().any(through);
        return pass == operation.full_name && asked.purposes().contains(&pass) && reached;
    }
    if !here.hosts(owner) && !here.homed().any(|m| passes_on(m, operation.full_name)) {
        return false;
    }
    if !asked.purposes().contains(&pass) {
        return false;
    }
    if operation.named_passes().next().is_some() {
        // A person who calls it directly signs for it; a module brings a named pass only.
        let programs = [Caller::System, Caller::Connector];
        let by_a_person = operation
            .access
            .iter()
            .any(|a| !programs.contains(&a.caller));
        let own = pass == operation.full_name && by_a_person;
        return own || operation.named_passes().any(|name| name == pass);
    }
    let right_to_act = operation.full_name == "party.CheckRight";
    let registered = !operation.changes() || registered(pass, operation.full_name);
    let below = reaches(asked, owner) && registered;
    pass == operation.full_name || right_to_act || below
}

/// Who gets the events of whom, as the module files name it: `risk.md` §19 and the outbox of
/// `risk` for the answers to a held movement.
const NEWS: &[(Module, &[Module])] = &[
    (
        Module::Risk,
        &[
            Module::Movement,
            Module::Identity,
            Module::Parties,
            Module::Onboarding,
            Module::Transfers,
            Module::PricingLimits,
            Module::Trust,
            Module::Support,
            Module::Agents,
            Module::Merchants,
            Module::Operations,
        ],
    ),
    (Module::Movement, &[Module::Risk]),
    // `CNS-025`: a suspended or ended partner receives nothing more.
    (Module::Consent, &[Module::Marketplace]),
    (Module::Parties, &[Module::Consent]),
    (
        Module::Messages,
        &[
            Module::Configuration,
            Module::Trust,
            Module::Operations,
            Module::Risk,
            Module::Parties,
            Module::Onboarding,
            Module::Consent,
            Module::Reach,
            Module::Wallets,
            Module::PricingLimits,
            Module::Settlement,
            Module::Accounts,
            Module::Transfers,
            Module::Payments,
            Module::Cards,
            Module::Lending,
            Module::Savings,
            Module::Agents,
            Module::Merchants,
            Module::Business,
            Module::Marketplace,
            Module::Support,
            Module::Insights,
            Module::Migration,
        ],
    ),
    (Module::Accounts, &[Module::Parties]),
    (
        Module::Agents,
        &[Module::Onboarding, Module::Movement, Module::Parties],
    ),
    (Module::Business, &[Module::Onboarding, Module::Parties]),
    (Module::Lending, &[Module::Parties, Module::Movement]),
    (Module::Insights, &[Module::Consent, Module::Parties]),
    (
        Module::Marketplace,
        &[Module::Consent, Module::Parties, Module::Movement],
    ),
    (
        Module::Merchants,
        &[
            Module::Onboarding,
            Module::Parties,
            Module::Identity,
            Module::Support,
            Module::Movement,
        ],
    ),
    (
        Module::Onboarding,
        &[Module::Identity, Module::Risk, Module::Movement],
    ),
    (Module::Payments, &[Module::Parties, Module::Movement]),
    (Module::Support, &[Module::Movement, Module::Payments]),
    (Module::Cards, &[Module::Parties]),
    (Module::Transfers, &[Module::Movement]),
    (
        Module::Savings,
        &[Module::Parties, Module::Support, Module::Movement],
    ),
    (Module::Trust, &[Module::Risk]),
    // `RPT-056`: who is erased leaves the reports.
    (
        Module::Reporting,
        &[
            Module::Consent,
            Module::Parties,
            Module::Support,
            Module::Trust,
            Module::Risk,
            Module::Operations,
            Module::Marketplace,
        ],
    ),
];

/// The modules whose events this module gets; none for most.
pub fn senders_to(receiver: Module) -> impl Iterator<Item = Module> {
    let mut all = NEWS.iter();
    let found = all.find(|(to, _)| *to == receiver);
    found.map_or(&[][..], |(_, from)| *from).iter().copied()
}

/// Whether a module of the first program tells a module of the second one its events.
pub(crate) fn tells(from: Part, to: Part) -> bool {
    to.homed()
        .flat_map(senders_to)
        .any(|sender| from.hosts(sender))
}
