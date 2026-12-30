// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! What money sent out needs from other parts: the payee from the vault, the guard before every
//! sending, and the connector. Nothing of this is trusted: the engine compares every answer with
//! its own record of the request.

use std::sync::Arc;

use kit_contract::Refused;
use kit_db::{DbError, Tx, Work};
use kit_ids::{MovementId, OutsideAccountId, PartyId};
use kit_money::{Currency, Money};

/// An account outside, as the customer confirms it. It holds personal data and has no `Debug`.
#[derive(Clone)]
pub struct Payee {
    /// The value of the row `to_account`, as proofs.md §2.1 writes it.
    pub account: String,
    /// The name that the receiving side gave.
    pub name: String,
}

/// The vault of accounts outside (`party.PutExternalAccount`).
pub trait Payees: Send + Sync {
    /// The account, only if it is one of this person.
    fn payee<'t>(
        &'t self,
        tx: &'t mut Tx<'_>,
        owner: PartyId,
        account: OutsideAccountId,
    ) -> Work<'t, Option<Payee>, DbError>;

    /// The receiver abroad of this person, only if it is one of theirs, and the currency in
    /// which the partner pays them; nothing while no vault gives it.
    fn abroad<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: OutsideAccountId,
    ) -> Work<'t, Option<(Payee, Currency)>, DbError> {
        Box::pin(async { Ok(None) })
    }

    /// The number of this person at a biller, a supplier or a mobile operator, saved under
    /// this ID, as `to_account` writes it (proofs.md §2.1); nothing while no vault gives it.
    fn biller_account<'t>(
        &'t self,
        _: &'t mut Tx<'_>,
        _: PartyId,
        _: OutsideAccountId,
    ) -> Work<'t, Option<Payee>, DbError> {
        Box::pin(async { Ok(None) })
    }
}

/// What the guard is asked to let out. It holds personal data and has no `Debug`.
#[derive(Clone)]
pub struct Departure {
    /// The movement.
    pub movement: MovementId,
    /// The connector of the chosen route.
    pub connector: String,
    /// What leaves the institution.
    pub amount: Money,
    /// Who gets it.
    pub payee: Payee,
}

/// Instruction and permit of one sending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Permission {
    /// The instruction.
    pub instruction: [u8; 16],
    /// The permit.
    pub permit: [u8; 16],
    /// After this instant nothing may leave.
    pub not_after_ms: i64,
}

/// Stands before every sending. Without a permission nothing leaves.
pub trait Gate: Send + Sync {
    /// The permission for this departure; nothing while none is given.
    fn permit<'a>(&'a self, departure: &'a Departure) -> Work<'a, Option<Permission>, Refused>;
}

/// What the external system says of a request (connectors.md §5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// Carried out.
    Done,
    /// Not carried out, for good.
    Refused,
    /// It has the request and finishes later.
    Accepted,
    /// Nobody can say.
    Unknown,
    /// It does not know the request.
    NotKnown,
}

/// An answer of a connector with what it speaks of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The connector that says it.
    pub connector: String,
    /// The request key that it speaks of.
    pub request_key: [u8; 16],
    /// The amount that it speaks of.
    pub amount: Money,
    /// What it says.
    pub class: Class,
    /// The reference of the external system.
    pub network_ref: Option<String>,
    /// The hash of its signed statement.
    pub proof: [u8; 32],
}

/// No answer in time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Silence;

/// A request that was recorded and is about to leave, or that has left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request<'a> {
    /// The movement.
    pub movement: MovementId,
    /// The connector.
    pub connector: &'a str,
    /// The one key of the intention.
    pub request_key: [u8; 16],
}

/// The connector, in the form of `connectors`.
pub trait Network: Send + Sync {
    /// Sends the recorded request once. The engine never calls this twice for a movement.
    fn send<'a>(
        &'a self,
        request: Request<'a>,
        departure: &'a Departure,
        permission: Permission,
    ) -> Work<'a, Answer, Silence>;

    /// Asks what became of it; never executes it.
    fn enquire<'a>(&'a self, request: Request<'a>) -> Work<'a, Answer, Silence>;

    /// Reads a signed statement of this connector; nothing if it is not its genuine one.
    fn read(&self, connector: &str, statement: &str) -> Option<Answer>;

    /// The stored statement or line of a file behind this reference of evidence.
    fn evidence<'a>(
        &'a self,
        request: Request<'a>,
        reference: &'a str,
    ) -> Work<'a, Option<Answer>, Silence>;
}

/// One way out (MOV-028).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// The connector.
    pub connector: String,
    /// The network that it leads to; the cut-off time of this one counts (MOV-006).
    pub network: String,
    /// Whether it takes requests now.
    pub available: bool,
    /// What it costs the institution.
    pub cost: i64,
    /// How long it usually takes, in seconds.
    pub seconds: u32,
    /// The least and the largest amount that it carries, in minor units.
    pub amounts: (i64, i64),
    /// `not_found_after` of its registration, in milliseconds.
    pub not_found_after_ms: i64,
    /// `kept_for` of its registration, in milliseconds.
    pub kept_for_ms: i64,
}

/// The settings of money sent out, for one type and currency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SendRules {
    /// The routes in the order of the route rules.
    pub routes: Vec<Route>,
    /// From the creation until the deadline of the movement, in milliseconds.
    pub deadline_ms: i64,
    /// `movement.enquirySchedule` in milliseconds; the last repeats.
    pub enquiry_ms: Vec<i64>,
    /// `movement.unknownAlertAge` in milliseconds.
    pub unknown_alert_ms: i64,
}

impl SendRules {
    /// The cheapest, then fastest, route that is open for this amount, and why it was taken.
    #[must_use]
    pub fn choose(&self, amount: i64) -> Option<(&Route, &'static str)> {
        let fit = |route: &&Route| {
            route.available && route.amounts.0 <= amount && amount <= route.amounts.1
        };
        let mut open = self.routes.iter().filter(fit);
        let first = open.next()?;
        let (best, others) = open.fold((first, false), |(best, _), next| {
            let better = (next.cost, next.seconds) < (best.cost, best.seconds);
            (if better { next } else { best }, true)
        });
        Some((
            best,
            if others {
                "cost_then_speed"
            } else {
                "only_route"
            },
        ))
    }

    /// When to ask again after this many enquiries.
    #[must_use]
    pub fn enquiry_after(&self, enquiries: usize) -> Option<i64> {
        self.enquiry_ms
            .get(enquiries)
            .or_else(|| self.enquiry_ms.last())
            .copied()
    }
}

/// The parts for money sent out. An engine without them sends nothing.
#[derive(Clone)]
pub struct Outbound {
    /// Accounts outside.
    pub payees: Arc<dyn Payees>,
    /// The guard.
    pub gate: Arc<dyn Gate>,
    /// The connectors.
    pub network: Arc<dyn Network>,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests may stop")]

    use super::{Route, SendRules};

    fn route(connector: &str, cost: i64, seconds: u32, amounts: (i64, i64)) -> Route {
        Route {
            connector: connector.to_owned(),
            network: "net".to_owned(),
            available: true,
            cost,
            seconds,
            amounts,
            not_found_after_ms: 1,
            kept_for_ms: 1,
        }
    }

    fn rules(routes: Vec<Route>) -> SendRules {
        SendRules {
            routes,
            deadline_ms: 1,
            enquiry_ms: vec![5_000, 15_000, 60_000],
            unknown_alert_ms: 1,
        }
    }

    // Verifies: MOV-028.
    #[test]
    fn availability_and_amount_admit_a_route_then_cost_then_speed_choose_it() {
        let mut routes = vec![
            route("slow", 5, 600, (1, 1_000)),
            route("fast", 5, 10, (1, 1_000)),
            route("dear", 9, 1, (1, 5_000)),
            route("cheap", 1, 900, (500, 600)),
        ];
        let chosen = |routes: &[Route], amount| {
            let rules = rules(routes.to_vec());
            let found = rules.choose(amount);
            found.map(|(route, why)| (route.connector.clone(), why))
        };
        let of = |name: &str, why| Some((name.to_owned(), why));
        let many = "cost_then_speed";
        assert_eq!(chosen(&routes, 499), of("fast", many));
        assert_eq!(chosen(&routes, 500), of("cheap", many));
        assert_eq!(chosen(&routes, 600), of("cheap", many));
        assert_eq!(chosen(&routes, 601), of("fast", many));
        assert_eq!(chosen(&routes, 1_001), of("dear", "only_route"));
        assert_eq!(chosen(&routes, 5_001), None);
        assert_eq!(chosen(&routes, 0), None);
        // The order in the settings changes nothing.
        routes.reverse();
        assert_eq!(chosen(&routes, 499), of("fast", many));
        for route in &mut routes {
            route.available = route.connector == "slow";
        }
        assert_eq!(chosen(&routes, 500), of("slow", "only_route"));
        for route in &mut routes {
            route.available = false;
        }
        assert_eq!(chosen(&routes, 500), None);
    }

    // Verifies: MOV-024.
    #[test]
    fn the_last_interval_of_the_enquiries_repeats() {
        let mut rules = rules(Vec::new());
        let after: Vec<_> = (0..5)
            .map(|nth| rules.enquiry_after(nth).unwrap())
            .collect();
        assert_eq!(after, [5_000, 15_000, 60_000, 60_000, 60_000]);
        rules.enquiry_ms.clear();
        assert_eq!(rules.enquiry_after(0), None);
    }
}
