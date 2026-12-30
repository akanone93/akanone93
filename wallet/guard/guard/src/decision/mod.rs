// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! The decision as a pure function: facts in, permit or refusal out (`modules/guard.md` §4.1).
//!
//! It reads no database and no clock. [`examine`] does steps 2 to 5, which need only the request
//! and the registers. [`settle::settle`] does steps 6 to 8 with what the guard has counted; it runs
//! while no other instance can count.

pub(crate) mod caps;
mod classes;
pub(crate) mod decide;
pub(crate) mod facts;
pub(crate) mod order;
pub(crate) mod payee;
pub(crate) mod settle;
mod special;
pub(crate) mod staffed;
pub(crate) mod stops;

use proofs::{
    Closed as _, GateResult, Hash, Instant, Money, MovementType, ProofClass, Scope, Seen,
    SeenResult,
};
use proofs::{Text, Word as _};

use crate::home::Desk;
use crate::people::Proven;
use crate::refusal::GuardError;
use crate::request::{EndedAttempt, Evidence, PermitRequest};
use crate::table::needed;
use facts::{Registered, Registers};
use order::Order;

/// A confirmation, mandate or list that is used up by a permit.
#[derive(Clone)]
pub struct Use {
    /// Its reference, in the words of its register.
    pub reference: String,
    /// What kind of consent it is.
    pub kind: &'static str,
    /// Hash of what was confirmed. The same reference with another content is refused.
    pub hash: Hash,
    /// Whose confirmation it is.
    pub party: String,
    /// What of it is used: `-` for all of it, else items, numbers and periods. Each only once.
    pub items: Vec<String>,
    /// The most that all uses together may reach, where they have a limit.
    pub most_amount: Option<u64>,
    /// The most uses, where they have a limit.
    pub most_count: Option<u32>,
}

/// What steps 3 to 5 have proven.
#[derive(Clone)]
pub(crate) struct Backed {
    /// What leaves the account of the payer without charges, in the currency of the account.
    pub(crate) leaves: Money,
    pub(crate) charges: u64,
    /// The classes whose evidence was needed together.
    pub(crate) classes: &'static [ProofClass],
    pub(crate) uses: Vec<Use>,
    /// Hash of the first confirmation, for the check of a second instruction of one movement.
    pub(crate) evidence: Option<Hash>,
    /// The latest end of a quiet period of those who have confirmed.
    pub(crate) quiet_until: Option<Instant>,
    /// At least one confirmation came from USSD.
    pub(crate) ussd: bool,
    pub(crate) registered: Option<Registered>,
    /// Number of the item, where one of many was paid.
    pub(crate) item: Option<u32>,
    /// Software that has paid, as `<company>/<ID>`, with its highest amount of a day.
    pub(crate) software: Option<(String, Money)>,
    /// Connected mode: the posting to the collecting wallet after a payment outside.
    pub(crate) second: bool,
    /// Connected mode: the bank has reserved this much.
    pub(crate) held: Option<u64>,
    /// The instruction and the permit of the attempt before, if it is proven dead.
    pub(crate) dead: Option<(Hash, Hash, String)>,
    /// The thumbprints of the keys that confirmed.
    pub(crate) keys: Vec<String>,
    /// Every scope of which the word or the consent was used.
    pub(crate) relied: Vec<String>,
}

impl Backed {
    pub(crate) fn new(order: &Order, classes: &'static [ProofClass]) -> Self {
        Self {
            leaves: order.amount.clone(),
            charges: 0,
            classes,
            uses: Vec::new(),
            evidence: None,
            quiet_until: None,
            ussd: false,
            registered: None,
            item: None,
            software: None,
            second: false,
            held: None,
            dead: None,
            keys: Vec::new(),
            relied: Vec::new(),
        }
    }

    /// The part of a movement that may leave once: the movement, or one item of a container.
    pub(crate) fn part(&self, order: &Order) -> String {
        match self.item {
            Some(n) => format!("{}#{n}", order.movement),
            None => order.movement.clone(),
        }
    }

    /// Takes over what a confirmation says beside its content: a quiet period and the channel.
    fn note(&mut self, proven: &Proven, registers: &Registers) {
        let known = registers.quiet.get(&proven.person.write()).copied();
        // The proof itself says when a PIN was recovered, also if nobody has reported it.
        let period = registers.policy.content.quiet_period;
        let recovered = proven.recovered_at.map(|at| crate::time::after(at, period));
        let until = known.max(recovered);
        self.quiet_until = self.quiet_until.max(until);
        self.ussd |= proven.ussd;
        self.evidence.get_or_insert(proven.hash);
    }
}

/// Steps 2 to 5: no stop, a class of the table, genuine evidence, and the same content.
pub(crate) fn examine(
    desk: &mut Desk<'_>,
    order: &Order,
    request: &PermitRequest,
    registers: &Registers,
) -> Result<Backed, GuardError> {
    registers
        .stops
        .check(order, request, &registers.keys, desk.now)?;
    let given: Vec<ProofClass> = request.evidence.iter().map(Evidence::class).collect();
    let once = ProofClass::ALL
        .iter()
        .all(|class| given.iter().filter(|other| *other == class).count() <= 1);
    let place = (order.act, order.exit, desk.home.mode);
    let classes = needed(place, order.class, &given)
        .filter(|_| once)
        .ok_or(GuardError::ClassNotAllowed)?;
    let mut backed = Backed::new(order, classes);
    classes::prove(desk, order, request, registers, classes, &mut backed)?;
    if let Some(party) = order.party() {
        let own = registers.quiet.get(&party.write()).copied();
        backed.quiet_until = backed.quiet_until.max(own);
    }
    if let Some(attempt) = &request.ended_attempt {
        backed.dead = Some(prove_dead(desk, attempt).ok_or(GuardError::EvidenceInvalid)?);
    }
    // Money of the institution leaves only where the institution is the payer.
    let own = matches!(
        order.act,
        MovementType::LoanDisbursement
            | MovementType::NetworkSettlement
            | MovementType::NetworkCost
            | MovementType::IncomeWithdrawal
    );
    if own && order.payer != desk.home.institution {
        return Err(GuardError::NotOwner);
    }
    let relied = relied(desk, request, registers, &backed);
    if relied
        .iter()
        .any(|scope| registers.stops.stopped(scope, desk.now))
    {
        return Err(GuardError::Stopped);
    }
    backed.relied = relied.iter().map(proofs::Word::write).collect();
    backed.keys = stops::keys(request).map(|key| key.write()).collect();
    Ok(backed)
}

/// Every person, key, part and connector of which the consent or the word was used: a stop of any
/// of them refuses, when the permit is decided and again when it is signed.
fn relied(
    desk: &Desk<'_>,
    request: &PermitRequest,
    registers: &Registers,
    backed: &Backed,
) -> Vec<Scope> {
    let mut relied = stops::signers(request, &registers.keys);
    let persons = backed.uses.iter().map(|one| one.party.as_str());
    relied.extend(
        persons
            .filter_map(|party| proofs::PartyId::read(party).ok())
            .map(Scope::Party),
    );
    let home = desk.home;
    let used = desk.used.iter().map(|one| one.issuer.as_str());
    let always = [home.engine.identity.as_str(), home.watch.identity.as_str()];
    for issuer in used.chain(always) {
        let name = issuer.rsplit('/').next().unwrap_or(issuer);
        relied.extend(Text::read(name).ok().map(Scope::Part));
        let connectors = home.connectors.iter().chain(&home.gates);
        let named = connectors.filter(|(_, part)| part.identity == issuer);
        relied.extend(named.filter_map(|(name, _)| Text::read(name).ok().map(Scope::Connector)));
    }
    relied
}

/// Checks that an attempt can no longer be executed: the connector says so, and what the gate has
/// seen does not contradict it. Only a status that is registered as a refusal is no contradiction.
fn prove_dead(desk: &mut Desk<'_>, attempt: &EndedAttempt) -> Option<(Hash, Hash, String)> {
    let outcome = desk.open_connector(&attempt.outcome_statement, true)?;
    let connector: &Text = &outcome.body().connector;
    let Seen::Outcome(seen) = &outcome.body().seen else {
        return None;
    };
    let gate = desk.open_gate(&attempt.gate_statement, connector.as_str())?;
    let gate = gate.body();
    let silent = match &gate.result {
        GateResult::NoAnswer => true,
        GateResult::Answered(answer) => {
            let refusing = &desk.home.refusing_status;
            refusing.contains(&(connector.write(), answer.status.write()))
        }
    };
    let dead = seen.result == SeenResult::NotExecuted
        && gate.instruction == seen.instruction
        && gate.permit == seen.permit
        && silent;
    dead.then(|| (seen.instruction, seen.permit, connector.as_str().to_owned()))
}
