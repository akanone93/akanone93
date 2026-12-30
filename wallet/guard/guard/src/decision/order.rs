// SPDX-FileCopyrightText: 2026 Plux contributors
// SPDX-License-Identifier: LicenseRef-Wallet-Proprietary

//! Step 1 of the decision: is this an instruction of the engine of this cell, complete and in time?

use proofs::{
    ApprovalId, Destination, Exit, Hash, Instant, Instruction, InstructionId, LedgerAccountId,
    Money, MovementType, Ordered, Owner, PartyId, ProofClass, Scope, Text, Word as _,
};

use crate::home::Desk;
use crate::refusal::GuardError;

/// What the engine wants, read from its signed instruction.
#[derive(Clone)]
pub(crate) struct Order {
    pub(crate) hash: Hash,
    pub(crate) id: InstructionId,
    /// ID of the movement, or of the approval of an online card payment.
    pub(crate) movement: String,
    pub(crate) approval: Option<ApprovalId>,
    pub(crate) act: MovementType,
    pub(crate) class: ProofClass,
    pub(crate) exit: Exit,
    pub(crate) connector: Option<Text>,
    pub(crate) op: Option<Text>,
    pub(crate) request_key: Text,
    pub(crate) amount: Money,
    pub(crate) from: LedgerAccountId,
    pub(crate) to: Destination,
    pub(crate) to_text: Text,
    pub(crate) to_hash: Hash,
    /// The destination as records and counters hold it: keyed before anything is stored.
    pub(crate) to_stored: Hash,
    pub(crate) payer: Owner,
    pub(crate) not_after: Instant,
}

/// Opens the instruction. Every fault is `INSTRUCTION_INVALID`; which one it was says nobody.
pub(crate) fn open(desk: &mut Desk<'_>, text: &str) -> Result<Order, GuardError> {
    read(desk, text).ok_or(GuardError::InstructionInvalid)
}

fn read(desk: &mut Desk<'_>, text: &str) -> Option<Order> {
    let engine = &desk.home.engine;
    let instruction = desk.open::<Instruction>(text, engine, false)?;
    // A repeat is found by its hash and answered with what was stored.
    desk.used.pop();
    let body = instruction.body();
    let (movement, approval) = match &body.movement {
        Ordered::Movement(id) => (id.write(), None),
        Ordered::OnlineApproval(id) => (id.write(), Some(id.clone())),
    };
    let act = MovementType::read(body.act.as_str()).ok()?;
    let known = |name: &Text| desk.home.connectors.contains_key(name.as_str());
    let fits = approval.is_some() == (act == MovementType::OnlineApproval)
        && body.connector.as_ref().is_none_or(known)
        && match &body.payer {
            Owner::Institution(_) => body.payer == desk.home.institution,
            Owner::Party(_) => true,
        };
    fits.then_some(Order {
        hash: instruction.hash(),
        id: InstructionId::read(instruction.common().jti.as_str()).ok()?,
        movement,
        approval,
        act,
        class: body.class,
        exit: body.exit,
        connector: body.connector.clone(),
        op: body.op.clone(),
        request_key: body.request_key.clone(),
        amount: Money::of(body.amount, &body.currency).ok()?,
        from: body.from.clone(),
        to: Destination::read(body.to.as_str()).ok()?,
        to_text: body.to.clone(),
        to_hash: Hash::of(body.to.as_str().as_bytes()),
        to_stored: Hash::of(body.to.as_str().as_bytes()),
        payer: body.payer.clone(),
        not_after: body.not_after,
    })
}

impl Order {
    /// The person or organisation that pays; none if the institution does.
    pub(crate) const fn party(&self) -> Option<&PartyId> {
        match &self.payer {
            Owner::Party(party) => Some(party),
            Owner::Institution(_) => None,
        }
    }

    /// Whether the money leaves for a place that a connector must have named.
    pub(crate) const fn is_outside(&self) -> bool {
        matches!(
            self.exit,
            Exit::Bank | Exit::Network | Exit::Abroad | Exit::Biller | Exit::Partner | Exit::Card
        )
    }

    /// Everything of this instruction that an order of the watch can name.
    pub(crate) fn scopes(&self) -> Vec<Scope> {
        let part = |name: &str| Text::read(name).ok().map(Scope::Part);
        let party = self.party().cloned().map(Scope::Party);
        let connector = self.connector.clone().map(Scope::Connector);
        let known = [
            Scope::Cell,
            Scope::Exit(self.exit),
            Scope::Account(self.from.clone()),
        ];
        let asked = [party, connector, part("guard"), part("engine")];
        known
            .into_iter()
            .chain(asked.into_iter().flatten())
            .collect()
    }
}
