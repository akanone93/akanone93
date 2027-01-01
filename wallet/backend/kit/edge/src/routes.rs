// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Which program an operation goes to: that of its module, or, where the edge does not reach it,
//! that of the module that passes it on (module map §4).

use std::net::SocketAddr;

use kit_contract::{Caller, Module, Operation};
use kit_declared::{SERVICES, Service};
use kit_request::{EdgePart, Part, edge_reaches, passes_on};
use kit_wire::call::Place;
use kit_wire::config::ConfigFault;

/// The addresses of the programs.
pub struct Routes {
    edge: EdgePart,
    all: Vec<(Part, SocketAddr)>,
}

fn reached(edge: EdgePart, module: Module) -> Option<Part> {
    let reached = edge_reaches(edge, module);
    reached.then(|| Part::home(module)).flatten()
}

/// The modules that take calls of `operation` from the edge: its own, or those that pass it on.
fn ways(edge: EdgePart, owner: Module, operation: &str) -> Vec<Module> {
    if reached(edge, owner).is_some() {
        return vec![owner];
    }
    let all = Module::ALL.iter().copied();
    all.filter(|via| reached(edge, *via).is_some() && passes_on(*via, operation))
        .collect()
}

/// The program that takes a call. Two modules pass on what `settlement` shows, each to its own
/// persons: the role of the person decides, and the module checks it again.
fn way(edge: EdgePart, owner: Module, operation: &str, role: Option<Caller>) -> Option<Part> {
    let ways = ways(edge, owner, operation);
    let agents = role == Some(Caller::Agent);
    let mut all = ways.iter();
    let fits = |module: &&Module| ways.len() == 1 || (**module == Module::Agents) == agents;
    all.find(fits).and_then(|module| reached(edge, *module))
}

fn owner_of(operation: &Operation) -> Option<&'static Service> {
    SERVICES.iter().find(|service| {
        let mut own = service.operations.iter();
        own.any(|known| known.full_name == operation.full_name)
    })
}

/// Every operation that this program can hand to somebody.
#[must_use]
pub fn operations(edge: EdgePart) -> Vec<&'static Operation> {
    let all = SERVICES.iter().flat_map(|service| {
        let own = service.operations.iter();
        own.filter(move |operation| !ways(edge, service.module, operation.full_name).is_empty())
    });
    all.collect()
}

impl Routes {
    /// The addresses of this text: `identity 10.0.0.4:8443, service/cards 10.0.0.5:8443`.
    ///
    /// # Errors
    /// `Invalid` for an unknown program, one that this program does not reach, one that stands
    /// twice, or an address that is none.
    pub fn read(edge: EdgePart, name: &'static str, text: &str) -> Result<Self, ConfigFault> {
        let mut all: Vec<(Part, SocketAddr)> = Vec::new();
        for entry in text.split(',') {
            let one = entry.trim().split_once(' ').and_then(|(part, at)| {
                let part = Part::named(part)?;
                let at: SocketAddr = at.trim().parse().ok()?;
                let mut modules = Module::ALL.iter();
                let known = modules.any(|module| reached(edge, *module) == Some(part));
                let new = all.iter().all(|(known, _)| *known != part);
                (known && at.port() != 0 && new).then_some((part, at))
            });
            let why = "each program that the edge reaches, once, with its address";
            all.push(one.ok_or(ConfigFault::Invalid(name, why))?);
        }
        Ok(Self { edge, all })
    }

    /// The ports of all programs.
    pub fn ports(&self) -> impl Iterator<Item = u16> {
        self.all.iter().map(|(_, at)| at.port())
    }

    /// Where a program listens.
    #[must_use]
    pub fn at(&self, part: Part) -> Option<SocketAddr> {
        let mut all = self.all.iter();
        all.find(|(known, _)| *known == part).map(|(_, at)| *at)
    }

    /// Where a call of this operation goes, for a person in this role; nothing for a program
    /// without an address.
    #[must_use]
    pub fn place(&self, operation: &Operation, role: Option<Caller>) -> Option<Place<'static>> {
        let service = owner_of(operation)?;
        let part = way(self.edge, service.module, operation.full_name, role)?;
        Some(Place {
            part,
            address: self.at(part)?,
            service: service.name,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test fails loudly")]

    use super::*;

    fn named(name: &str) -> &'static Operation {
        let mut all = operations(EdgePart::Api).into_iter();
        all.find(|o| o.full_name == name).unwrap()
    }

    fn home(module: Module) -> Part {
        Part::home(module).unwrap()
    }

    #[test]
    fn a_call_goes_to_its_module_or_to_the_one_that_passes_it_on() {
        let all = [Module::Accounts, Module::Agents, Module::Merchants];
        let text: Vec<String> = all
            .iter()
            .zip(1..)
            .map(|(module, port)| format!("{} 127.0.0.1:{port}", home(*module).name()))
            .collect();
        let routes = Routes::read(EdgePart::Api, "x", &text.join(", ")).unwrap();
        let place = |name, role| {
            let place = routes.place(named(name), Some(role));
            place.map(|p| (p.part, p.address.port(), p.service))
        };
        let service = "wallet.v1.MovementService";
        let found = place("movement.Submit", Caller::Customer);
        assert_eq!(found, Some((home(Module::Accounts), 1, service)));
        let service = "wallet.v1.SettlementService";
        for (role, module, port) in [
            (Caller::Agent, Module::Agents, 2),
            (Caller::Merchant, Module::Merchants, 3),
            (Caller::Customer, Module::Merchants, 3),
        ] {
            let found = place("settlement.ListBatches", role);
            assert_eq!(found, Some((home(module), port, service)), "{role:?}");
        }
        // Its program has no address here.
        assert_eq!(place("transfer.ListPayees", Caller::Customer), None);
    }

    /// Only two modules pass the same on, and the role tells them apart.
    #[test]
    fn every_operation_has_one_way_for_a_role() {
        for operation in operations(EdgePart::Api) {
            let owner = owner_of(operation).unwrap().module;
            let ways = ways(EdgePart::Api, owner, operation.full_name);
            let both = ways == [Module::Agents, Module::Merchants];
            assert!(ways.len() == 1 || both, "{}: {ways:?}", operation.full_name);
        }
    }

    #[test]
    fn what_the_edge_does_not_reach_is_no_operation_of_it() {
        let all = operations(EdgePart::Api);
        for hidden in ["ledger.", "staff.", "config.", "report."] {
            let found = all.iter().find(|o| o.full_name.starts_with(hidden));
            assert!(found.is_none(), "{found:?}");
        }
        assert!(all.len() > 100);
    }

    #[test]
    fn a_list_of_addresses_is_taken_whole_or_not_at_all() {
        for wrong in [
            "",
            "identity",
            "identity 127.0.0.1",
            "identity 127.0.0.1:0",
            "nobody 127.0.0.1:1",
            "ledger 127.0.0.1:1",
            "connector 127.0.0.1:1",
            "identity 127.0.0.1:1, identity 127.0.0.1:2",
        ] {
            assert!(Routes::read(EdgePart::Api, "x", wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_portals_reach_what_the_module_map_names() {
        let has = |edge, name: &str| operations(edge).iter().any(|o| o.full_name == name);
        assert!(has(EdgePart::Portal, "staff.BeginSignIn"));
        assert!(!has(EdgePart::Portal, "identity.RenewToken"));
        assert!(has(EdgePart::Business, "identity.RenewToken"));
        assert!(!has(EdgePart::Business, "staff.BeginSignIn"));
        assert_eq!(operations(EdgePart::Ussd).len(), 0);
    }
}
