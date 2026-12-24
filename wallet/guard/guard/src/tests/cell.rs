// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The whole cell of the bench: registers, books, and what each part says.

use std::collections::{BTreeMap, BTreeSet};

use proofs::{
    Connector, Env, Gate, GateAnswer, GateResult, Hash, Instant, Instruction, InstructionId, Keys,
    Match, OutcomeSeen, Owner, PartyId, PayeeSeen, PersonKey, PinChannel, PinProof, PinPurpose,
    PinWay, Seen, SeenResult, Tolerance, Word,
};

use crate::decision::decide::{Decision, Facts, decide};
use crate::decision::facts::Registers;
use crate::decision::order::Order;
use crate::decision::settle::{Books, Grant, UsedBefore};
use crate::decision::{Backed, examine, order};
use crate::home::{Desk, Home, Origins, Part, UsedStatement};
use crate::people::{KeyKind, RegisteredKey};
use crate::refusal::GuardError;
use crate::request::PermitRequest;
use crate::table::Mode;
use crate::time::{DAY, HOUR, MINUTE, SECOND, after, before};

use super::bench::*;

/// The whole cell with registers, books and the present time.
pub(crate) struct Cell {
    pub(crate) home: Home,
    pub(crate) engine: Peer,
    pub(crate) watch: Peer,
    pub(crate) pin: Peer,
    pub(crate) connector: Peer,
    pub(crate) gate: Peer,
    pub(crate) registers: Registers,
    pub(crate) books: Books,
    pub(crate) now: Instant,
}

/// What came out of a decision, to look at it.
pub(crate) struct Decided {
    pub(crate) order: Order,
    pub(crate) grant: Grant,
    pub(crate) backed: Backed,
    pub(crate) statements: Vec<UsedStatement>,
}

impl Cell {
    pub(crate) fn new() -> Self {
        let peers = ["engine", "watch", "pin", "connector", "gate"];
        let mut peers = peers.iter().zip(1..).map(|(name, n)| Peer::new(name, n));
        let mut next = || peers.next().unwrap();
        let (engine, watch, pin, connector, gate) = (next(), next(), next(), next(), next());
        let home = Home {
            cell: id("cel", 0),
            env: Env::Test,
            mode: Mode::Native,
            institution: Owner::Institution(id("ins", 1)),
            identity: identity("guard"),
            own_key: Peer::new("guard", 9).public(),
            engine: engine.part::<Instruction>(),
            watch: watch.part::<proofs::Cover>(),
            pin: pin.part::<PinProof>(),
            identity_part: identity("identity"),
            parties_part: identity("parties"),
            staff_part: identity("staff"),
            custodians: Part {
                identity: identity("custodians"),
                keys: Keys::default(),
            },
            connectors: BTreeMap::from([(CONNECTOR.into(), connector.part::<Connector>())]),
            gates: BTreeMap::from([(CONNECTOR.into(), gate.part::<Gate>())]),
            refusing_status: BTreeSet::from([(CONNECTOR.into(), "RJCT".into())]),
            tolerance: Tolerance::from_millis(1000).unwrap(),
            day_begins: 0,
            origins: Origins {
                portal: "https://portal.test".into(),
                console: "https://console.test".into(),
                relying_party: "test".into(),
            },
        };
        Self {
            home,
            engine,
            watch,
            pin,
            connector,
            gate,
            registers: registers(),
            books: books(party(1)),
            now: noon(),
        }
    }

    /// Enters both keys of a phone, added long ago.
    pub(crate) fn enrol(&mut self, phone: &Phone) {
        for (pair, kind) in [
            (&phone.approval, KeyKind::Approval),
            (&phone.device, KeyKind::Phone),
        ] {
            let known = RegisteredKey {
                party: phone.person.clone(),
                kind,
                key: PersonKey::new(&pair.public).unwrap(),
                added_at: before(noon(), 30 * DAY),
                ended: false,
                waiting: false,
            };
            let keys = &mut self.registers.keys;
            keys.insert(pair.thumbprint().write(), known);
        }
    }

    /// An instruction for 500.00 by person 1 to the network, changed as the test wants it.
    pub(crate) fn instruction(&self, change: impl FnOnce(&mut Instruction)) -> String {
        self.instruction_no(1, change)
    }

    pub(crate) fn instruction_no(&self, n: u64, change: impl FnOnce(&mut Instruction)) -> String {
        let mut body = instruct(self.now, n);
        change(&mut body);
        let named: InstructionId = id("itr", n);
        let common = self.engine.common(&named.write(), self.now, body.not_after);
        self.engine.sign(&common, &body)
    }

    pub(crate) fn seen(&self, n: u64, seen: Seen) -> String {
        let body = Connector {
            connector: text(CONNECTOR),
            external_ref: text(&format!("ref-{n}")),
            raw_hash: Hash::of(&n.to_be_bytes()),
            seen,
        };
        let life = if matches!(body.seen, Seen::Payee(_)) {
            DAY
        } else {
            HOUR
        };
        let from = before(self.now, SECOND);
        let common = self
            .connector
            .common(&format!("seen-{n}"), from, after(from, life));
        self.connector.sign(&common, &body)
    }

    /// The connector has answered this name for this destination.
    pub(crate) fn payee(&self, n: u64, to: &str, name: &str, matched: Match) -> String {
        self.seen(
            n,
            Seen::Payee(PayeeSeen {
                to_hash: Hash::of(to.as_bytes()),
                name_hash: Hash::of(name.as_bytes()),
                matched,
            }),
        )
    }

    /// The connector says what became of this instruction and permit.
    pub(crate) fn outcome(&self, n: u64, pair: (Hash, Hash), result: SeenResult) -> String {
        self.seen(
            n,
            Seen::Outcome(OutcomeSeen {
                instruction: pair.0,
                permit: pair.1,
                result,
                network_time: before(self.now, SECOND),
            }),
        )
    }

    /// The gate says what came back for it.
    pub(crate) fn answered(&self, n: u64, pair: (Hash, Hash), status: Option<&str>) -> String {
        let result = match status {
            None => GateResult::NoAnswer,
            Some(status) => GateResult::Answered(GateAnswer {
                answer_hash: Hash::of(b"answer"),
                status: text(status),
                answered_at: before(self.now, SECOND),
            }),
        };
        let body = Gate {
            result,
            instruction: pair.0,
            permit: pair.1,
            request_hash: Hash::of(b"request"),
            sent_at: before(self.now, MINUTE),
        };
        let from = before(self.now, SECOND);
        let common = self
            .gate
            .common(&format!("gate-{n}"), from, after(from, HOUR));
        self.gate.sign(&common, &body)
    }

    /// The PIN service confirms the PIN of this person for these signed bytes.
    pub(crate) fn pin(
        &self,
        n: u64,
        person: &PartyId,
        signed: Hash,
        change: impl FnOnce(&mut PinProof),
    ) -> String {
        let mut body = PinProof {
            subject: person.clone(),
            purpose: PinPurpose::Approve,
            signed_hash: signed,
            channel: PinChannel::App,
            device: text("device-1"),
            set_at: before(self.now, 90 * DAY),
            set_by: PinWay::First,
        };
        change(&mut body);
        let from = before(self.now, SECOND);
        let common = self
            .pin
            .common(&format!("pin-{n}"), from, after(from, 5 * MINUTE));
        self.pin.sign(&common, &body)
    }

    /// The pure decision from the first step to the last, and what the tests look at beside it.
    pub(crate) fn decide(&self, request: &PermitRequest) -> Result<Decided, GuardError> {
        let facts = Facts {
            home: &self.home,
            now: self.now,
            request,
            registers: &self.registers,
            books: &self.books,
        };
        let permit = match decide(&facts) {
            Decision::Permit(permit) => *permit,
            Decision::Refused(refused) => return Err(refused.error),
        };
        let mut desk = Desk::new(&self.home, self.now);
        let order = order::open(&mut desk, &request.instruction)?;
        let backed = examine(&mut desk, &order, request, &self.registers)?;
        Ok(Decided {
            grant: permit.grant,
            statements: permit.statements,
            backed,
            order,
        })
    }

    /// Writes down what a permit used up, as the guard does with the permit.
    pub(crate) fn remember(&mut self, decided: &Decided) {
        let part = decided.backed.part(&decided.order);
        for one in &decided.backed.uses {
            let entry = self.books.uses.entry(one.reference.clone());
            let entry = entry.or_insert_with(|| UsedBefore {
                hash: one.hash,
                amount: 0,
                count: 0,
                items: BTreeMap::new(),
            });
            entry.amount += decided.backed.leaves.minor_units();
            entry.count += 1;
            for item in &one.items {
                entry.items.insert(item.clone(), part.clone());
            }
        }
        if decided.grant.held.is_some() {
            let taken = decided.backed.leaves.minor_units() + decided.grant.charges;
            self.books.held_before.insert(part.clone(), taken);
        }
        let tried = decided.order.connector.as_ref();
        if let Some(by) = tried {
            let hash = *decided.order.hash.as_bytes();
            self.books.tried.insert(hash, by.as_str().to_owned());
        }
        for one in &decided.statements {
            let name = (one.issuer.clone(), one.id.clone());
            self.books.statements.insert(name, (one.hash, part.clone()));
        }
    }

    pub(crate) fn refusal(&self, request: &PermitRequest) -> GuardError {
        match self.decide(request) {
            Ok(_) => panic!("a permit was given"),
            Err(refused) => refused,
        }
    }
}
